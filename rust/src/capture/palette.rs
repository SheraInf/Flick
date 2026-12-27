use super::{copy_text, t, Host};
use egui::{vec2, Color32, Stroke};
use serde_json::{json, Value};

pub(super) fn formats([r, g, b]: [u8; 3]) -> [String; 3] {
    let [rf, gf, bf] = [r, g, b].map(|n| n as f32 / 255.);
    let high = rf.max(gf).max(bf);
    let low = rf.min(gf).min(bf);
    let delta = high - low;
    let light = (high + low) * 0.5;
    let hue = if delta == 0. {
        0.
    } else if high == rf {
        (gf - bf) / delta
    } else if high == gf {
        (bf - rf) / delta + 2.
    } else {
        (rf - gf) / delta + 4.
    };
    let saturation = if delta == 0. {
        0.
    } else {
        delta / (1. - (2. * light - 1.).abs())
    };
    [
        format!("#{r:02X}{g:02X}{b:02X}"),
        format!("rgb({r}, {g}, {b})"),
        format!(
            "hsl({}, {:.0}%, {:.0}%)",
            ((hue * 60.).round() as i32).rem_euclid(360),
            saturation * 100.,
            light * 100.
        ),
    ]
}

fn rgb(hex: &str) -> Option<[u8; 3]> {
    let digits = hex.strip_prefix('#')?;
    if digits.len() != 6 {
        return None;
    }
    let [_, r, g, b] = u32::from_str_radix(digits, 16).ok()?.to_be_bytes();
    Some([r, g, b])
}

#[derive(Default)]
pub(super) struct Palette {
    pub open: bool,
    choice: String,
    name: String,
}

impl Palette {
    pub fn remember(&mut self, book: &mut Value, hex: String) {
        if !book.is_object() {
            *book = json!({});
        }
        if !book["Recent"].is_array() {
            book["Recent"] = json!([]);
        }
        let recent = book["Recent"].as_array_mut().unwrap();
        recent.retain(|v| v != &hex);
        recent.insert(0, Value::String(hex.clone()));
        recent.truncate(24);
        self.choice = hex;
    }
    fn swatches(&mut self, ui: &mut egui::Ui, colors: &Value) {
        if let Some(values) = colors.as_array() {
            ui.horizontal_wrapped(|ui| {
                for hex in values.iter().filter_map(Value::as_str) {
                    if let Some([r, g, b]) = rgb(hex) {
                        let target = ui
                            .add(
                                egui::Button::new("")
                                    .fill(Color32::from_rgb(r, g, b))
                                    .stroke(if self.choice == hex {
                                        Stroke::new(2_f32, ui.visuals().selection.stroke.color)
                                    } else {
                                        Stroke::NONE
                                    })
                                    .corner_radius(6.)
                                    .min_size(vec2(34., 34.)),
                            )
                            .on_hover_text(hex);
                        target.widget_info(|| {
                            egui::WidgetInfo::labeled(egui::WidgetType::Button, true, hex)
                        });
                        if target.clicked() {
                            self.choice = hex.to_owned();
                        }
                    }
                }
            });
        }
    }
    pub fn show(&mut self, host: &Host, book: &mut Value) {
        let en = host.en;
        let title = t(en, "Палитры", "Palettes");
        if crate::actions::panel(
            &host.ctx,
            "palette",
            "palette",
            title,
            [420., 470.],
            en,
            |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    if self.choice.is_empty() {
                        self.choice = book["Recent"][0]
                            .as_str()
                            .or_else(|| {
                                book["Palettes"]
                                    .as_object()?
                                    .values()
                                    .find_map(|colors| colors[0].as_str())
                            })
                            .unwrap_or_default()
                            .to_owned();
                    }
                    if let Some([r, g, b]) = rgb(&self.choice) {
                        ui.horizontal(|ui| {
                            let (rect, _) =
                                ui.allocate_exact_size(vec2(78., 78.), egui::Sense::hover());
                            ui.painter()
                                .rect_filled(rect, 12., Color32::from_rgb(r, g, b));
                            ui.vertical(|ui| {
                                for s in formats([r, g, b]) {
                                    if ui
                                        .small_button(&s)
                                        .on_hover_text(t(en, "Копировать", "Copy"))
                                        .clicked()
                                    {
                                        host.copied(copy_text(&s));
                                    }
                                }
                            });
                        });
                    }
                    ui.add_space(14.);
                    ui.strong(t(en, "Недавние", "Recent"));
                    self.swatches(ui, &book["Recent"]);
                    if book["Recent"][0].is_null() {
                        ui.weak(t(
                            en,
                            "Сначала выберите цвет пипеткой",
                            "Pick a screen color first",
                        ));
                    }
                    if let Some(palettes) = book["Palettes"].as_object_mut() {
                        for (name, colors) in palettes {
                            ui.add_space(14.);
                            ui.horizontal(|ui| {
                                ui.strong(name);
                                if let Some(list) = colors.as_array_mut() {
                                    let pos = list.iter().position(|c| c == &self.choice);
                                    if !self.choice.is_empty()
                                        && ui
                                            .small_button(if pos.is_some() {
                                                t(en, "Убрать", "Remove")
                                            } else {
                                                t(en, "Добавить", "Add")
                                            })
                                            .clicked()
                                    {
                                        if let Some(i) = pos {
                                            list.remove(i);
                                        } else {
                                            list.push(json!(self.choice));
                                        }
                                    }
                                }
                            });
                            self.swatches(ui, colors);
                        }
                    }
                    ui.add_space(20.);
                    ui.horizontal(|ui| {
                        let response = ui.add(
                            egui::TextEdit::singleline(&mut self.name)
                                .char_limit(32)
                                .desired_width(190.)
                                .hint_text(t(en, "Название палитры", "Palette name")),
                        );
                        let name = self.name.trim();
                        let exists = book["Palettes"].get(name).is_some();
                        let enabled = !name.is_empty() && !exists;
                        let clicked = ui
                            .add_enabled(enabled, egui::Button::new(t(en, "Создать", "Create")))
                            .clicked();
                        if enabled
                            && (clicked
                                || response.lost_focus()
                                    && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                        {
                            if !book.is_object() {
                                *book = json!({});
                            }
                            if !book["Palettes"].is_object() {
                                book["Palettes"] = json!({});
                            }
                            book["Palettes"][name] = if self.choice.is_empty() {
                                json!([])
                            } else {
                                json!([self.choice])
                            };
                            self.name.clear();
                        }
                    });
                    if book["Palettes"].get(self.name.trim()).is_some() {
                        ui.weak(t(en, "Имя уже занято", "Name already used"));
                    }
                });
                false
            },
        ) {
            self.open = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn formats_and_history() {
        assert_eq!(formats([255, 0, 0])[2], "hsl(0, 100%, 50%)");
        assert_eq!(formats([255, 0, 255])[2], "hsl(300, 100%, 50%)");
        assert_eq!(formats([128, 128, 128])[2], "hsl(0, 0%, 50%)");
        let mut book = json!({"Palettes":{"A":["#FF00AB"]}});
        let mut palette = Palette::default();
        for i in 0..30 {
            palette.remember(&mut book, format!("#{i:06X}"));
        }
        palette.remember(&mut book, "#00000A".into());
        assert_eq!(book["Recent"].as_array().unwrap().len(), 24);
        assert_eq!(book["Recent"][0], "#00000A");
        assert_eq!(book["Palettes"]["A"][0], "#FF00AB");
    }
}
