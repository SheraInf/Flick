mod canvas;
mod engine;
#[cfg(test)]
mod tests;

use crate::{
    icon,
    model::{Block, Flow, DIRECTIONS},
    t, Event, Settings,
};
use egui::{Button, Color32, ComboBox, RichText, TextEdit, Ui};
use std::sync::mpsc::Sender;
type Tx = Sender<Event>;

#[derive(Default)]
pub struct Flows {
    editor: Option<Editor>,
    active: Option<engine::Job>,
}

struct Editor {
    flow: Flow,
    canvas: canvas::Canvas,
    sector: Option<usize>,
    gesture: Option<usize>,
    profile: String,
    old_sector: Option<usize>,
    old_gesture: Option<usize>,
}

fn template(kind: &str, s: &Settings) -> Flow {
    let en = s.en;
    let (name, glyph, color, steps) = match kind {
        "ocr" => (
            t(en, "Текст с экрана", "Grab text"),
            "scan-text",
            0,
            vec![
                ("capture", ""),
                ("ocr", ""),
                ("layout", ""),
                ("copy", ""),
                ("notify", t(en, "Текст скопирован", "Text copied")),
            ],
        ),
        "webp" => (
            "WebP 1080",
            "image",
            1,
            vec![
                ("image", ""),
                ("resize", "1080"),
                ("webp", ""),
                ("save", ""),
            ],
        ),
        "work" => (
            t(en, "Работа", "Work"),
            "app-window",
            2,
            vec![
                ("profile", s.profiles[s.current].name.as_str()),
                ("launch", ""),
                ("launch", ""),
                ("arrange", ""),
                ("volume", "30"),
            ],
        ),
        _ => ("", "workflow", 0, vec![]),
    };
    Flow {
        id: format!("flow-{}", engine::unique_id()),
        name: name.into(),
        icon: glyph.into(),
        color,
        hotkey: String::new(),
        blocks: steps
            .into_iter()
            .map(|(k, a)| Block {
                kind: k.into(),
                arg: a.into(),
            })
            .collect(),
    }
}

fn tone(s: &Settings, index: usize) -> Color32 {
    let [r, g, b, _] = s.tone(index);
    Color32::from_rgb(r, g, b)
}

impl Flows {
    pub fn run(&mut self, id: &str, ctx: &egui::Context, s: &mut Settings, tx: &Tx) {
        if self.active.as_ref().is_some_and(|job| !job.finished()) {
            let _ = tx.send(Event::Toast(
                t(s.en, "Цепочка уже выполняется", "A flow is already running").into(),
            ));
            return;
        }
        let Some(flow) = s.flows.iter().find(|f| f.id == id).cloned() else {
            return;
        };
        match engine::start(flow, s, ctx, tx) {
            Ok(job) => self.active = job,
            Err(problem) => {
                let _ = tx.send(Event::Toast(problem));
            }
        }
        ctx.request_repaint_of(egui::ViewportId::ROOT);
    }
    pub fn selected(&mut self, image: Option<image::RgbaImage>) {
        if let Some(job) = &self.active {
            job.selected(image);
        }
    }

    pub fn page(&mut self, ui: &mut Ui, s: &mut Settings, tx: &Tx) {
        if let Some(editor) = &mut self.editor {
            if editor.page(ui, s) {
                self.editor = None;
            }
            return;
        }
        let en = s.en;
        ui.horizontal(|ui| {
            ui.heading("Flick Flows");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button(t(en, "Создать", "New flow")).clicked() {
                    self.editor = Some(Editor::open(template("", s), s));
                }
            });
        });
        let mut delete = None;
        for flow in &s.flows {
            ui.separator();
            ui.horizontal(|ui| {
                icon(ui, &flow.icon, 22., tone(s, flow.color));
                ui.vertical(|ui| {
                    ui.set_max_width((ui.available_width() - 330.).max(128.));
                    ui.add(egui::Label::new(RichText::new(&flow.name).strong()).truncate());
                    if !flow.hotkey.is_empty() {
                        ui.weak(&flow.hotkey);
                    }
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(t(en, "Удалить", "Delete")).clicked()
                        && engine::confirm(en, t(en, "Удалить цепочку?", "Delete this flow?"))
                    {
                        delete = Some(flow.id.clone());
                    }
                    if ui.button(t(en, "Изменить", "Edit")).clicked() {
                        self.editor = Some(Editor::open(flow.clone(), s));
                    }
                    if ui.button(t(en, "Запуск", "Run")).clicked() {
                        let _ = tx.send(Event::Run(flow.id.clone(), 0));
                        ui.ctx().request_repaint();
                    }
                });
            });
        }
        if let Some(id) = delete {
            s.flows.retain(|f| f.id != id);
            for profile in &mut s.profiles {
                for slot in &mut profile.items {
                    if slot == &id {
                        *slot = "more".into();
                    }
                }
            }
            s.directions.retain(|_, v| *v != id);
            s.favorites.retain(|v| *v != id);
        }
        ui.add_space(18.);
        ui.strong(t(en, "Шаблоны", "Templates"));
        for (kind, ru, eng) in [
            (
                "ocr",
                "Область → OCR → раскладка → буфер → уведомление",
                "Region → OCR → layout → clipboard → notification",
            ),
            (
                "webp",
                "Буфер → размер → WebP → папка",
                "Clipboard → resize → WebP → folder",
            ),
            (
                "work",
                "Профиль → приложения → окна → громкость",
                "Profile → apps → windows → volume",
            ),
        ] {
            let sample = template(kind, s);
            ui.separator();
            ui.horizontal(|ui| {
                icon(ui, &sample.icon, 22., tone(s, sample.color));
                ui.vertical(|ui| {
                    ui.strong(&sample.name);
                    ui.weak(t(en, ru, eng));
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(t(en, "Настроить", "Customize")).clicked() {
                        self.editor = Some(Editor::open(sample, s));
                    }
                });
            });
        }
    }
}

impl Editor {
    fn open(flow: Flow, s: &Settings) -> Self {
        let profile = &s.profiles[s.current];
        let sector = profile.items.iter().position(|id| id == &flow.id);
        let gesture = DIRECTIONS
            .iter()
            .position(|d| s.directions.get(*d) == Some(&flow.id));
        Self {
            flow,
            canvas: canvas::Canvas::default(),
            sector,
            gesture,
            profile: profile.name.clone(),
            old_sector: sector,
            old_gesture: gesture,
        }
    }

    fn validate(&self, s: &Settings) -> Result<(), String> {
        let en = s.en;
        if self.flow.name.trim().is_empty() {
            return Err(t(en, "Введите название", "Enter a name").into());
        }
        let key = self.flow.hotkey.trim();
        if !key.is_empty() {
            if !crate::native::valid_chord(key) {
                return Err(t(en, "Проверьте сочетание клавиш", "Invalid shortcut").into());
            }
            let norm = |v: &str| {
                let value = v.to_ascii_uppercase().replace("CONTROL", "CTRL");
                let mut parts = value.split('+').map(str::trim).collect::<Vec<_>>();
                parts.sort_unstable();
                parts.join("+")
            };
            if norm(key) == norm(&s.chord)
                || s.flows
                    .iter()
                    .any(|f| f.id != self.flow.id && norm(key) == norm(&f.hotkey))
            {
                return Err(t(en, "Сочетание уже назначено", "Shortcut already assigned").into());
            }
        }
        if self.sector != self.old_sector
            && !s
                .profiles
                .iter()
                .any(|p| p.name == self.profile && self.sector.is_none_or(|i| i < p.items.len()))
        {
            return Err(t(
                en,
                "Профиль изменился. Откройте редактор заново",
                "Profile changed. Reopen the editor",
            )
            .into());
        }
        engine::validate(&self.flow.blocks, s)
    }

    fn save(&mut self, s: &mut Settings) {
        self.flow.name = self.flow.name.trim().to_owned();
        self.flow.hotkey = self.flow.hotkey.trim().to_owned();
        let id = &self.flow.id;
        if self.sector != self.old_sector {
            if let Some(profile) = s.profiles.iter_mut().find(|p| p.name == self.profile) {
                if let Some(prev) = self.old_sector {
                    if profile.items.get(prev) == Some(id) {
                        if let Some(next) = self.sector {
                            profile.items.swap(prev, next);
                        } else {
                            profile.items[prev] = "more".into();
                        }
                    }
                }
                if let Some(next) = self.sector {
                    profile.items[next] = id.clone();
                }
            }
        }
        if self.gesture != self.old_gesture {
            if let Some(prev) = self.old_gesture {
                if s.directions.get(DIRECTIONS[prev]) == Some(id) {
                    s.directions.remove(DIRECTIONS[prev]);
                }
            }
            if let Some(next) = self.gesture {
                s.directions.insert(DIRECTIONS[next].into(), id.clone());
                s.mouse = true;
            }
        }
        if let Some(item) = s.flows.iter_mut().find(|f| f.id == *id) {
            *item = self.flow.clone();
        } else {
            s.flows.push(self.flow.clone());
        }
    }

    fn page(&mut self, ui: &mut Ui, s: &mut Settings) -> bool {
        let en = s.en;
        let mut close = false;
        ui.horizontal_wrapped(|ui| {
            if ui.button(t(en, "Назад", "Back")).clicked() {
                close = engine::confirm(
                    en,
                    t(en, "Закрыть редактор без сохранения?", "Discard changes?"),
                );
            }
            icon(ui, &self.flow.icon, 22., tone(s, self.flow.color));
            ui.menu_button(t(en, "Иконка", "Icon"), |ui| {
                egui::ScrollArea::vertical()
                    .max_height(230.)
                    .show(ui, |ui| {
                        for row in crate::wheel::names().chunks(6) {
                            ui.horizontal(|ui| {
                                for &name in row {
                                    let response = icon(ui, name, 22., tone(s, self.flow.color))
                                        .interact(egui::Sense::click())
                                        .on_hover_text(name);
                                    if response.clicked() {
                                        self.flow.icon = name.into();
                                        ui.close_menu();
                                    }
                                }
                            });
                        }
                    });
            });
            ui.add(
                TextEdit::singleline(&mut self.flow.name)
                    .desired_width(162.)
                    .char_limit(40)
                    .hint_text(t(en, "Название", "Name")),
            );
            ui.add(
                TextEdit::singleline(&mut self.flow.hotkey)
                    .desired_width(140.)
                    .char_limit(40)
                    .hint_text(t(en, "Горячая клавиша", "Shortcut")),
            )
            .on_hover_text("Ctrl+Shift+F");
            for (index, (ru, eng)) in [
                ("Сиреневый", "Lilac"),
                ("Голубой", "Blue"),
                ("Мятный", "Mint"),
                ("Янтарный", "Amber"),
                ("Розовый", "Pink"),
            ]
            .iter()
            .enumerate()
            {
                let active = self.flow.color == index;
                let border = if active {
                    egui::Stroke::new(2.0_f32, ui.visuals().text_color())
                } else {
                    egui::Stroke::NONE
                };
                if ui
                    .add_sized(
                        [21., 21.],
                        Button::new("")
                            .fill(tone(s, index))
                            .stroke(border)
                            .corner_radius(10),
                    )
                    .on_hover_text(t(en, ru, eng))
                    .clicked()
                {
                    self.flow.color = index;
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            if let Some((i, p)) = s
                .profiles
                .iter()
                .enumerate()
                .find(|(_, p)| p.name == self.profile)
            {
                ui.weak(format!("{} · {}", s.profile(i), t(en, "Сектор", "Sector")));
                ComboBox::from_id_salt("flow-sector")
                    .width(120.)
                    .selected_text(self.sector.map_or("—".into(), |n| (n + 1).to_string()))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.sector, None, "—");
                        for (n, id) in p.items.iter().enumerate() {
                            ui.selectable_value(
                                &mut self.sector,
                                Some(n),
                                format!("{} · {}", n + 1, s.tool(id).0),
                            );
                        }
                    });
            }
            ui.weak(t(en, "Жест", "Gesture"));
            ComboBox::from_id_salt("flow-gesture")
                .width(92.)
                .selected_text(self.gesture.map_or("—", |n| DIRECTIONS[n]))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.gesture, None, "—");
                    for (n, &dir) in DIRECTIONS.iter().enumerate() {
                        let label = s
                            .directions
                            .get(dir)
                            .map_or_else(|| dir.into(), |id| format!("{} · {}", dir, s.tool(id).0));
                        ui.selectable_value(&mut self.gesture, Some(n), label);
                    }
                });
        });
        ui.separator();
        self.canvas.show(ui, &mut self.flow, s);
        ui.separator();
        let status = self.validate(s);
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(
                    status.is_ok(),
                    Button::new(t(en, "Сохранить", "Save")).selected(true),
                )
                .clicked()
            {
                self.save(s);
                close = true;
            }
            if let Err(problem) = status {
                ui.colored_label(ui.visuals().error_fg_color, problem);
            } else if self.gesture != self.old_gesture && self.gesture.is_some() && !s.mouse {
                ui.weak(t(
                    en,
                    "Сохранение включит жесты мыши",
                    "Saving will enable mouse gestures",
                ));
            } else {
                ui.weak(format!(
                    "{} · {}",
                    t(en, "Блоки", "Blocks"),
                    self.flow.blocks.len()
                ));
            }
        });
        close
    }
}
