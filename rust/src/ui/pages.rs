use super::*;
fn section(ui: &mut Ui, label: &str) {
    ui.add_space(4.);
    ui.label(RichText::new(label).font(font(16.)));
    ui.add_space(2.);
}
fn note(ui: &mut Ui, label: &str) {
    ui.label(RichText::new(label).color(muted(ui)).size(13.));
}
fn toggle(ui: &mut Ui, value: &mut bool, label: &str) {
    ui.horizontal(|ui| {
        let (r, a) = ui.allocate_exact_size(vec2(38., 22.), Sense::click());
        let b = ui.add(Label::new(label).sense(Sense::click()));
        if a.clicked() || b.clicked() {
            *value = !*value;
        }
        a.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, true, *value, label));
        let p = ui.ctx().animate_bool(a.id, *value);
        let color = ui
            .visuals()
            .widgets
            .inactive
            .bg_fill
            .lerp_to_gamma(ui.visuals().selection.stroke.color, p);
        ui.painter().rect_filled(r, 11., color);
        ui.painter().circle_filled(
            pos2(r.left() + 11. + 16. * p, r.center().y),
            8.,
            if p > 0.5 && ui.visuals().dark_mode {
                rgb(0x241e31)
            } else {
                Color32::WHITE
            },
        );
        if a.has_focus() {
            ui.painter().rect_stroke(
                r.expand(2.),
                12.,
                ui.visuals().selection.stroke,
                StrokeKind::Outside,
            );
        }
    });
}
fn tones(ui: &mut Ui, s: &Settings, current: Option<usize>) -> Option<usize> {
    let mut next = current;
    ui.horizontal(|ui| {
        for i in 0..5 {
            let (r, res) = ui.allocate_exact_size(Vec2::splat(28.), Sense::click());
            let c = tone(s, i);
            ui.painter().circle_filled(r.center(), 10., c);
            if current == Some(i) || res.has_focus() || res.hovered() {
                ui.painter()
                    .circle_stroke(r.center(), 13., Stroke::new(1.5_f32, c));
            }
            if res.clicked() {
                next = Some(i)
            }
            res.widget_info(|| {
                WidgetInfo::labeled(
                    WidgetType::Button,
                    true,
                    format!("#{:02X}{:02X}{:02X}", c.r(), c.g(), c.b()),
                )
            });
        }
    });
    next
}
fn tool_picker(ui: &mut Ui, key: &str, s: &Settings, id: &str, optional: bool) -> Option<String> {
    let mut choice = None;
    let empty = t(s.en, "Не назначено", "Unassigned");
    ComboBox::from_id_salt(key)
        .width(198.)
        .selected_text(if id.is_empty() { empty } else { s.tool(id).0 })
        .show_ui(ui, |ui| {
            if optional && ui.selectable_label(id.is_empty(), empty).clicked() {
                choice = Some(String::new())
            }
            for name in s.ids() {
                if ui.selectable_label(id == name, s.tool(&name).0).clicked() {
                    choice = Some(name)
                }
            }
        });
    choice
}
impl Flick {
    pub(super) fn menu_page(&mut self, ui: &mut Ui, appearance: bool) {
        let en = self.s.en;
        ui.horizontal(|ui| {
            self.profile_picker(ui);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .button(t(en, "Проверить у курсора", "Try at cursor"))
                    .clicked()
                {
                    self.native.preview(false)
                }
                if !appearance && ui.button(t(en, "Сбросить", "Reset")).clicked() {
                    self.s.profiles[self.s.current].items = items(&DEFAULTS);
                    self.s.tones.clear();
                    self.s.icons.clear();
                    self.s.threshold = 52;
                    self.s.size = 320;
                }
            });
        });
        ui.separator();
        let width = ui.available_width();
        let left = (width * 0.54).min(438.);
        ui.horizontal_top(|ui| {
            let preview_height = if appearance { 404. } else { 348. };
            ui.allocate_ui_with_layout(
                vec2(left, preview_height),
                Layout::top_down(Align::Center),
                |ui| {
                    let side = (self.s.size as f32 * 1.125).min(left);
                    let (r, _) = ui.allocate_exact_size(vec2(left, preview_height), Sense::hover());
                    self.preview(
                        ui,
                        Rect::from_center_size(r.center(), Vec2::splat(side.min(preview_height))),
                        !appearance,
                    );
                    note(
                        ui,
                        if appearance {
                            t(en, "Предпросмотр", "Preview")
                        } else {
                            t(
                                en,
                                "Выберите сектор или перетащите инструмент",
                                "Select a sector or drag a tool",
                            )
                        },
                    );
                },
            );
            ui.vertical(|ui| {
                ui.set_width((width - left - 12.).max(218.));
                ui.spacing_mut().slider_width = (width - left - 199.).clamp(70., 163.);
                if appearance {
                    section(ui, t(en, "Тема", "Theme"));
                    ui.horizontal_wrapped(|ui| {
                        for (value, ru, eng) in [
                            ("dark", "Тёмная", "Dark"),
                            ("light", "Светлая", "Light"),
                            ("system", "Системная", "System"),
                        ] {
                            ui.selectable_value(&mut self.s.theme, value.into(), t(en, ru, eng));
                        }
                    });
                    section(ui, t(en, "Акцент", "Accent"));
                    self.s.accent = tones(ui, &self.s, Some(self.s.accent)).unwrap();
                    section(ui, t(en, "Меню", "Menu"));
                    toggle(
                        ui,
                        &mut self.s.compact,
                        t(en, "Только значки", "Icons only"),
                    );
                    ui.add(
                        Slider::new(&mut self.s.opacity, 65..=100)
                            .suffix("%")
                            .text(t(en, "Непрозрачность", "Opacity")),
                    );
                } else {
                    let slots = &mut self.s.profiles[self.s.current].items;
                    let mut n = slots.len();
                    if ui
                        .add(Slider::new(&mut n, 3..=8).text(t(en, "Секторы", "Sectors")))
                        .changed()
                    {
                        slots.truncate(n);
                        while slots.len() < n {
                            let id = DEFAULTS
                                .into_iter()
                                .find(|&x| !slots.iter().any(|a| a == x))
                                .unwrap_or("more");
                            slots.push(id.into());
                        }
                        self.ui.selected = self.ui.selected.min(n - 1);
                    }
                    let idx = self.ui.selected;
                    section(ui, &format!("{} {}", t(en, "Сектор", "Sector"), idx + 1));
                    let id = slots[idx].clone();
                    if let Some(name) = tool_picker(ui, "sector", &self.s, &id, false) {
                        self.s.profiles[self.s.current].items[idx] = name;
                    }
                    if !id.starts_with("flow-") {
                        ui.horizontal(|ui| {
                            let ic = self.s.tool(&id).1.to_owned();
                            let color = ui.visuals().text_color();
                            icon(ui, &ic, 21., color);
                            ComboBox::from_id_salt("glyph")
                                .selected_text(t(en, "Изменить значок", "Change icon"))
                                .width(162.)
                                .show_ui(ui, |ui| {
                                    for name in wheel::names() {
                                        ui.horizontal(|ui| {
                                            icon(ui, name, 17., color);
                                            if ui.selectable_label(ic == name, name).clicked() {
                                                self.s.icons.insert(id.clone(), name.into());
                                                ui.close_menu();
                                            }
                                        });
                                    }
                                });
                        });
                        if let Some(tone) = tones(ui, &self.s, self.s.tones.get(&id).copied()) {
                            self.s.tones.insert(id.clone(), tone);
                        }
                        if ui
                            .small_button(t(en, "Исходный вид", "Restore icon and color"))
                            .clicked()
                        {
                            self.s.tones.remove(&id);
                            self.s.icons.remove(&id);
                        }
                    }
                    section(ui, t(en, "Зона отмены", "Cancel radius"));
                    ui.add(Slider::new(&mut self.s.threshold, 20..=85).suffix(" px"));
                }
                section(ui, t(en, "Диаметр меню", "Menu diameter"));
                ui.add(Slider::new(&mut self.s.size, 270..=480).suffix(" px"));
                if appearance {
                    ui.add(
                        Slider::new(&mut self.s.blur, 0..=100)
                            .suffix("%")
                            .text("Acrylic"),
                    );
                    toggle(ui, &mut self.s.motion, t(en, "Анимации", "Animations"));
                    ui.add_enabled(
                        self.s.motion,
                        Slider::new(&mut self.s.speed, 0.6..=1.8)
                            .step_by(0.05)
                            .fixed_decimals(2)
                            .suffix("×")
                            .text(t(en, "Скорость", "Speed")),
                    );
                }
            });
        });
        if !appearance {
            ui.add_space(4.);
            ui.separator();
            let columns = (width / 141.).floor().max(1.) as usize;
            let tile = (width / columns as f32 - 7.).floor();
            Grid::new("tool-tray")
                .num_columns(columns)
                .min_col_width(tile)
                .spacing([6., 4.])
                .show(ui, |ui| {
                    for (i, id) in self.s.ids().into_iter().enumerate() {
                        if i > 0 && i % columns == 0 {
                            ui.end_row();
                        }
                        let (name, ic, _, _) = self.s.tool(&id);
                        let c = ui.visuals().text_color();
                        ui.dnd_drag_source(ui.id().with(("from", &id)), id.clone(), |ui| {
                            Frame::new()
                                .fill(ui.visuals().widgets.inactive.weak_bg_fill)
                                .inner_margin(Margin::symmetric(8, 3))
                                .corner_radius(8.)
                                .show(ui, |ui| {
                                    ui.set_width(tile - 18.);
                                    ui.spacing_mut().interact_size.y = 24.;
                                    ui.horizontal(|ui| {
                                        icon(ui, ic, 16., c);
                                        ui.add(Label::new(name).truncate()).on_hover_text(name);
                                    });
                                });
                        });
                    }
                });
        }
    }
    pub(super) fn tools(&mut self, ui: &mut Ui) {
        let en = self.s.en;
        for id in self.s.ids() {
            if matches!(id.as_str(), "settings" | "home" | "qr-scan") {
                continue;
            }
            let (title, glyph, hint, color) = self.s.tool(&id);
            let (title, hint) = if id == "qr" {
                (
                    t(en, "QR-коды", "QR codes"),
                    t(en, "Считать код или создать свой", "Scan or create a code"),
                )
            } else {
                (title, hint)
            };
            ui.horizontal(|ui| {
                let c = tone(&self.s, color.unwrap_or(self.s.accent));
                let (badge, _) = ui.allocate_exact_size(Vec2::splat(36.), Sense::hover());
                ui.painter().rect_filled(badge, 10., c.gamma_multiply(0.11));
                wheel::ui_icon(ui, glyph, badge.shrink(8.), c);
                ui.add_space(4.);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.;
                    ui.label(RichText::new(title).font(font(15.)));
                    note(ui, hint);
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if id == "qr" {
                        if ui
                            .button(t(en, "Считать с экрана", "Scan screen"))
                            .clicked()
                        {
                            self.run_tool("qr-scan");
                        }
                        if ui
                            .button(t(en, "Из буфера", "Clipboard"))
                            .on_hover_text(t(
                                en,
                                "Считать QR с картинки в буфере обмена",
                                "Scan a clipboard image",
                            ))
                            .clicked()
                        {
                            self.run_tool("qr-image");
                        }
                        if ui.button(t(en, "Создать QR", "Create QR")).clicked() {
                            self.run_tool("qr");
                        }
                    } else if ui.button(t(en, "Открыть", "Open")).clicked() {
                        self.run_tool(&id)
                    }
                    if id == "translate" && ui.button(t(en, "Ввести текст", "Type text")).clicked()
                    {
                        self.run_tool("type-translate")
                    }
                });
            });
            ui.separator();
        }
    }
    pub(super) fn gestures(&mut self, ui: &mut Ui) {
        let en = self.s.en;
        toggle(
            ui,
            &mut self.s.mouse,
            t(en, "Жесты боковой кнопкой мыши", "Mouse gestures"),
        );
        note(
            ui,
            t(
                en,
                "Удерживайте кнопку «Вперёд» (XButton2), переместите мышь и отпустите кнопку.",
                "Hold Forward (XButton2), move the pointer in a direction and release.",
            ),
        );
        ui.separator();
        for (i, dir) in DIRECTIONS.iter().enumerate() {
            let name = if en {
                [
                    "Up",
                    "Up right",
                    "Right",
                    "Down right",
                    "Down",
                    "Down left",
                    "Left",
                    "Up left",
                ]
            } else {
                [
                    "Вверх",
                    "Вверх вправо",
                    "Вправо",
                    "Вниз вправо",
                    "Вниз",
                    "Вниз влево",
                    "Влево",
                    "Вверх влево",
                ]
            };
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::splat(28.), Sense::hover());
                let a = i as f32 * std::f32::consts::FRAC_PI_4;
                let d = vec2(a.sin(), -a.cos()) * 10.;
                ui.painter().arrow(
                    r.center() - d,
                    d * 2.,
                    Stroke::new(1.5_f32, tone(&self.s, self.s.accent)),
                );
                ui.add_sized([164., 30.], Label::new(name[i]));
                let id = self.s.directions.get(*dir).map_or("", String::as_str);
                if let Some(v) = tool_picker(ui, dir, &self.s, id, true) {
                    if v.is_empty() {
                        self.s.directions.remove(*dir);
                    } else {
                        self.s.directions.insert(dir.to_string(), v);
                    }
                }
            });
        }
    }
    pub(super) fn profiles(&mut self, ui: &mut Ui) {
        let en = self.s.en;
        section(ui, t(en, "Профили приложений", "Application profiles"));
        note(ui,t(en,"Укажите имена EXE через запятую. При совпадении Flick использует первый подходящий профиль.","Separate executable names with commas. Flick uses the first matching profile."));
        let mut remove = None;
        for i in 0..self.s.profiles.len() {
            ui.push_id(i, |ui| {
                ui.separator();
                ui.horizontal(|ui| {
                    if ui
                        .selectable_label(self.s.current == i, self.s.profile(i))
                        .clicked()
                    {
                        self.s.current = i;
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if i > 0 && ui.button(t(en, "Удалить", "Delete")).clicked() {
                            remove = Some(i);
                        }
                        if ui.button(t(en, "Изменить меню", "Edit menu")).clicked() {
                            self.s.current = i;
                            self.ui.page = 1;
                        }
                    });
                });
                ui.horizontal(|ui| {
                    let apps = &mut self.s.profiles[i].apps;
                    ui.add(
                        TextEdit::singleline(apps)
                            .hint_text("Code.exe, notepad.exe")
                            .desired_width(ui.available_width() - 120.),
                    );
                    if ui.button(t(en, "Выбрать EXE", "Pick EXE")).clicked() {
                        if let Some(file) = rfd::FileDialog::new()
                            .add_filter("Windows", &["exe"])
                            .pick_file()
                        {
                            if let Some(name) = file.file_name().and_then(|v| v.to_str()) {
                                if !apps.is_empty() {
                                    apps.push_str(", ")
                                }
                                apps.push_str(name)
                            }
                        }
                    }
                });
            });
        }
        if let Some(i) = remove {
            let name = &self.s.profiles[i].name;
            if self.s.flows.iter().any(|f| {
                f.blocks
                    .iter()
                    .any(|b| b.kind == "profile" && b.arg == *name)
            }) {
                self.notify(t(
                    en,
                    "Профиль используется в автоматизации",
                    "A flow uses this profile",
                ))
            } else if os::confirm(&format!(
                "{} «{}»?",
                t(en, "Удалить профиль", "Delete profile"),
                name
            )) {
                self.s.profiles.remove(i);
                self.s.current = 0;
            }
        }
        ui.separator();
        section(ui, t(en, "Новый профиль", "New profile"));
        ui.horizontal(|ui| {
            ui.add(
                TextEdit::singleline(&mut self.ui.new_name)
                    .char_limit(38)
                    .hint_text(t(en, "Название", "Profile name")),
            );
            let name = self.ui.new_name.trim();
            let valid = !name.is_empty()
                && !["@default", "default", "основной"].contains(&name.to_lowercase().as_str())
                && !self
                    .s
                    .profiles
                    .iter()
                    .any(|p| p.name.to_lowercase() == name.to_lowercase());
            if ui
                .add_enabled(valid, Button::new(t(en, "Создать", "Create")))
                .clicked()
            {
                self.s.profiles.push(Profile {
                    name: name.into(),
                    items: self.s.slots("", false),
                    ..Default::default()
                });
                self.s.current = self.s.profiles.len() - 1;
                self.ui.new_name.clear();
            }
        });
    }
    fn shortcut(&mut self, ui: &mut Ui) {
        let en = self.s.en;
        ui.horizontal(|ui| {
            ui.add(
                TextEdit::singleline(&mut self.ui.combo)
                    .hint_text("Ctrl+Alt+Space")
                    .desired_width(185.)
                    .char_limit(45),
            );
            let valid = crate::native::valid_chord(&self.ui.combo);
            if ui
                .add_enabled(
                    valid && (!self.s.paused),
                    Button::new(t(en, "Применить", "Apply")),
                )
                .clicked()
            {
                let same = self.s.chord == self.ui.combo;
                self.s.chord = self.ui.combo.clone();
                if same {
                    self.native.sync(self.s.native())
                }
            }
            if let Some(actual) = &self.bound {
                keycaps(ui, actual);
            }
        });
        if !crate::native::valid_chord(&self.ui.combo) {
            note(
                ui,
                t(
                    en,
                    "Например, Ctrl+Alt+Space",
                    "For example, Ctrl+Alt+Space",
                ),
            )
        }
    }
    pub(super) fn settings(&mut self, ui: &mut Ui) {
        let en = self.s.en;
        section(ui, t(en, "Сочетание клавиш", "Keyboard shortcut"));
        self.shortcut(ui);
        ui.separator();
        section(
            ui,
            &format!(
                "{} · Flick {}",
                t(en, "Обновления", "Updates"),
                crate::updates::VERSION
            ),
        );
        let before_auto = self.s.auto_updates;
        toggle(
            ui,
            &mut self.s.auto_updates,
            t(
                en,
                "Проверять GitHub при запуске и каждые 6 часов",
                "Check GitHub at launch and every 6 hours",
            ),
        );
        if !before_auto && self.s.auto_updates && self.check.is_none() {
            self.updates.check(ui.ctx());
        }
        let mut install = false;
        ui.add_enabled_ui(self.check.is_none(), |ui| {
            install = self.updates.controls(ui, en);
        });
        if install {
            self.persist();
            if !self.save_error && self.updates.install() {
                let _ = self.tx.send(Event::Quit);
            }
        }
        ui.separator();
        section(ui, t(en, "Офлайн-перевод", "Offline translation"));
        let pack = crate::translate::pack();
        let status = match (
            crate::translate::installed(&pack, true),
            crate::translate::installed(&pack, false),
        ) {
            (true, true) => t(en, "EN ↔ RU · Установлен", "EN ↔ RU · Installed"),
            (true, false) => t(en, "Только EN → RU", "EN → RU only"),
            (false, true) => t(en, "Только RU → EN", "RU → EN only"),
            _ => t(
                en,
                "Пакет не найден или неполный",
                "Pack missing or incomplete",
            ),
        };
        ui.weak(status);
        let path = pack.display().to_string();
        ui.add(egui::Label::new(&path).wrap().selectable(true));
        ui.horizontal_wrapped(|ui| {
            let exists = pack.is_dir();
            let folder = if exists {
                pack.as_path()
            } else {
                pack.parent().unwrap_or(&pack)
            };
            if ui
                .button(if exists {
                    t(en, "Открыть папку", "Open folder")
                } else {
                    t(en, "Открыть папку Flick", "Open Flick folder")
                })
                .on_hover_text(folder.display().to_string())
                .clicked()
                && !crate::actions::open_folder(folder)
            {
                self.notify(t(en, "Не удалось открыть папку", "Could not open folder"));
            }
            if ui.button(t(en, "Копировать путь", "Copy path")).clicked() {
                self.notify(if crate::capture::copy_text(&path).is_ok() {
                    t(en, "Путь скопирован", "Path copied")
                } else {
                    t(en, "Буфер обмена занят", "Clipboard busy")
                });
            }
        });
        self.language_pack.controls(ui, en, false);
        ui.separator();
        section(ui, t(en, "Система", "System"));
        let before = self.ui.auto;
        toggle(
            ui,
            &mut self.ui.auto,
            t(en, "Запускать вместе с Windows", "Start with Windows"),
        );
        if before != self.ui.auto && (self.check.is_some() || !os::set_autostart(self.ui.auto)) {
            self.ui.auto = before;
            self.notify(t(
                en,
                "Не удалось изменить автозапуск",
                "Could not update startup",
            ))
        }
        toggle(
            ui,
            &mut self.s.fullscreen,
            t(
                en,
                "Отключать в полноэкранных приложениях",
                "Disable in fullscreen apps",
            ),
        );
        toggle(
            ui,
            &mut self.s.sound,
            t(
                en,
                "Звук при выборе действия",
                "Play a sound when selecting an action",
            ),
        );
        ui.separator();
        section(ui, t(en, "Язык интерфейса", "Interface language"));
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.s.en, false, "Русский");
            ui.selectable_value(&mut self.s.en, true, "English");
        });
        section(ui, t(en, "Распознавание текста", "Text recognition"));
        ui.horizontal(|ui| {
            for (key, title) in [
                ("auto", t(en, "Авто", "Auto")),
                ("ru", "Русский"),
                ("en", "English"),
            ] {
                ui.selectable_value(&mut self.s.ocr, key.into(), title);
            }
        });
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            ui.label(t(
                en,
                "Нашли ошибку? Напишите автору в Telegram",
                "Found a bug? Message the developer on Telegram",
            ));
            if ui
                .link("@sheradxd")
                .on_hover_text("https://t.me/sheradxd")
                .clicked()
                && !crate::actions::web_link("https://t.me/sheradxd")
                    .as_ref()
                    .is_some_and(crate::actions::open_link)
            {
                self.notify(t(
                    en,
                    "Не удалось открыть Telegram",
                    "Could not open Telegram",
                ));
            }
        });
        ui.separator();
        ui.horizontal(|ui| {
            if ui.button(t(en, "Обучение", "Tutorial")).clicked() {
                self.ui.welcome = 1;
                self.ui.trial = self.s.slots("", false);
            }
            if ui.button(t(en, "Выйти из Flick", "Quit Flick")).clicked() {
                let _ = self.tx.send(Event::Quit);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                note(
                    ui,
                    concat!("Flick ", env!("CARGO_PKG_VERSION"), " · Rust · x64"),
                )
            });
        });
    }
    pub(super) fn welcome(&mut self, ctx: &Context) {
        let en = self.s.en;
        Modal::new(Id::new("welcome")).frame(egui::Frame::popup(&ctx.style()).inner_margin(20).corner_radius(16)).show(ctx,|ui|{
 ui.set_width(480.);ui.add_space(10.);
 ui.horizontal(|ui|{
 let size=if self.s.motion&&self.ui.welcome==1{let p=self.ui.transition.elapsed().as_secs_f32()*3.;if p<1.{ctx.request_repaint()}44.-10.*(1.-p.min(1.)).powi(3)}else{44.};
 icon(ui,"F",size,tone(&self.s,self.s.accent));ui.label(RichText::new("Flick").font(font(24.)));
 ui.with_layout(Layout::right_to_left(Align::Center),|ui|note(ui,&format!("{} / 4",self.ui.welcome)));
 });ui.add_space(16.);
 match self.ui.welcome{
 1=>{section(ui,"One gesture. Infinite possibilities.");note(ui,t(en,"Удерживайте сочетание клавиш, ведите мышь к инструменту и отпустите клавиши.","Hold the shortcut, move toward a tool and release."));
 ui.add_space(12.);self.language_pack.controls(ui,en,true);},
 2=>{section(ui,t(en,"Выберите сочетание клавиш","Choose a shortcut"));self.shortcut(ui);},
 3=>{section(ui,t(en,"Попробуйте выбрать сектор","Try selecting a sector"));if let Some(key)=&self.bound{ui.horizontal(|ui|keycaps(ui,key));}
 note(ui,t(en,"Учебный выбор не запускает инструмент. Для отмены оставьте курсор в центре.","This practice selection does not run a tool. Keep the pointer centered to cancel."));
 if ui.button(t(en,"Открыть меню","Open menu")).clicked(){self.native.preview(false)}},
 _=>{section(ui,t(en,"Выберите от 3 до 8 инструментов","Pick 3 to 8 tools"));
 ui.horizontal_wrapped(|ui|{for id in self.s.ids(){let active=self.ui.trial.contains(&id);if ui.selectable_label(active,self.s.tool(&id).0).clicked(){if active{self.ui.trial.retain(|v|v!=&id)}else if self.ui.trial.len()<8{self.ui.trial.push(id)}}}});}
 }
 ui.add_space(16.);
 ui.horizontal(|ui|{
 if ui.button(t(en,"Пропустить","Skip")).clicked(){self.s.onboarded=true;self.ui.welcome=0;return}
 if self.ui.welcome>1&&ui.button(t(en,"Назад","Back")).clicked(){self.ui.welcome-=1;}
 ui.with_layout(Layout::right_to_left(Align::Center),|ui|{
 if self.ui.welcome==4{
 if ui.add_enabled((3..=8).contains(&self.ui.trial.len()),Button::new(t(en,"Готово","Finish"))).clicked(){self.s.profiles[self.s.current].items=self.ui.trial.clone();self.s.onboarded=true;self.ui.welcome=0;}
 }else if self.ui.welcome!=3&&ui.button(t(en,"Далее","Continue")).clicked(){self.ui.welcome+=1;}
 });});
 });
    }
}
