mod commands;
mod native;
mod quick;
mod shelf;
mod smart;
mod transfer;

pub use native::{arrange, volume};
pub use smart::transform;

pub(crate) fn web_link(text: &str) -> Option<url::Url> {
    // Do not offer to open payloads with direction overrides or invisible separators.
    if !quick::allowed("url", text)
        || text.contains(['\u{200b}', '\u{200c}', '\u{200d}', '\u{feff}'])
        || text
            .chars()
            .any(|c| matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
    {
        return None;
    }
    url::Url::parse(text).ok()
}

pub(crate) fn open_link(url: &url::Url) -> bool {
    native::launch("url", url.as_str())
}

pub(crate) fn open_folder(path: &std::path::Path) -> bool {
    path.to_str().is_some_and(|p| native::launch("folder", p))
}

use crate::{icon, t, Event, Settings};
use egui::{self, Button, RichText, Ui, ViewportCommand, ViewportId};
use std::sync::mpsc::Sender;

#[derive(Default)]
pub struct Actions {
    commands: Option<commands::Commands>,
    quick: Option<quick::Quick>,
    smart: Option<smart::Smart>,
    shelf_open: bool,
    shelf: shelf::Shelf,
}

type Tx = Sender<Event>;

fn toast(tx: &Tx, message: &str) {
    let _ = tx.send(Event::Toast(message.into()));
}

fn symbol(ui: &mut Ui, name: &str, label: &str) -> egui::Response {
    let response = ui.add_sized([30., 30.], Button::new("").frame(false));
    let rect = response.rect;
    let color = ui.style().interact(&response).fg_stroke.color;
    if response.hovered() || response.has_focus() {
        ui.painter()
            .rect_filled(rect, 7., ui.visuals().widgets.hovered.bg_fill);
    }
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink(7.)));
    icon(&mut child, name, 16., color);
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, response.enabled(), label)
    });
    response.on_hover_text(label)
}

impl Actions {
    pub fn has_panel(&self) -> bool {
        self.shelf_open || self.quick.is_some() || self.smart.is_some() || self.commands.is_some()
    }
    pub fn run(
        &mut self,
        id: &str,
        target: isize,
        ctx: &egui::Context,
        settings: &mut Settings,
        tx: &Tx,
    ) {
        let target = native::Target::new(target);
        match id {
            "quick" => self.quick = Some(quick::Quick::new(target)),
            "commands" => {
                self.commands = Some(commands::Commands::new(target));
                commands::Commands::clear_history(ctx);
            }
            "paste" => {
                self.smart = smart::Smart::read(target);
                if self.smart.is_none() {
                    toast(
                        tx,
                        t(
                            settings.en,
                            "В буфере нет текста",
                            "No text on the clipboard",
                        ),
                    );
                    return;
                }
            }
            "shelf" => self.shelf_open = true,
            _ => return,
        }
        ctx.send_viewport_cmd_to(ViewportId::from_hash_of(id), ViewportCommand::Focus);
        ctx.request_repaint();
    }

    pub fn ui(&mut self, ctx: &egui::Context, settings: &mut Settings, tx: &Tx) {
        let en = settings.en;
        if let Some(commands) = &mut self.commands {
            let (close, run) = commands.show(ctx, settings);
            if close {
                self.commands = None;
            }
            if let Some((id, target)) = run {
                let _ = tx.send(Event::Run(id, target));
                ctx.request_repaint_of(ViewportId::ROOT);
            }
        }
        if self.shelf_open {
            let title = t(en, "Полка", "Shelf");
            if panel(ctx, "shelf", "archive", title, [446., 418.], en, |ui| {
                self.shelf.ui(ui, title, en, tx);
                false
            }) {
                self.shelf_open = false;
                self.shelf.detach();
            }
        }
        if let Some(quick) = self.quick.as_mut() {
            if panel(
                ctx,
                "quick",
                "zap",
                t(en, "Быстрые действия", "Quick Actions"),
                [520., 516.],
                en,
                |ui| quick.ui(ui, settings, tx),
            ) {
                self.quick = None;
            }
        }
        if let Some(smart) = self.smart.as_mut() {
            if panel(
                ctx,
                "paste",
                "clipboard-paste",
                t(en, "Умная вставка", "Smart Paste"),
                [700., 480.],
                en,
                |ui| smart.ui(ui, en, tx),
            ) {
                self.smart = None;
            }
        }
    }
}

pub(crate) fn panel(
    ctx: &egui::Context,
    id: &str,
    glyph: &str,
    title: &str,
    size: [f32; 2],
    en: bool,
    mut body: impl FnMut(&mut Ui) -> bool,
) -> bool {
    let viewport = egui::ViewportBuilder::default()
        .with_title(format!("Flick · {title}"))
        .with_inner_size(size)
        .with_always_on_top()
        .with_active(true)
        .with_taskbar(false)
        .with_decorations(false)
        .with_drag_and_drop(false);
    let close = ctx.show_viewport_immediate(ViewportId::from_hash_of(id), viewport, |ctx, _| {
        let mut close =
            ctx.input(|i| i.viewport().close_requested() || i.key_pressed(egui::Key::Escape));
        egui::CentralPanel::default()
            .frame(
                egui::Frame::central_panel(&ctx.style())
                    .inner_margin(14)
                    .stroke(ctx.style().visuals.window_stroke),
            )
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing = egui::vec2(8., 8.);
                ui.spacing_mut().button_padding = egui::vec2(12., 7.);
                ui.horizontal(|ui| {
                    icon(ui, glyph, 19., ui.visuals().selection.stroke.color);
                    ui.strong(RichText::new(title).size(17.));
                    let drag = ui.allocate_response(
                        egui::vec2((ui.available_width() - 40.).max(0.), 30.),
                        egui::Sense::drag(),
                    );
                    if drag.drag_started() {
                        ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                    }
                    close |= symbol(ui, "x", t(en, "Закрыть", "Close")).clicked();
                });
                ui.separator();
                close |= body(ui);
            });
        close
    });
    if close {
        ctx.request_repaint();
    }
    close
}
