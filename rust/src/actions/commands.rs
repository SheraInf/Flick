//! Search is limited to Flick actions. The query never leaves this window.
use super::{native::Target, panel, transform};
use crate::{model::TOOLS, t, wheel, Settings};
use egui::{self, Align2, FontId, Key, Modifiers, Sense, Ui};

struct Entry<'a> {
    id: &'a str,
    title: &'a str,
    hint: &'a str,
    glyph: &'a str,
    rank: u8,
}

fn normalize(s: &str) -> String {
    s.to_lowercase().replace('ё', "е")
}

fn rank(query: &str, names: &[&str], extra: &str) -> Option<u8> {
    if query.is_empty() {
        return Some(0);
    }
    let names = names.iter().map(|s| normalize(s)).collect::<Vec<_>>();
    if names.iter().any(|s| s == query) {
        return Some(0);
    }
    if names
        .iter()
        .any(|s| s.starts_with(query) || s.split_whitespace().any(|w| w.starts_with(query)))
    {
        return Some(1);
    }
    let index = format!("{} {}", names.join(" "), normalize(extra));
    query
        .split_whitespace()
        .all(|word| index.contains(word))
        .then_some(2)
}

fn matches<'a>(settings: &'a Settings, input: &str) -> Vec<Entry<'a>> {
    let query = normalize(input.trim());
    let other = (!query.is_empty())
        .then(|| transform("layout", &query).ok())
        .flatten()
        .map(|s| normalize(&s));
    let en = settings.en;
    let mut rows = Vec::new();
    let mut add = |id: &'a str,
                   ru: &'a str,
                   eng: &'a str,
                   hint_ru: &'a str,
                   hint_en: &'a str,
                   glyph: &'a str| {
        let aliases = match id {
            "text" => "ocr text grab распознавание скопировать текст",
            "pin" => "закрепить фрагмент поверх окон",
            "color" => "пипетка color picker цвет hex rgb hsl",
            "shot" => "скриншот screenshot снимок",
            "translate" => "ocr переводчик translate перевод с экрана",
            "type-translate" => "переводчик ввод вручную translate offline",
            "freeze" => "разметка карандаш annotate рисовать заморозить",
            "paste" => "smart paste json раскладка регистр пробелы",
            "qr" => "qr код создать generate",
            "qr-scan" => "сканер qr код экран scan",
            "qr-image" => "сканер qr код картинка буфер clipboard",
            "settings" => "настройки скачать офлайн offline обновления update язык language",
            "quick" => "громкость музыка звук volume media окна",
            _ => "",
        };
        let names = [ru, eng];
        let extra = format!("{hint_ru} {hint_en} {aliases}");
        let Some(rank) = rank(&query, &names, &extra).or_else(|| {
            other
                .as_deref()
                .filter(|q| *q != query)
                .and_then(|q| rank(q, &names, &extra))
                .map(|r| r + 3)
        }) else {
            return;
        };
        rows.push(Entry {
            id,
            title: if en { eng } else { ru },
            hint: if en { hint_en } else { hint_ru },
            glyph,
            rank,
        });
    };
    for &(id, _, ru, eng, rh, eh) in TOOLS {
        if id != "commands" {
            add(id, ru, eng, rh, eh, settings.tool(id).1)
        }
    }
    add(
        "type-translate",
        "Перевести текст",
        "Translate text",
        "Ввести или вставить текст вручную",
        "Type or paste text",
        "languages",
    );
    add(
        "qr-image",
        "QR из буфера",
        "QR from clipboard",
        "Считать код с изображения в буфере",
        "Read a code from a clipboard image",
        "scan-qr",
    );
    for f in &settings.flows {
        add(
            &f.id,
            &f.name,
            &f.name,
            "Запустить автоматизацию",
            "Run flow",
            &f.icon,
        );
    }
    rows.sort_by_key(|row| (row.rank, !settings.favorite(row.id)));
    rows
}

#[derive(Default)]
pub(super) struct Commands {
    target: Option<Target>,
    query: String,
    selected: usize,
    focus: bool,
}

impl Commands {
    fn query_id() -> egui::Id {
        egui::Id::new("flick-command-query")
    }

    // egui keeps the undo buffer after the viewport is closed.
    pub(super) fn clear_history(ctx: &egui::Context) {
        ctx.data_mut(|data| data.remove::<egui::text_edit::TextEditState>(Self::query_id()));
    }

    pub fn new(target: Option<Target>) -> Self {
        Self {
            target,
            focus: true,
            ..Default::default()
        }
    }

    pub fn show(
        &mut self,
        ctx: &egui::Context,
        s: &mut Settings,
    ) -> (bool, Option<(String, isize)>) {
        let mut launch = None;
        let close = panel(
            ctx,
            "commands",
            "search",
            t(s.en, "Поиск команд", "Find a command"),
            [530., 492.],
            s.en,
            |ui| {
                if ui.input(|i| i.viewport().close_requested() || i.key_pressed(Key::Escape)) {
                    return true;
                }
                let (run, favorite) = self.body(ui, s);
                if let Some(id) = favorite {
                    s.toggle_favorite(&id);
                    self.selected = matches(s, &self.query)
                        .iter()
                        .position(|item| item.id == id)
                        .unwrap_or(0);
                    self.focus = true;
                }
                if let Some(id) = run {
                    let target = self
                        .target
                        .filter(|target| target.valid())
                        .map_or(0, Target::handle);
                    launch = Some((id, target));
                    ui.ctx()
                        .send_viewport_cmd(egui::ViewportCommand::Visible(false));
                }
                launch.is_some()
            },
        );
        if close {
            Self::clear_history(ctx);
        }
        (close, launch)
    }

    fn body(&mut self, ui: &mut Ui, s: &Settings) -> (Option<String>, Option<String>) {
        let en = s.en;
        let id = Self::query_id();
        let focus = std::mem::take(&mut self.focus);
        if focus {
            ui.memory_mut(|m| m.request_focus(id));
        }
        let active = ui.memory(|m| m.has_focus(id));
        let pressed = |key, mods| active && ui.input_mut(|i| i.consume_key(mods, key));
        let up = pressed(Key::ArrowUp, Modifiers::NONE);
        let down = pressed(Key::ArrowDown, Modifiers::NONE);
        let enter = pressed(Key::Enter, Modifiers::NONE);
        let pin = pressed(Key::P, Modifiers::CTRL);
        let field = ui.add(
            egui::TextEdit::singleline(&mut self.query)
                .id(id)
                .desired_width(f32::INFINITY)
                .char_limit(120)
                .hint_text(t(
                    en,
                    "Инструмент или автоматизация…",
                    "Search tools and flows…",
                ))
                .margin(egui::Margin::symmetric(12, 9)),
        );
        if field.changed() {
            self.selected = 0
        }
        let rows = matches(s, &self.query);
        let n = rows.len();
        if n == 0 {
            ui.add_space(18.);
            ui.vertical_centered(|ui| {
                ui.label(t(en, "Ничего не найдено", "No results"));
                ui.weak(t(en, "Попробуйте другое название", "Try a different name"));
            });
            return (None, None);
        }
        self.selected = self.selected.min(n - 1);
        if up {
            self.selected = (self.selected + n - 1) % n
        }
        if down {
            self.selected = (self.selected + 1) % n
        }
        let mut run = enter.then(|| rows[self.selected].id.to_owned());
        let mut favorite = pin.then(|| rows[self.selected].id.to_owned());
        let height = (ui.available_height() - 48.).max(55.);
        let accent = ui.visuals().selection.stroke.color;
        egui::ScrollArea::vertical()
            .id_salt("results")
            .max_height(height)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 4.;
                for (i, row) in rows.iter().enumerate() {
                    let saved = s.favorite(row.id);
                    let (area, _) = ui
                        .allocate_exact_size(egui::vec2(ui.available_width(), 48.), Sense::hover());
                    let mut button = area;
                    button.max.x -= 42.;
                    let response = ui
                        .interact(button, id.with(row.id), Sense::click())
                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                    response.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::WidgetType::Button, true, row.title)
                    });
                    if response.clicked() {
                        run = Some(row.id.to_owned())
                    }
                    let selected = self.selected == i;
                    if selected && (focus || up || down || field.changed()) {
                        response.scroll_to_me(None)
                    }
                    let painter = ui.painter();
                    if selected || response.hovered() || response.has_focus() {
                        painter.rect_filled(
                            area,
                            9.,
                            if selected {
                                accent.gamma_multiply(0.14)
                            } else {
                                ui.visuals().widgets.hovered.weak_bg_fill
                            },
                        );
                    }
                    if selected {
                        painter.rect_filled(
                            egui::Rect::from_center_size(
                                egui::pos2(area.left() + 2., area.center().y),
                                egui::vec2(3., 20.),
                            ),
                            2.,
                            accent,
                        );
                    }
                    let center = area.center();
                    let icon_at = |x| {
                        egui::Rect::from_center_size(
                            egui::pos2(x, center.y),
                            egui::Vec2::splat(18.),
                        )
                    };
                    wheel::ui_icon(
                        ui,
                        row.glyph,
                        icon_at(area.left() + 22.),
                        if selected {
                            accent
                        } else {
                            ui.visuals().text_color()
                        },
                    );
                    let text = ui
                        .painter()
                        .with_clip_rect(ui.clip_rect().intersect(button));
                    for (label, y, size, color) in [
                        (row.title, -10., 15., ui.visuals().text_color()),
                        (row.hint, 10., 13., crate::ui::muted(ui)),
                    ] {
                        text.text(
                            egui::pos2(area.left() + 43., center.y + y),
                            Align2::LEFT_CENTER,
                            label,
                            FontId::proportional(size),
                            color,
                        );
                    }
                    let label = if saved {
                        t(en, "Убрать из избранного", "Remove from favorites")
                    } else {
                        t(en, "В избранное", "Add to favorites")
                    };
                    let glyph = icon_at(area.right() - 23.);
                    let mark = ui
                        .interact(glyph.expand(10.), id.with(("fav", row.id)), Sense::click())
                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                    mark.widget_info(|| {
                        egui::WidgetInfo::labeled(
                            egui::WidgetType::Button,
                            true,
                            format!("{label} · {}", row.title),
                        )
                    });
                    if mark.hovered() || mark.has_focus() {
                        painter.rect_filled(
                            glyph.expand(6.),
                            6.,
                            ui.visuals().widgets.hovered.weak_bg_fill,
                        );
                    }
                    wheel::ui_icon(
                        ui,
                        if saved && mark.hovered() {
                            "pin-off"
                        } else {
                            "pin"
                        },
                        glyph,
                        if saved || mark.hovered() {
                            accent
                        } else {
                            ui.visuals().weak_text_color()
                        },
                    );
                    if mark.on_hover_text(label).clicked() {
                        favorite = Some(row.id.to_owned())
                    }
                }
            });
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 6.;
            for (key, ru, eng) in [
                ("↑ ↓", "Выбор", "Select"),
                ("Enter", "Запуск", "Run"),
                ("Ctrl+P", "Избранное", "Favorite"),
                ("Esc", "Закрыть", "Close"),
            ] {
                crate::ui::keycap(ui, key);
                ui.label(
                    egui::RichText::new(t(en, ru, eng))
                        .size(13.)
                        .color(crate::ui::muted(ui)),
                );
                ui.add_space(4.);
            }
        });
        (run, favorite)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::Event;

    #[test]
    fn bilingual_search_and_layout() {
        let mut s = Settings::default();
        for en in [false, true] {
            s.en = en;
            for (q, id) in [
                ("  ПЕРЕВОД ", "translate"),
                ("color", "color"),
                ("ЕЩЕ", "more"),
                ("gbgtnrf", "color"),
                ("ещё", "more"),
                ("еуче", "text"),
                ("QR буфер", "qr-image"),
                ("json", "paste"),
                ("вручную", "type-translate"),
            ] {
                assert_eq!(matches(&s, q).first().map(|r| r.id), Some(id), "{q}");
            }
            assert!(matches(&s, "cmd.exe /c echo").is_empty());
            assert!(!matches(&s, "").iter().any(|r| r.id == "commands"));
        }
    }

    #[test]
    fn old_settings_and_favorite_cleanup() {
        let mut s: Settings = serde_json::from_str("{}").unwrap();
        assert!(s.favorites.is_empty());
        let menu = s.slots("", false);
        s.flows.push(crate::model::Flow {
            id: "flow-test".into(),
            name: "Печать отчёта".into(),
            ..Default::default()
        });
        s.toggle_favorite("flow-test");
        assert_eq!(matches(&s, "")[0].id, "flow-test");
        assert_eq!(matches(&s, "отчета")[0].id, "flow-test");
        s.toggle_favorite("flow-test");
        assert!(!s.favorite("flow-test"));
        s.favorites = [
            "flow-test",
            "qr-image",
            "qr-image",
            "commands",
            "missing",
            "pin",
        ]
        .map(str::to_owned)
        .into();
        s.flows.pop();
        s.clean();
        assert_eq!(s.favorites, ["qr-image", "pin"]);
        assert_eq!(matches(&s, "qr")[0].id, "qr-image");
        assert_eq!(matches(&s, "Создать QR")[0].id, "qr");
        assert_eq!(menu, s.slots("", false));
    }

    #[test]
    fn close_discards_undo_history_and_cancels_launch() {
        let ctx = egui::Context::default();
        let mut s = Settings::default();
        let mut cmd = Commands::new(None);
        let frame = |cmd: &mut Commands, s: &mut Settings, events| {
            let mut result = (false, None);
            let _ = ctx.run(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ctx| {
                    result = cmd.show(ctx, s);
                },
            );
            result
        };
        frame(&mut cmd, &mut s, vec![]);
        frame(&mut cmd, &mut s, vec![Event::Text("settings".into())]);
        assert_eq!(cmd.query, "settings");
        let saved = || egui::text_edit::TextEditState::load(&ctx, Commands::query_id()).is_some();
        assert!(saved());
        let cancel = [Key::Escape, Key::Enter].map(|key| Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        });
        assert_eq!(frame(&mut cmd, &mut s, cancel.into()), (true, None));
        assert!(!saved());
    }

    #[test]
    fn keyboard_navigation_pin_and_launch() {
        let s = Settings::default();
        let ctx = egui::Context::default();
        let mut cmd = Commands::new(None);
        let mut frame = |events| {
            let mut result = (None, None);
            let _ = ctx.run(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        result = cmd.body(ui, &s);
                    });
                },
            );
            result
        };
        let key = |key| Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: if key == Key::P {
                Modifiers::CTRL
            } else {
                Modifiers::NONE
            },
        };
        frame(vec![]);
        frame(vec![key(Key::ArrowUp)]);
        assert_eq!(frame(vec![key(Key::P)]).1.as_deref(), Some("qr-image"));
        frame(vec![key(Key::ArrowDown)]);
        frame(vec![Event::Text("qr".into())]);
        frame(vec![key(Key::ArrowDown)]);
        assert_eq!(frame(vec![key(Key::Enter)]).0.as_deref(), Some("qr-scan"));
        frame(vec![Event::Text("xyz".into())]);
        assert_eq!(frame(vec![key(Key::Enter)]), (None, None));
    }
}
