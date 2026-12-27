use super::{
    native::{self, Target},
    symbol, toast, Tx,
};
use crate::{icon, t, Event, Settings};
use egui::{Button, ScrollArea, Ui};
use serde_json::{json, Value};
use std::path::Path;

pub(super) fn allowed(kind: &str, value: &str) -> bool {
    if value.is_empty() || value.contains('"') || value.chars().any(char::is_control) {
        return false;
    }
    if kind == "url" {
        let Some((scheme, rest)) = value.split_once("://") else {
            return false;
        };
        let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
        return (scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https"))
            && !value.contains('\\')
            && !value.chars().any(char::is_whitespace)
            && !authority.is_empty()
            && !authority.contains('@')
            && url::Url::parse(value).is_ok_and(|url| {
                url.has_host() && url.username().is_empty() && url.password().is_none()
            });
    }
    if !native::local(value) {
        return false;
    }
    let path = Path::new(value);
    match kind {
        "folder" => path.is_dir(),
        "exe" => {
            path.extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("exe"))
                && path.is_file()
        }
        _ => false,
    }
}

pub(super) struct Quick {
    target: Option<Target>,
    windows: Option<Vec<(Target, String, bool)>>,
    address: Option<String>,
}

impl Quick {
    pub fn new(target: Option<Target>) -> Self {
        Self {
            target,
            windows: None,
            address: None,
        }
    }
    pub fn ui(&mut self, ui: &mut Ui, settings: &mut Settings, tx: &Tx) -> bool {
        let en = settings.en;
        let mut close = false;
        let unavailable = || {
            toast(
                tx,
                t(en, "Не удалось выполнить действие", "Action unavailable"),
            )
        };
        ScrollArea::vertical().show(ui, |ui| {
            ui.weak(t(en, "Мультимедиа", "Media"));
            ui.horizontal(|ui| {
                for (key, glyph, ru, eng) in [
                    (0xb1, "skip-back", "Назад", "Previous"),
                    (
                        0xb3,
                        "play",
                        "Воспроизвести или приостановить",
                        "Play or pause",
                    ),
                    (0xb0, "skip-forward", "Далее", "Next"),
                    (0xad, "volume-x", "Без звука", "Mute"),
                    (0xae, "volume-1", "Тише", "Volume down"),
                    (0xaf, "volume-2", "Громче", "Volume up"),
                ] {
                    if key == 0xad {
                        ui.add_space(24.);
                    }
                    if symbol(ui, glyph, t(en, ru, eng)).clicked()
                        && native::press(key, false).is_err()
                    {
                        unavailable();
                    }
                }
            });
            ui.separator();
            ui.weak(t(en, "Окна и профиль", "Windows and profile"));
            ui.horizontal_wrapped(|ui| {
                let target = self.target.filter(|v| v.valid());
                let title = if target.is_some_and(|v| v.pinned()) {
                    t(en, "Открепить", "Unpin")
                } else {
                    t(en, "Поверх окон", "Pin on top")
                };
                if ui
                    .add_enabled(target.is_some(), Button::new(title))
                    .on_disabled_hover_text(t(
                        en,
                        "Вызовите меню из нужного окна",
                        "Invoke from the target window",
                    ))
                    .on_hover_text(target.map(Target::title).unwrap_or_default())
                    .clicked()
                {
                    close = target.is_some_and(Target::toggle_pin);
                    if !close {
                        unavailable();
                    }
                }
                if ui
                    .add(
                        Button::new(t(en, "Свернуть…", "Minimize…"))
                            .selected(self.windows.is_some()),
                    )
                    .clicked()
                {
                    self.windows = if self.windows.is_some() {
                        None
                    } else {
                        Some(
                            native::minimizable()
                                .into_iter()
                                .map(|w| (w, w.title(), Some(w) == target))
                                .collect(),
                        )
                    };
                }
                if ui
                    .button(t(en, "Сменить профиль", "Next profile"))
                    .clicked()
                {
                    close = tx.send(Event::Cycle).is_ok();
                    if !close {
                        unavailable();
                    }
                }
            });
            if let Some(windows) = &mut self.windows {
                if windows.is_empty() {
                    ui.weak(t(en, "Нет доступных окон", "No windows available"));
                } else {
                    for (_, name, checked) in windows.iter_mut() {
                        ui.checkbox(checked, name.as_str());
                    }
                    if ui
                        .add_enabled(
                            windows.iter().any(|w| w.2),
                            Button::new(t(en, "Свернуть выбранные", "Minimize selection")),
                        )
                        .clicked()
                    {
                        for (w, _, selected) in windows.iter() {
                            if *selected && !w.minimize() {
                                unavailable();
                            }
                        }
                        close = true;
                    }
                }
            }
            ui.separator();
            ui.weak(t(en, "Быстрый запуск", "Launchers"));
            let mut add = None;
            ui.horizontal_wrapped(|ui| {
                if ui.button(t(en, "Программа", "App")).clicked() {
                    add = rfd::FileDialog::new()
                        .add_filter("Windows", &["exe"])
                        .pick_file()
                        .map(|v| ("exe", v.to_string_lossy().into_owned()));
                }
                if ui.button(t(en, "Папка", "Folder")).clicked() {
                    add = rfd::FileDialog::new()
                        .pick_folder()
                        .map(|v| ("folder", v.to_string_lossy().into_owned()));
                }
                if ui
                    .add(Button::new(t(en, "Сайт", "Website")).selected(self.address.is_some()))
                    .clicked()
                {
                    self.address = if self.address.is_some() {
                        None
                    } else {
                        Some("https://".into())
                    };
                }
            });
            if let Some(address) = &mut self.address {
                ui.horizontal(|ui| {
                    let input = ui.add(
                        egui::TextEdit::singleline(address)
                            .char_limit(2048)
                            .desired_width((ui.available_width() - 120.).max(70.)),
                    );
                    if ui.button(t(en, "Добавить", "Add")).clicked()
                        || (input.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                    {
                        add = Some(("url", address.trim().to_owned()));
                    }
                });
            }
            if let Some((kind, value)) = add {
                if allowed(kind, &value) {
                    let item = json!({"Kind":kind,"Value":value});
                    if !settings.links.is_array() {
                        settings.links = json!([]);
                    }
                    if let Value::Array(entries) = &mut settings.links {
                        entries.retain(|e| e != &item);
                        entries.insert(0, item);
                    }
                    if kind == "url" {
                        self.address = None;
                    }
                } else {
                    toast(
                        tx,
                        t(
                            en,
                            "Выберите локальную программу, папку или адрес HTTP(S)",
                            "Choose a local app, folder or HTTP(S) URL",
                        ),
                    );
                }
            }
            let mut remove = None;
            if let Some(links) = settings.links.as_array_mut() {
                for (i, item) in links.iter().enumerate() {
                    let (Some(kind), Some(value)) = (item["Kind"].as_str(), item["Value"].as_str())
                    else {
                        continue;
                    };
                    ui.horizontal(|ui| {
                        let glyph = match kind {
                            "folder" => "folder",
                            "exe" => "app-window",
                            _ => "globe",
                        };
                        icon(ui, glyph, 17., ui.visuals().weak_text_color());
                        if ui
                            .add_sized(
                                [(ui.available_width() - 46.).max(20.), 32.],
                                Button::new(value).truncate(),
                            )
                            .on_hover_text(value)
                            .clicked()
                        {
                            close = native::launch(kind, value);
                            if !close {
                                unavailable();
                            }
                        }
                        if symbol(ui, "trash-2", t(en, "Убрать ярлык", "Remove shortcut")).clicked()
                        {
                            remove = Some(i);
                        }
                    });
                }
                if let Some(i) = remove {
                    links.remove(i);
                }
            }
        });
        close
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validate_shortcuts() {
        assert!(allowed("url", "https://example.com/path"));
        for bad in [
            "file:///C:/Windows/System32/cmd.exe",
            "javascript:alert(1)",
            "https://user:pass@example.com",
            "https:///host",
            "https://@host",
            "https://host test",
            "http://\"bad",
            "https://foo\nbar",
        ] {
            assert!(!allowed("url", bad), "{bad}");
        }
        assert!(!allowed("exe", r"\\remote\run.exe"));
        assert!(!allowed("exe", "cmd.exe /c echo hello"));
        let exe = std::env::current_exe()
            .unwrap()
            .to_string_lossy()
            .to_string();
        assert!(!allowed("exe", &format!("{exe} /switch")));
        assert!(allowed("exe", &exe));
    }
}
