use super::{native::Target, toast, Tx};
use crate::{icon, t};
use egui::{Button, ScrollArea, Ui};
use std::collections::HashSet;

fn layout(input: &str) -> String {
    const US: &str =
        "\x60qwertyuiop[]asdfghjkl;'zxcvbnm,./~QWERTYUIOP{}ASDFGHJKL:\"ZXCVBNM<>?@#$^&|";
    const RU: &str = "ёйцукенгшщзхъфывапролджэячсмитьбю.ЁЙЦУКЕНГШЩЗХЪФЫВАПРОЛДЖЭЯЧСМИТЬБЮ,\"№;:?/";
    let latin = input.chars().filter(char::is_ascii_alphabetic).count();
    let ru = input
        .chars()
        .filter(|&c| matches!(c, 'А'..='я' | 'Ё' | 'ё'))
        .count();
    let (from, to) = if latin >= ru { (US, RU) } else { (RU, US) };
    let keys: std::collections::HashMap<_, _> = from.chars().zip(to.chars()).collect();
    input
        .chars()
        .map(|c| keys.get(&c).copied().unwrap_or(c))
        .collect()
}

pub fn transform(id: &str, input: &str) -> Result<String, String> {
    let normalized;
    let lines = if matches!(id, "trim" | "lines" | "list" | "unique") {
        normalized = input.replace("\r\n", "\n");
        normalized.as_str()
    } else {
        ""
    }
    .split(['\r', '\n', '\u{85}', '\u{c}', '\u{2028}', '\u{2029}']);
    Ok(match id {
        "plain" => input.to_owned(),
        "layout" => layout(input),
        "upper" => input.to_uppercase(),
        "lower" => input.to_lowercase(),
        "trim" => lines
            .map(|s| s.split_whitespace().collect::<Vec<_>>().join(" "))
            .collect::<Vec<_>>()
            .join("\r\n"),
        "lines" => lines
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" "),
        "list" => lines
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| format!("• {s}"))
            .collect::<Vec<_>>()
            .join("\r\n"),
        "unique" => {
            let mut seen = HashSet::new();
            lines
                .filter(|s| seen.insert(*s))
                .collect::<Vec<_>>()
                .join("\r\n")
        }
        "json" => serde_json::from_str::<serde_json::Value>(input)
            .and_then(|v| serde_json::to_string_pretty(&v))
            .map_err(|_| "Invalid JSON syntax")?,
        _ => return Err("Unknown text transform".into()),
    })
}

pub(super) struct Smart {
    source: String,
    mode: &'static str,
    target: Option<Target>,
    output: Result<String, String>,
    chars: usize,
    preview: String,
}

impl Smart {
    pub fn read(target: Option<Target>) -> Option<Self> {
        let source = arboard::Clipboard::new().ok()?.get_text().ok()?;
        if source.is_empty() {
            return None;
        }
        let mut view = Self {
            source,
            target,
            mode: "plain",
            output: Ok(String::new()),
            chars: 0,
            preview: String::new(),
        };
        view.select("plain");
        Some(view)
    }

    fn select(&mut self, mode: &'static str) {
        self.mode = mode;
        self.output = transform(mode, &self.source);
        let text = self.output.as_deref().unwrap_or_default();
        self.chars = text.chars().count();
        self.preview = text.chars().take(16384).collect();
        if self.chars > 16384 {
            self.preview.push('…');
        }
    }

    pub fn ui(&mut self, ui: &mut Ui, en: bool, tx: &Tx) -> bool {
        let mut close = false;
        ui.horizontal_top(|ui| {
            ui.allocate_ui(egui::vec2(225., ui.available_height()), |ui| {
                ScrollArea::vertical().id_salt("modes").show(ui, |ui| {
                    for (id, glyph, ru, eng) in [
                        ("plain", "type", "Без форматирования", "Plain text"),
                        ("layout", "keyboard", "Сменить раскладку", "Switch layout"),
                        ("upper", "arrow-up", "Верхний регистр", "Uppercase"),
                        ("lower", "arrow-down", "Нижний регистр", "Lowercase"),
                        ("trim", "shrink", "Убрать пробелы", "Trim spaces"),
                        (
                            "lines",
                            "separator-horizontal",
                            "В одну строку",
                            "Join lines",
                        ),
                        ("list", "list", "Собрать список", "Create list"),
                        ("unique", "copy-check", "Убрать дубликаты", "Unique lines"),
                        ("json", "code-xml", "Форматировать JSON", "Format JSON"),
                    ] {
                        ui.horizontal(|ui| {
                            icon(
                                ui,
                                glyph,
                                16.,
                                if self.mode == id {
                                    ui.visuals().selection.stroke.color
                                } else {
                                    ui.visuals().weak_text_color()
                                },
                            );
                            if ui
                                .add_sized(
                                    [ui.available_width(), 34.],
                                    Button::new(t(en, ru, eng))
                                        .frame(self.mode == id)
                                        .selected(self.mode == id),
                                )
                                .clicked()
                            {
                                self.select(id);
                            }
                        });
                    }
                });
            });
            ui.separator();
            ui.vertical(|ui| {
                if self.output.is_err() {
                    ui.colored_label(
                        ui.visuals().error_fg_color,
                        t(en, "Проверьте синтаксис JSON", "Invalid JSON syntax"),
                    );
                } else {
                    ui.weak(format!(
                        "{}   ·   {} {}",
                        t(en, "Предпросмотр", "Preview"),
                        self.chars,
                        t(en, "симв.", "chars")
                    ));
                }
                let height = (ui.available_height() - 54.).max(40.);
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.set_min_size(egui::vec2(ui.available_width(), height - 14.));
                    ScrollArea::vertical()
                        .id_salt(self.mode)
                        .max_height(height - 14.)
                        .show(ui, |ui| {
                            ui.add(egui::Label::new(&self.preview).wrap().selectable(false));
                        });
                });
                let result = self.output.as_deref().unwrap_or_default();
                ui.add_enabled_ui(!result.is_empty(), |ui| {
                    ui.horizontal(|ui| {
                        if ui.button(t(en, "Копировать", "Copy")).clicked() {
                            if crate::capture::copy_text(result).is_ok() {
                                toast(tx, t(en, "Скопировано", "Copied"));
                                close = true;
                            } else {
                                toast(tx, t(en, "Буфер обмена занят", "Clipboard is busy"));
                            }
                        }
                        if let Some(target) = self.target {
                            if ui
                                .add(Button::new(t(en, "Вставить", "Paste")).selected(true))
                                .clicked()
                            {
                                close = target.paste(result).is_ok();
                                if !close {
                                    toast(
                                        tx,
                                        t(
                                            en,
                                            "Вставка отменена. Проверьте исходное окно",
                                            "Paste canceled. Check the original window",
                                        ),
                                    );
                                }
                            }
                        }
                    });
                });
            });
        });
        close
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn paste_transforms() {
        for (id, s, out) in [
            ("plain", " x\r\n ", " x\r\n "),
            ("layout", "Ghbdtn", "Привет"),
            ("layout", "Руддщ", "Hello"),
            ("upper", "привет", "ПРИВЕТ"),
            ("lower", "HELLO", "hello"),
            ("trim", "\t a   b\n c ", "a b\r\nc"),
            ("lines", "a\r\n\nb \n c", "a b c"),
            ("list", "a\n\nb", "• a\r\n• b"),
            ("unique", "A\nA\nb\ra", "A\r\nb\r\na"),
            ("json", r#"{"n":"текст"}"#, "{\n  \"n\": \"текст\"\n}"),
        ] {
            assert_eq!(transform(id, s).unwrap(), out);
        }
        assert!(transform("json", "[").is_err());
        assert!(transform("unknown", "").is_err());
    }
}
