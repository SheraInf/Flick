mod codec;

use super::{copy_image, copy_text, select, t, Busy, Event, Host};
use crate::actions;
use egui::{
    Button, ColorImage, Context, TextureHandle, TextureOptions, Ui, ViewportCommand, ViewportId,
};
use image::RgbaImage;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc::{self, Receiver, Sender},
    Arc,
};

type Scan = Result<Option<Vec<String>>, &'static str>;

#[test]
fn only_explicit_web_links_offer_a_browser() {
    assert_eq!(
        actions::web_link("https://example.org/path")
            .unwrap()
            .host_str(),
        Some("example.org")
    );
    for payload in [
        "file:///C:/test.exe",
        "javascript:alert(1)",
        "https://user@example.org",
        "https://example.org/\u{202e}xt",
        "WIFI:T:WPA;S:ssid;;",
        "https://example.org\nrun",
    ] {
        assert!(actions::web_link(payload).is_none());
    }
}

#[derive(Default)]
pub(super) struct Window {
    open: bool,
    pending: Option<Receiver<Scan>>,
    reading: bool,
    codes: Vec<String>,
    index: usize,
    input: String,
    focus: bool,
    preview: Option<(RgbaImage, TextureHandle)>,
    error: Option<&'static str>,
}

fn read_image(en: bool) -> Result<RgbaImage, &'static str> {
    let missing = t(en, "В буфере нет изображения", "No image on the clipboard");
    let data = arboard::Clipboard::new()
        .and_then(|mut c| c.get_image())
        .map_err(|_| missing)?;
    let w = u32::try_from(data.width).map_err(|_| missing)?;
    let h = u32::try_from(data.height).map_err(|_| missing)?;
    RgbaImage::from_raw(w, h, data.bytes.into_owned()).ok_or(missing)
}

fn scan(en: bool, clipboard: bool, guard: Option<Busy>, hide: bool) -> Scan {
    let image = if clipboard {
        read_image(en)?
    } else {
        use windows_sys::Win32::UI::HiDpi::{
            SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        };
        unsafe {
            SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        }
        if hide {
            // Allow the QR window to leave the compositor before grabbing the desktop.
            std::thread::sleep(std::time::Duration::from_millis(140));
        }
        let Some(select::Choice::Area(img, _)) = select::pick(false, en).map_err(|_| {
            t(
                en,
                "Не удалось захватить экран",
                "Screen capture unavailable",
            )
        })?
        else {
            return Ok(None);
        };
        img
    };
    drop(guard);
    if image.width().max(image.height()) > 16383
        || u64::from(image.width()) * u64::from(image.height()) > 40_000_000
    {
        return Err(t(
            en,
            "Слишком большое изображение. Выделите только код.",
            "Image too large. Select just the code.",
        ));
    }
    let codes = codec::decode(&image);
    if codes.is_empty() {
        Err(t(
            en,
            "QR-код не найден. Выделите код целиком с небольшим полем.",
            "No readable QR code. Include the entire code and a small margin.",
        ))
    } else {
        Ok(Some(codes))
    }
}

impl Window {
    pub(super) fn visible(&self) -> bool {
        self.open && self.pending.is_none()
    }

    fn show(&mut self, ctx: &Context) {
        self.open = true;
        ctx.send_viewport_cmd_to(ViewportId::from_hash_of("qr"), ViewportCommand::Focus);
        ctx.request_repaint();
    }

    pub(super) fn create(&mut self, ctx: &Context) {
        if self.pending.is_some() {
            return;
        }
        self.reading = false;
        self.focus = true;
        self.error = None;
        self.show(ctx)
    }

    pub(super) fn scan(&mut self, host: Host, selecting: &Arc<AtomicBool>, clipboard: bool) {
        if self.pending.is_some() {
            return;
        }
        let guard = if clipboard {
            None
        } else {
            if selecting.swap(true, Ordering::AcqRel) {
                host.toast(t(
                    host.en,
                    "Уже идёт выделение",
                    "Selection already in progress",
                ));
                return;
            }
            Some(Busy(selecting.clone()))
        };
        let hide = self.open;
        let (send, recv) = mpsc::channel();
        self.pending = Some(recv);
        host.ctx.request_repaint_of(ViewportId::ROOT);
        std::thread::spawn(move || {
            let result =
                std::panic::catch_unwind(|| scan(host.en, clipboard, guard, hide)).unwrap_or(Err(
                    t(host.en, "Не удалось прочитать код", "Could not read code"),
                ));
            let _ = send.send(result);
            host.ctx.request_repaint_of(ViewportId::ROOT);
            crate::os::wake();
        });
    }

    pub(super) fn ui(
        &mut self,
        ctx: &Context,
        en: bool,
        tx: &Sender<Event>,
        selecting: &Arc<AtomicBool>,
    ) {
        if let Some(rx) = &self.pending {
            let result = match rx.try_recv() {
                Ok(result) => result,
                Err(mpsc::TryRecvError::Empty) => return,
                Err(mpsc::TryRecvError::Disconnected) => {
                    Err(t(en, "Не удалось прочитать код", "Could not read code"))
                }
            };
            self.pending = None;
            match result {
                Ok(None) if !self.open => return,
                Ok(None) => (), // Return to the existing panel on Esc.
                scan => {
                    self.reading = true;
                    self.index = 0;
                    self.error = scan.as_ref().err().copied();
                    self.codes = scan.ok().flatten().unwrap_or_default();
                }
            }
            self.show(ctx);
        }
        if !self.open {
            return;
        }
        let host = Host {
            en,
            ctx: ctx.clone(),
            tx: tx.clone(),
        };
        let mut source = None;
        let close = actions::panel(
            ctx,
            "qr",
            "qr-code",
            t(en, "QR-коды", "QR codes"),
            [462., 562.],
            en,
            |ui| {
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .selectable_label(!self.reading, t(en, "Создать", "Create"))
                        .clicked()
                    {
                        self.reading = false;
                        self.focus = true;
                    }
                    if ui
                        .selectable_label(self.reading, t(en, "Считать", "Scan"))
                        .clicked()
                    {
                        self.reading = true;
                    }
                });
                ui.add_space(4.);
                egui::ScrollArea::vertical()
                    .id_salt(self.reading)
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        if self.reading {
                            source = self.reader(ui, &host);
                        } else {
                            self.creator(ui, &host)
                        }
                    });
                false
            },
        );
        if close {
            *self = Self::default()
        } else if let Some(clipboard) = source {
            self.scan(host, selecting, clipboard)
        }
    }

    fn reader(&mut self, ui: &mut Ui, host: &Host) -> Option<bool> {
        let en = host.en;
        let mut source = None;
        ui.horizontal_wrapped(|ui| {
            if ui
                .add(Button::new(t(en, "Выделить на экране", "Select on screen")).selected(true))
                .clicked()
            {
                source = Some(false)
            }
            if ui
                .button(t(en, "Изображение из буфера", "Image from clipboard"))
                .clicked()
            {
                source = Some(true)
            }
        });
        ui.add_space(6.);
        if let Some(msg) = self.error {
            ui.colored_label(ui.visuals().error_fg_color, msg);
        }
        if self.codes.is_empty() {
            ui.weak(t(
                en,
                "Код читается на этом устройстве. Ссылка откроется только по нажатию.",
                "Scanning stays on this device. Links only open when you click.",
            ));
            return source;
        }
        ui.horizontal(|ui| {
            ui.strong(t(en, "Содержимое QR-кода", "QR code contents"));
            if self.codes.len() > 1 {
                let count = self.codes.len();
                if ui.button(t(en, "Назад", "Back")).clicked() {
                    self.index = (self.index + count - 1) % count
                }
                ui.label(format!("{} / {count}", self.index + 1));
                if ui.button(t(en, "Далее", "Next")).clicked() {
                    self.index = (self.index + 1) % count
                }
            }
        });
        let text = &self.codes[self.index];
        egui::Frame::new()
            .fill(ui.visuals().extreme_bg_color)
            .inner_margin(12)
            .corner_radius(9.)
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                egui::ScrollArea::vertical()
                    .id_salt(("decoded", self.index))
                    .max_height(180.)
                    .show(ui, |ui| {
                        ui.add(egui::Label::new(text.as_str()).selectable(true).wrap());
                    });
            });
        let reuse = ui
            .horizontal_wrapped(|ui| {
                if ui.button(t(en, "Скопировать", "Copy text")).clicked() {
                    host.copied(copy_text(text))
                }
                ui.button(t(en, "Создать из текста", "Use in creator"))
                    .clicked()
            })
            .inner;
        if reuse {
            self.input = text.clone();
            self.refresh(ui.ctx());
            self.reading = false;
            return None;
        }
        if let Some(url) = actions::web_link(text) {
            ui.separator();
            ui.weak(t(
                en,
                "Проверьте адрес перед открытием",
                "Check the destination before opening",
            ));
            ui.add(
                egui::Label::new(egui::RichText::new(url.host_str().unwrap_or_default()).strong())
                    .wrap(),
            );
            if ui
                .button(t(en, "Открыть в браузере", "Open in browser"))
                .clicked()
                && !actions::open_link(&url)
            {
                host.toast(t(en, "Не удалось открыть ссылку", "Could not open link"))
            }
        }
        source
    }

    fn refresh(&mut self, ctx: &Context) {
        self.preview = codec::encode(&self.input).map(|modules| {
            let size = modules.width() as usize;
            let tex = ctx.load_texture(
                "qr-preview",
                ColorImage::from_rgba_unmultiplied([size; 2], modules.as_raw()),
                TextureOptions::NEAREST,
            );
            (modules, tex)
        })
    }

    fn creator(&mut self, ui: &mut Ui, host: &Host) {
        let en = host.en;
        let input = egui::ScrollArea::vertical()
            .id_salt("qr-input")
            .max_height(76.)
            .show(ui, |ui| {
                ui.add(
                    egui::TextEdit::multiline(&mut self.input)
                        .desired_width(f32::INFINITY)
                        .desired_rows(3)
                        .hint_text(t(
                            en,
                            "Вставьте ссылку или введите текст",
                            "Paste a link or type text",
                        )),
                )
            })
            .inner;
        if std::mem::take(&mut self.focus) {
            input.request_focus()
        }
        if input.changed() {
            self.refresh(ui.ctx())
        }
        if self.input.trim().is_empty() {
            ui.add_space(58.);
            ui.vertical_centered(|ui| {
                crate::icon(ui, "qr-code", 48., ui.visuals().weak_text_color());
                ui.add_space(8.);
                ui.strong(t(en, "Передать на телефон", "Share with your phone"));
                ui.weak(t(
                    en,
                    "Введите текст и наведите камеру на код.",
                    "Enter text, then scan the code with your camera.",
                ));
                ui.add_space(8.);
                if ui
                    .button(t(en, "Вставить текст из буфера", "Paste clipboard text"))
                    .clicked()
                {
                    match arboard::Clipboard::new().and_then(|mut c| c.get_text()) {
                        Ok(text) if !text.trim().is_empty() => {
                            self.input = text;
                            self.refresh(ui.ctx());
                            self.focus = true;
                        }
                        _ => host.toast(t(en, "В буфере нет текста", "No text on the clipboard")),
                    }
                }
            });
            return;
        }
        let Some((modules, texture)) = &self.preview else {
            ui.colored_label(
                ui.visuals().error_fg_color,
                t(
                    en,
                    "Текст не помещается в QR-код. Сократите его.",
                    "Text does not fit in a QR code. Shorten it and try again.",
                ),
            );
            return;
        };
        ui.vertical_centered(|ui| {
            let unit = modules.width() as f32 / ui.ctx().pixels_per_point();
            let side = unit * (ui.available_width().min(268.) / unit).floor().max(1.);
            ui.image((texture.id(), egui::Vec2::splat(side)));
            ui.weak(t(
                en,
                "Наведите камеру телефона на код",
                "Scan with your phone’s camera",
            ));
        });
        ui.horizontal_wrapped(|ui| {
            if ui.button(t(en, "Копировать QR", "Copy QR")).clicked() {
                host.copied(copy_image(&codec::export(modules)));
            }
            if ui.button(t(en, "Сохранить PNG", "Save PNG")).clicked() {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("PNG", &["png"])
                    .set_file_name("Flick-QR.png")
                    .save_file()
                {
                    let ok = codec::export(modules)
                        .save_with_format(path, image::ImageFormat::Png)
                        .is_ok();
                    host.toast(if ok {
                        t(en, "PNG сохранён", "PNG saved")
                    } else {
                        t(en, "Не удалось сохранить PNG", "Could not save PNG")
                    });
                }
            }
            if ui.button(t(en, "Очистить", "Clear")).clicked() {
                self.input.clear();
                self.focus = true;
            }
        });
        if self.input.is_empty() {
            self.preview = None
        }
    }
}
