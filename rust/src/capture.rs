//! On-demand physical-pixel captures. The selection window owns the full
//! desktop bitmap and drops it before opening a pin or invoking WinRT.
mod clipboard;
mod freeze;
mod native;
mod palette;
mod pin;
mod qr;
mod recognition;
mod select;
pub use clipboard::{copy_file_drop, copy_image, copy_text};
pub use recognition::ocr;

use crate::{t, Event, Settings};
use image::RgbaImage;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc::{self, Receiver, Sender},
    Arc,
};

#[derive(Clone)]
struct Host {
    en: bool,
    ctx: egui::Context,
    tx: Sender<Event>,
}
impl Host {
    fn send(&self, event: Event) {
        let _ = self.tx.send(event);
        self.ctx.request_repaint_of(egui::ViewportId::ROOT);
        crate::os::wake();
    }
    fn toast(&self, text: impl Into<String>) {
        self.send(Event::Toast(text.into()));
    }
    fn copied(&self, result: Result<(), String>) {
        self.toast(if result.is_ok() {
            t(self.en, "Скопировано", "Copied")
        } else {
            t(
                self.en,
                "Буфер обмена занят. Повторите попытку.",
                "Clipboard busy. Try again.",
            )
        });
    }
    fn export(&self, owner: &native::Popup, image: RgbaImage, file: bool) {
        if !file {
            self.copied(copy_image(&image));
            return;
        }
        let Some(path) = rfd::FileDialog::new()
            .set_parent(owner)
            .add_filter("PNG", &["png"])
            .set_file_name("Flick.png")
            .save_file()
        else {
            return;
        };
        let host = self.clone();
        std::thread::spawn(move || {
            host.toast(
                if image
                    .save_with_format(path, image::ImageFormat::Png)
                    .is_ok()
                {
                    t(host.en, "PNG сохранён", "PNG saved")
                } else {
                    t(host.en, "Не удалось сохранить PNG", "Could not save PNG")
                },
            );
        });
    }
}

#[derive(Default)]
pub struct Capture {
    palette: palette::Palette,
    qr: qr::Window,
    recent: Option<Receiver<String>>,
    selecting: Arc<AtomicBool>,
    frozen: Arc<AtomicBool>,
}
struct Busy(Arc<AtomicBool>);
impl Drop for Busy {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

impl Capture {
    pub fn has_panel(&self) -> bool {
        self.palette.open || self.qr.visible()
    }
    pub fn run(
        &mut self,
        id: &str,
        ctx: &egui::Context,
        settings: &mut Settings,
        tx: &Sender<Event>,
    ) {
        let host = Host {
            en: settings.en,
            ctx: ctx.clone(),
            tx: tx.clone(),
        };
        match id {
            "qr" => return self.qr.create(ctx),
            "qr-scan" | "qr-image" => return self.qr.scan(host, &self.selecting, id == "qr-image"),
            "palette" => {
                self.palette.open = true;
                ctx.send_viewport_cmd_to(
                    egui::ViewportId::from_hash_of("palette"),
                    egui::ViewportCommand::Focus,
                );
                ctx.request_repaint();
                return;
            }
            "text" | "shot" | "flow" | "pin" | "color" | "translate" | "freeze" => {}
            _ => return,
        }
        self.check_colors(settings);
        let flag = if id == "freeze" {
            &self.frozen
        } else {
            &self.selecting
        };
        if flag.swap(true, Ordering::AcqRel) {
            if id == "flow" {
                host.send(Event::Selected(None));
            } else {
                host.toast(t(
                    host.en,
                    "Завершите предыдущее действие",
                    "Finish the previous action first",
                ));
            }
            return;
        }
        let busy = Busy(flag.clone());
        let (send, recv) = mpsc::channel();
        if id == "color" {
            self.recent = Some(recv);
        }
        let lang = settings.ocr.clone();
        let id = id.to_owned();
        std::thread::spawn(move || {
            use windows_sys::Win32::UI::HiDpi::{
                SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
            };
            unsafe {
                SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            }
            let failed = t(
                host.en,
                "Не удалось захватить экран",
                "Screen capture unavailable",
            );
            if id == "freeze" {
                if freeze::run(&host).is_err() {
                    host.toast(failed);
                }
                drop(busy);
                return;
            }
            let result = select::pick(id == "color", host.en);
            if let Ok(Some(select::Choice::Color(values, format))) = &result {
                let _ = send.send(values[0].clone());
                host.copied(copy_text(&values[*format]));
                return;
            }
            if result.is_err() {
                host.toast(failed);
            }
            let Ok(Some(select::Choice::Area(image, rect))) = result else {
                if id == "flow" {
                    host.send(Event::Selected(None));
                }
                return;
            };
            match id.as_str() {
                "flow" => host.send(Event::Selected(Some(image))),
                "shot" => host.copied(copy_image(&image)),
                "pin" => {
                    // Only pins outlive the capture. Keep OCR copies in selection order.
                    drop(busy);
                    if pin::run(&host, image, rect).is_err() {
                        host.toast(failed)
                    }
                }
                "text" | "translate" => match ocr(&image, &lang) {
                    Ok(text) if text.is_empty() => {
                        host.toast(t(host.en, "Текст не найден", "No text found"))
                    }
                    Ok(text) => host.send(Event::Recognized(text, rect, id == "text")),
                    Err(message) => host.toast(message),
                },
                _ => {}
            }
        });
    }
    fn check_colors(&mut self, settings: &mut Settings) {
        if let Some(Ok(hex)) = self.recent.as_ref().map(|rx| rx.try_recv()) {
            self.palette.remember(&mut settings.colors, hex);
            self.recent = None;
        }
    }
    pub fn ui(&mut self, ctx: &egui::Context, settings: &mut Settings, tx: &Sender<Event>) {
        self.check_colors(settings);
        self.qr.ui(ctx, settings.en, tx, &self.selecting);
        if self.palette.open {
            let host = Host {
                en: settings.en,
                ctx: ctx.clone(),
                tx: tx.clone(),
            };
            self.palette.show(&host, &mut settings.colors);
        }
    }
}
