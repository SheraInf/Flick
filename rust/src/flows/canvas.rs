use super::{t, tone, Block, Flow, Settings};
use crate::{icon, wheel::ui_icon};
use egui::{self, vec2, Align2, Button, FontId, Key, Rect, ScrollArea, Sense, Ui};

const TYPES: &[(&str, &str, &str, &str)] = &[
    ("capture", "scan-line", "Область экрана", "Screen area"),
    ("image", "image", "Фото из буфера", "Clipboard image"),
    (
        "text",
        "clipboard-paste",
        "Текст из буфера",
        "Clipboard text",
    ),
    ("ocr", "scan-text", "Распознать текст", "Recognize text"),
    ("layout", "keyboard", "Раскладка", "Fix layout"),
    ("json", "code-xml", "Формат JSON", "Format JSON"),
    ("plain", "type", "Простой текст", "Plain text"),
    ("upper", "arrow-up", "Верхний регистр", "Uppercase"),
    ("lower", "arrow-down", "Нижний регистр", "Lowercase"),
    ("trim", "shrink", "Убрать пробелы", "Trim spaces"),
    (
        "lines",
        "separator-horizontal",
        "В одну строку",
        "Join lines",
    ),
    ("list", "list", "Список", "List"),
    ("unique", "copy-check", "Без дубликатов", "Unique lines"),
    ("resize", "expand", "Размер", "Resize"),
    ("webp", "image", "В WebP", "To WebP"),
    ("copy", "copy", "Скопировать", "Copy"),
    ("save", "save", "Сохранить", "Save"),
    ("notify", "panel-left", "Уведомление", "Notification"),
    ("profile", "user-round", "Профиль", "Profile"),
    ("launch", "app-window", "Приложение", "Launch app"),
    ("arrange", "columns-2", "Разложить окна", "Arrange windows"),
    ("volume", "volume-2", "Громкость", "Volume"),
];

fn title(kind: &str, en: bool) -> (&'static str, &'static str) {
    TYPES
        .iter()
        .find(|i| i.0 == kind)
        .map(|i| (i.1, t(en, i.2, i.3)))
        .unwrap_or(("circle-help", t(en, "Неизвестный блок", "Unknown block")))
}

#[derive(Clone, Copy)]
enum Drag {
    New(&'static str),
    Move(usize),
}

pub(super) struct Canvas {
    zoom: i32,
    selected: usize,
    connect: Option<usize>,
    undo: Vec<Vec<Block>>,
    redo: Vec<Vec<Block>>,
}

impl Default for Canvas {
    fn default() -> Self {
        Self {
            zoom: 100,
            selected: 0,
            connect: None,
            undo: vec![],
            redo: vec![],
        }
    }
}

impl Canvas {
    fn insert(&mut self, blocks: &mut Vec<Block>, mut at: usize, payload: Drag, s: &Settings) {
        if at > blocks.len() {
            return;
        }
        let block = match payload {
            Drag::Move(i) => {
                if i >= blocks.len() {
                    return;
                }
                if i < at {
                    at -= 1;
                }
                blocks.remove(i)
            }
            Drag::New(kind) => {
                if blocks.len() >= 64 {
                    return;
                }
                let arg = match kind {
                    "resize" => "1080",
                    "volume" => "30",
                    "profile" => s.profiles[s.current].name.as_str(),
                    _ => "",
                };
                Block {
                    kind: kind.into(),
                    arg: arg.into(),
                }
            }
        };
        blocks.insert(at, block);
        self.selected = at;
        self.connect = None;
    }

    fn history(&mut self, blocks: &mut Vec<Block>, undo: bool) {
        let (src, dst) = if undo {
            (&mut self.undo, &mut self.redo)
        } else {
            (&mut self.redo, &mut self.undo)
        };
        if let Some(other) = src.pop() {
            dst.push(std::mem::replace(blocks, other));
            self.selected = self.selected.min(blocks.len().saturating_sub(1));
            self.connect = None;
        }
    }

    pub fn show(&mut self, ui: &mut Ui, flow: &mut Flow, s: &Settings) {
        let en = s.en;
        let blocks = &mut flow.blocks;
        ui.horizontal_wrapped(|ui| {
            let key = |k| {
                ui.input(|i| i.modifiers.ctrl && i.key_pressed(k))
                    && !ui.ctx().wants_keyboard_input()
            };
            let (z, y) = (key(Key::Z), key(Key::Y));
            if ui
                .add_enabled(
                    !self.undo.is_empty(),
                    Button::new(t(en, "Отменить", "Undo")),
                )
                .on_hover_text("Ctrl+Z")
                .clicked()
                || z
            {
                self.history(blocks, true);
            }
            if ui
                .add_enabled(
                    !self.redo.is_empty(),
                    Button::new(t(en, "Повторить", "Redo")),
                )
                .on_hover_text("Ctrl+Y")
                .clicked()
                || y
            {
                self.history(blocks, false);
            }
            if ui.add_enabled(self.zoom > 60, Button::new("−")).clicked() {
                self.zoom -= 10;
            }
            ui.label(format!("{}%", self.zoom));
            if ui.add_enabled(self.zoom < 160, Button::new("+")).clicked() {
                self.zoom += 10;
            }
            if self.connect.is_some() {
                ui.weak(t(en, "Выберите следующий блок", "Choose successor"));
            }
        });
        let before = blocks.clone();
        let mut drop = None;
        let mut select = None;
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(
                vec2(196., 286.),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ScrollArea::vertical()
                        .id_salt("flow-palette")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            for &(kind, glyph, ru, eng) in TYPES {
                                let group = match kind {
                                    "capture" => t(en, "Источник", "Input"),
                                    "ocr" => t(en, "Текст", "Text"),
                                    "resize" => t(en, "Изображение", "Image"),
                                    "copy" => t(en, "Результат", "Output"),
                                    "profile" => t(en, "Система", "System"),
                                    _ => "",
                                };
                                if !group.is_empty() {
                                    ui.weak(group);
                                }
                                ui.horizontal(|ui| {
                                    icon(ui, glyph, 16., ui.visuals().weak_text_color());
                                    let response = ui
                                        .add_enabled(
                                            blocks.len() < 64,
                                            Button::new(t(en, ru, eng))
                                                .frame(false)
                                                .sense(Sense::click_and_drag()),
                                        )
                                        .on_hover_text(t(
                                            en,
                                            "Нажмите или перетащите в цепочку",
                                            "Click or drag into the sequence",
                                        ));
                                    response.dnd_set_drag_payload(Drag::New(kind));
                                    if response.clicked() {
                                        drop = Some((blocks.len(), Drag::New(kind)));
                                    }
                                });
                            }
                        });
                },
            );
            ui.separator();
            let width = ui.available_width().max(240.);
            ui.allocate_ui_with_layout(
                vec2(width, 286.),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ScrollArea::both()
                        .id_salt("flow-chain")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            let zoom = self.zoom as f32 / 100.;
                            let pitch = 63. * zoom;
                            let node = vec2(304., 43.) * zoom;
                            let total = (blocks.len() as f32 * pitch + 24.).max(268.);
                            let (rect, response) = ui.allocate_exact_size(
                                vec2((width - 18.).max(node.x + 22.), total),
                                Sense::hover(),
                            );
                            let accent = tone(s, flow.color);
                            let painter = ui.painter();
                            if blocks.is_empty() {
                                painter.text(
                                    rect.center(),
                                    Align2::CENTER_CENTER,
                                    t(
                                        en,
                                        "Перетащите сюда первый блок",
                                        "Drag your first block here",
                                    ),
                                    FontId::proportional(14.),
                                    ui.visuals().weak_text_color(),
                                );
                            }
                            for (n, block) in blocks.iter().enumerate() {
                                let center = egui::pos2(
                                    rect.center().x,
                                    rect.min.y + (n as f32 + 0.5) * pitch,
                                );
                                let bounds = Rect::from_center_size(center, node);
                                let r = ui
                                    .interact(
                                        bounds,
                                        ui.id().with(("block", n)),
                                        Sense::click_and_drag(),
                                    )
                                    .on_hover_cursor(egui::CursorIcon::Grab);
                                r.dnd_set_drag_payload(Drag::Move(n));
                                if r.clicked() {
                                    select = Some(n);
                                }
                                let active = n == self.selected;
                                let stroke = if active || r.has_focus() {
                                    egui::Stroke::new(1.5_f32, accent)
                                } else {
                                    ui.visuals().window_stroke
                                };
                                let fill = if active {
                                    ui.visuals().selection.bg_fill
                                } else if r.hovered() {
                                    ui.visuals().widgets.hovered.bg_fill
                                } else {
                                    ui.visuals().faint_bg_color
                                };
                                painter.rect(bounds, 10., fill, stroke, egui::StrokeKind::Inside);
                                let (glyph, label) = title(&block.kind, en);
                                let left = bounds.left_center();
                                ui_icon(
                                    ui,
                                    glyph,
                                    Rect::from_center_size(
                                        left + vec2(21. * zoom, 0.),
                                        vec2(18., 18.) * zoom,
                                    ),
                                    accent,
                                );
                                let text = if active {
                                    ui.visuals().selection.stroke.color
                                } else {
                                    ui.visuals().text_color()
                                };
                                painter.text(
                                    left + vec2(41. * zoom, 0.),
                                    Align2::LEFT_CENTER,
                                    format!("{}   {}", n + 1, label),
                                    FontId::proportional(14. * zoom),
                                    text,
                                );
                                ui_icon(
                                    ui,
                                    "grip-vertical",
                                    Rect::from_center_size(
                                        bounds.right_center() - vec2(19. * zoom, 0.),
                                        vec2(16., 16.) * zoom,
                                    ),
                                    text,
                                );
                                if n + 1 < blocks.len() {
                                    ui_icon(
                                        ui,
                                        "arrow-down",
                                        Rect::from_center_size(
                                            center + vec2(0., pitch / 2.),
                                            vec2(16., 16.) * zoom,
                                        ),
                                        accent,
                                    );
                                }
                                r.widget_info(|| {
                                    egui::WidgetInfo::selected(
                                        egui::WidgetType::Button,
                                        true,
                                        active,
                                        label,
                                    )
                                });
                                if !block.arg.is_empty() {
                                    r.on_hover_text(&block.arg);
                                }
                            }
                            if let Some(drag) = response.dnd_hover_payload::<Drag>() {
                                if let Some(pos) = ui.input(|i| i.pointer.interact_pos()) {
                                    let at = (((pos.y - rect.top()) / pitch).round() as usize)
                                        .min(blocks.len());
                                    let y = rect.top() + at as f32 * pitch + 2.;
                                    painter.hline(rect.x_range(), y, (2., accent));
                                    let kind = match *drag {
                                        Drag::Move(n) => blocks.get(n).map_or("", |b| &b.kind),
                                        Drag::New(k) => k,
                                    };
                                    painter.text(
                                        pos + vec2(12., 8.),
                                        Align2::LEFT_TOP,
                                        title(kind, en).1,
                                        FontId::proportional(13.),
                                        accent,
                                    );
                                    if response.dnd_release_payload::<Drag>().is_some() {
                                        drop = Some((at, *drag));
                                    }
                                }
                            }
                        });
                },
            );
        });
        if let Some(n) = select {
            if let Some(from) = self.connect.take() {
                if n != from {
                    drop = Some((from + 1, Drag::Move(n)));
                }
            } else {
                self.selected = n;
            }
        }
        if let Some((at, payload)) = drop {
            self.insert(blocks, at, payload, s);
        }
        if self.selected < blocks.len() {
            let n = self.selected;
            ui.horizontal_wrapped(|ui| {
                ui.strong(format!("{} · {}", n + 1, title(&blocks[n].kind, en).1));
                if ui
                    .add_enabled(n > 0, Button::new(t(en, "Выше", "Up")))
                    .clicked()
                {
                    blocks.swap(n, n - 1);
                    self.selected -= 1;
                    self.connect = None;
                }
                if ui
                    .add_enabled(n + 1 < blocks.len(), Button::new(t(en, "Ниже", "Down")))
                    .clicked()
                {
                    blocks.swap(n, n + 1);
                    self.selected += 1;
                    self.connect = None;
                }
                if ui
                    .add_enabled(
                        blocks.len() > 1,
                        Button::new(t(en, "Связать", "Connect")).selected(self.connect.is_some()),
                    )
                    .clicked()
                {
                    self.connect = if self.connect.is_some() {
                        None
                    } else {
                        Some(n)
                    };
                }
                if ui.button(t(en, "Удалить блок", "Remove block")).clicked() {
                    blocks.remove(n);
                    self.connect = None;
                    self.selected = n.saturating_sub(1);
                }
            });
            if let Some(block) = blocks.get_mut(self.selected) {
                ui.push_id(self.selected, |ui| argument(ui, block, s));
            }
        }
        if *blocks != before {
            if self.undo.len() >= 80 {
                self.undo.remove(0);
            }
            self.undo.push(before);
            self.redo.clear();
        }
    }
}

fn argument(ui: &mut Ui, b: &mut Block, s: &Settings) {
    let en = s.en;
    ui.horizontal_wrapped(|ui| match b.kind.as_str() {
        "notify" | "volume" | "resize" => {
            let message = b.kind == "notify";
            let title = match b.kind.as_str() {
                "notify" => t(en, "Текст", "Message"),
                "volume" => "%",
                _ => "px",
            };
            ui.label(title);
            ui.add(
                egui::TextEdit::singleline(&mut b.arg)
                    .desired_width(if message { 340. } else { 76. })
                    .char_limit(if message { 200 } else { 4 }),
            );
        }
        "profile" => {
            let name = s
                .profiles
                .iter()
                .position(|p| p.name == b.arg)
                .map(|i| s.profile(i))
                .unwrap_or("—");
            egui::ComboBox::from_id_salt("flow-profile")
                .selected_text(name)
                .show_ui(ui, |ui| {
                    for (i, p) in s.profiles.iter().enumerate() {
                        ui.selectable_value(&mut b.arg, p.name.clone(), s.profile(i));
                    }
                });
        }
        "launch" | "save" => {
            let exe = b.kind == "launch";
            let caption = if exe {
                t(en, "Выбрать EXE", "Choose EXE")
            } else {
                t(en, "Выбрать папку", "Choose folder")
            };
            if ui.button(caption).clicked() {
                let dialog = rfd::FileDialog::new();
                let chosen = if exe {
                    dialog.add_filter("Windows", &["exe"]).pick_file()
                } else {
                    dialog.pick_folder()
                };
                if let Some(path) = chosen {
                    b.arg = path.to_string_lossy().to_string();
                }
            }
            if !b.arg.is_empty() {
                ui.add(egui::Label::new(&b.arg).truncate())
                    .on_hover_text(&b.arg);
            }
        }
        _ => {}
    });
}
