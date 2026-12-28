use crate::{icon, model::*, os, t, wheel, Event, Flick, Settings};
use egui::*;
use std::time::Instant;
mod glass;
pub(crate) use glass::{panel_frame, set_glass};
mod pages;
use egui::emath::GuiRounding;
pub struct Shell {
    pub page: usize,
    pub combo: String,
    pub welcome: usize,
    pub theme_check: Instant,
    texture: Option<TextureHandle>,
    last: Option<(u32, Option<usize>)>,
    hover: Option<usize>,
    since: Instant,
    selected: usize,
    drag: Option<usize>,
    new_name: String,
    auto: bool,
    trial: Vec<String>,
    transition: Instant,
    previous: usize,
}
impl Shell {
    pub fn new(s: &Settings) -> Self {
        Self {
            page: 0,
            combo: s.chord.clone(),
            welcome: if s.onboarded { 0 } else { 1 },
            theme_check: Instant::now(),
            texture: None,
            last: None,
            hover: None,
            since: Instant::now(),
            selected: 0,
            drag: None,
            new_name: String::new(),
            auto: os::autostart(),
            trial: s.slots("", false),
            transition: Instant::now(),
            previous: 0,
        }
    }
    pub fn invalidate(&mut self) {
        self.last = None
    }
}
const NAV: [(&str, &str, &str); 8] = [
    ("house", "Главная", "Home"),
    ("circle-dot", "Радиальное меню", "Radial menu"),
    ("layout-grid", "Инструменты", "Tools"),
    ("workflow", "Автоматизации", "Flows"),
    ("mouse-pointer-click", "Жесты", "Gestures"),
    ("layers", "Профили", "Profiles"),
    ("palette", "Внешний вид", "Appearance"),
    ("settings", "Настройки", "Settings"),
];
pub fn fonts(ctx: &Context) {
    let mut defs = FontDefinitions::default();
    for (name, bold) in [("Segoe", false), ("Semibold", true)] {
        let bytes = wheel::font_file(bold);
        if bytes.is_empty() {
            if bold {
                defs.families.insert(
                    FontFamily::Name(name.into()),
                    defs.families[&FontFamily::Proportional].clone(),
                );
            }
            continue;
        }
        defs.font_data
            .insert(name.into(), FontData::from_owned(bytes).into());
        if bold {
            let mut list = defs.families[&FontFamily::Proportional].clone();
            list.insert(0, name.into());
            defs.families.insert(FontFamily::Name(name.into()), list);
        } else {
            defs.families
                .get_mut(&FontFamily::Proportional)
                .unwrap()
                .insert(0, name.into());
        }
    }
    ctx.set_fonts(defs);
}
fn font(px: f32) -> FontId {
    FontId::new(px, FontFamily::Name("Semibold".into()))
}
fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as _, (hex >> 8) as _, hex as _)
}
fn tone(s: &Settings, i: usize) -> Color32 {
    Color32::from_rgba_unmultiplied(s.tone(i)[0], s.tone(i)[1], s.tone(i)[2], 255)
}
pub fn theme(ctx: &Context, s: &mut Settings) {
    s.light = s.theme == "light" || s.theme == "system" && os::system_light();
    let light = s.light;
    let c = |d, l| rgb(if light { l } else { d });
    let accent = tone(s, s.accent);
    ctx.set_theme(if light { Theme::Light } else { Theme::Dark });
    let mut v = if light {
        Visuals::light()
    } else {
        Visuals::dark()
    };
    v.panel_fill = c(0x0d0d0f, 0xf2f3f6);
    v.window_fill = c(0x171719, 0xffffff);
    v.extreme_bg_color = c(0x212124, 0xe9e9ef);
    v.faint_bg_color = c(0x18181b, 0xe4e5eb);
    v.window_stroke = Stroke::new(
        1_f32,
        if light {
            Color32::from_black_alpha(32)
        } else {
            Color32::WHITE.gamma_multiply(0.105)
        },
    );
    v.window_corner_radius = CornerRadius::same(14);
    v.menu_corner_radius = CornerRadius::same(12);
    v.selection.bg_fill = accent.gamma_multiply(0.32);
    v.selection.stroke = Stroke::new(1_f32, accent);
    v.hyperlink_color = accent;
    for w in [
        &mut v.widgets.noninteractive,
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        w.corner_radius = CornerRadius::same(10);
        w.bg_stroke = v.window_stroke;
        w.fg_stroke = Stroke::new(1.3_f32, c(0xf5f5f7, 0x242427));
        w.expansion = 0.;
    }
    v.widgets.noninteractive.bg_stroke = v.window_stroke;
    v.widgets.inactive.weak_bg_fill = if light {
        Color32::from_black_alpha(13)
    } else {
        Color32::WHITE.gamma_multiply(0.065)
    };
    v.widgets.inactive.bg_fill = c(0x353539, 0xd4d5dc);
    v.widgets.hovered.weak_bg_fill = c(0x303035, 0xdcdee6);
    v.widgets.hovered.bg_fill = v.widgets.hovered.weak_bg_fill;
    v.widgets.hovered.bg_stroke = Stroke::new(1_f32, accent.gamma_multiply(0.6));
    v.widgets.active.bg_fill = accent;
    v.widgets.active.weak_bg_fill = v.selection.bg_fill;
    ctx.set_visuals(v);
    ctx.style_mut(|style| {
        style.spacing.item_spacing = vec2(8., 8.);
        style.spacing.button_padding = vec2(12., 8.);
        style.spacing.interact_size.y = 32.;
        style.spacing.combo_height = 330.;
        style.animation_time = if s.motion { 0.13 / s.speed } else { 0. };
        style
            .text_styles
            .insert(TextStyle::Body, FontId::proportional(14.));
        style
            .text_styles
            .insert(TextStyle::Button, FontId::proportional(14.));
        style.text_styles.insert(TextStyle::Heading, font(19.));
        style
            .text_styles
            .insert(TextStyle::Small, FontId::proportional(12.5));
    });
}
pub(crate) fn muted(ui: &Ui) -> Color32 {
    rgb(if ui.visuals().dark_mode {
        0xb6b5c0
    } else {
        0x515161
    })
}
fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(pos2(x, y), vec2(w, h))
}
fn child(ui: &mut Ui, r: Rect, body: impl FnOnce(&mut Ui)) {
    let mut sub = ui.new_child(UiBuilder::new().max_rect(r));
    body(&mut sub)
}
fn action(ui: &mut Ui, r: Rect, id: &str, glyph: &str, text: &str, selected: bool) -> Response {
    let resp = ui
        .interact(r, ui.id().with(id), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    resp.widget_info(|| {
        WidgetInfo::labeled(
            WidgetType::Button,
            true,
            if text.is_empty() { id } else { text },
        )
    });
    let v = ui.visuals();
    let active = selected || resp.hovered() || resp.has_focus();
    if active {
        ui.painter().rect_filled(
            r,
            9.,
            if selected {
                v.selection.stroke.color.gamma_multiply(0.16)
            } else {
                v.widgets.inactive.weak_bg_fill
            },
        );
    }
    if resp.has_focus() {
        ui.painter()
            .rect_stroke(r, 10., v.selection.stroke, StrokeKind::Inside);
    }
    let fg = if selected {
        v.selection.stroke.color
    } else if active {
        v.text_color()
    } else {
        muted(ui)
    };
    let cx = if text.is_empty() {
        r.center().x
    } else {
        r.left() + 22.
    };
    wheel::ui_icon(
        ui,
        glyph,
        Rect::from_center_size(pos2(cx, r.center().y), Vec2::splat(18.)),
        if selected {
            v.selection.stroke.color
        } else {
            fg
        },
    );
    if !text.is_empty() {
        ui.painter().text(
            pos2(r.left() + 43., r.center().y - 1.),
            Align2::LEFT_CENTER,
            text,
            if selected {
                font(14.)
            } else {
                FontId::proportional(14.)
            },
            fg,
        );
    }
    resp
}
fn keycaps(ui: &mut Ui, key: &str) {
    for (i, k) in key.split('+').enumerate() {
        if i != 0 {
            ui.colored_label(muted(ui), "+");
        }
        keycap(ui, k);
    }
}
pub(crate) fn keycap(ui: &mut Ui, k: &str) {
    let text = ui.painter().layout_no_wrap(
        k.into(),
        FontId::proportional(13.),
        ui.visuals().text_color(),
    );
    let (rect, response) =
        ui.allocate_exact_size(vec2((text.size().x + 16.).max(28.), 28.), Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, k));
    ui.painter().rect(
        rect,
        7.,
        ui.visuals().widgets.inactive.weak_bg_fill,
        ui.visuals().window_stroke,
        StrokeKind::Inside,
    );
    ui.painter().galley(
        rect.center() - text.size() / 2.,
        text,
        ui.visuals().text_color(),
    );
}
impl Flick {
    fn run_tool(&self, id: &str) {
        let _ = self.tx.send(Event::Run(id.into(), 0));
    }
    pub fn draw(&mut self, ctx: &Context) {
        let en = self.s.en;
        let side = 216.;
        let head = 64.;
        CentralPanel::default().frame(Frame::new()).show(ctx, |ui| {
            let bounds = ui.max_rect();
            let w = bounds.width();
            let h = bounds.height();
            let line = ui.visuals().window_stroke;
            let fg = ui.visuals().text_color();
            let accent = tone(&self.s, self.s.accent);
            glass::shell(ui, side, head, self.acrylic, self.s.blur, self.ui.page == 0);
            wheel::ui_icon(ui, "F", rect(20., 20., 36., 36.), accent);
            ui.painter()
                .text(pos2(60., 36.), Align2::LEFT_CENTER, "Flick", font(24.), fg);
            let title = rect(0., 0., w - 135., head);
            let drag = ui.interact(title, ui.id().with("move"), Sense::click_and_drag());
            let max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
            if drag.drag_started() {
                ctx.send_viewport_cmd(ViewportCommand::StartDrag)
            }
            if drag.double_clicked() {
                ctx.send_viewport_cmd(ViewportCommand::Maximized(!max))
            }
            for (i, (glyph, cmd, tip)) in [
                (
                    "minus",
                    ViewportCommand::Minimized(true),
                    t(en, "Свернуть", "Minimize"),
                ),
                (
                    if max { "shrink" } else { "square" },
                    ViewportCommand::Maximized(!max),
                    t(en, "Размер окна", "Resize window"),
                ),
                (
                    "x",
                    ViewportCommand::Close,
                    t(en, "Скрыть в трей", "Hide in tray"),
                ),
            ]
            .into_iter()
            .enumerate()
            {
                if action(
                    ui,
                    rect(w - 144. + i as f32 * 44., 18., 40., 36.),
                    tip,
                    glyph,
                    "",
                    false,
                )
                .on_hover_text(tip)
                .clicked()
                {
                    ctx.send_viewport_cmd(cmd)
                }
            }
            let search = rect(12., 76., side - 24., 40.);
            ui.painter().rect(
                search,
                12.,
                ui.visuals().widgets.inactive.weak_bg_fill,
                line,
                StrokeKind::Inside,
            );
            let clicked = action(
                ui,
                search,
                "find-command",
                "search",
                t(en, "Поиск", "Search"),
                false,
            )
            .clicked();
            if self.ui.welcome == 0
                && (clicked || ctx.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::K)))
            {
                self.run_tool("commands");
                ctx.request_repaint();
            }
            glass::shortcut(ui, search.right() - 8., search.center().y, "Ctrl+K");
            for (i, (g, ru, eng)) in NAV.iter().copied().enumerate() {
                let y = 136. + i as f32 * 40. + if i >= 6 { 28. } else { 0. };
                if action(
                    ui,
                    rect(12., y, side - 24., 36.),
                    g,
                    g,
                    t(en, ru, eng),
                    self.ui.page == i,
                )
                .clicked()
                {
                    self.ui.page = i;
                }
            }
            ui.painter().hline(24.0..=side - 24., 388., line);
            let paused = self.s.paused;
            let status = if paused {
                t(en, "На паузе", "Paused")
            } else if self.bound.is_none() {
                t(en, "Нет клавиши", "Unbound")
            } else {
                t(en, "Активен", "Active")
            };
            let toggle = ui
                .interact(
                    rect(12., h - 64., side - 24., 48.),
                    ui.id().with("pause"),
                    Sense::click(),
                )
                .on_hover_cursor(CursorIcon::PointingHand);
            toggle.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, status));
            ui.painter().rect(
                toggle.rect,
                12.,
                ui.visuals().widgets.inactive.weak_bg_fill,
                line,
                StrokeKind::Inside,
            );
            if toggle.hovered() || toggle.has_focus() {
                ui.painter().rect_filled(
                    toggle.rect,
                    8.,
                    ui.visuals().widgets.inactive.weak_bg_fill,
                );
            }
            if toggle.clicked() {
                self.s.paused = !paused
            }
            ui.painter().circle_filled(
                pos2(34., h - 40.),
                4.,
                if paused || self.bound.is_none() {
                    rgb(0xffb980)
                } else {
                    rgb(0x66cf9f)
                },
            );
            ui.painter().text(
                pos2(52., h - 41.),
                Align2::LEFT_CENTER,
                status,
                font(14.),
                fg,
            );
            wheel::ui_icon(
                ui,
                if paused {
                    "circle-play"
                } else {
                    "circle-pause"
                },
                rect(side - 48., h - 50., 20., 20.),
                muted(ui),
            );
            let (_, ru, eng) = NAV[self.ui.page];
            ui.painter().text(
                pos2(side + 28., 35.),
                Align2::LEFT_CENTER,
                t(en, ru, eng),
                font(18.),
                fg,
            );
            if self.save_error {
                ui.painter().text(
                    pos2(w - 156., 36.),
                    Align2::RIGHT_CENTER,
                    t(
                        en,
                        "Не удалось сохранить настройки",
                        "Settings could not be saved",
                    ),
                    font(13.),
                    ui.visuals().error_fg_color,
                );
            }
            if !self.save_error && self.ui.page != 7 {
                if let Some(version) = self.updates.available() {
                    let r = rect(w - 344., 18., 190., 36.);
                    let label = format!("{} {version}", t(en, "Обновить до", "Update to"));
                    if action(ui, r, "update-available", "refresh-cw", &label, true).clicked() {
                        self.ui.page = 7
                    }
                }
            }
            if self.ui.page != self.ui.previous {
                self.ui.previous = self.ui.page;
                self.ui.transition = Instant::now();
                self.ui.invalidate();
            }
            let time = self.ui.transition.elapsed().as_secs_f32() * self.s.speed;
            let dy = if self.s.motion && time < 0.14 {
                ctx.request_repaint();
                5. * (1. - time / 0.14).powi(3)
            } else {
                0.
            };
            let body = rect(
                side + 1.,
                head + 1. + dy,
                w - side - 10.,
                h - head - 10. - dy,
            );
            if self.ui.page == 0 {
                self.home(ui, body)
            } else {
                child(ui, body.shrink2(vec2(28., 20.)), |ui| {
                    ScrollArea::vertical()
                        .id_salt(("page", self.ui.page))
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width().max(540.) - 8.);
                            match self.ui.page {
                                1 => self.menu_page(ui, false),
                                2 => self.tools(ui),
                                3 => self.flows.page(ui, &mut self.s, &self.tx),
                                4 => self.gestures(ui),
                                5 => self.profiles(ui),
                                6 => self.menu_page(ui, true),
                                7 => self.settings(ui),
                                _ => (),
                            }
                        });
                });
            }
            if self.ui.welcome != 0 {
                self.welcome(ctx)
            }
        });
    }
    fn profile_picker(&mut self, ui: &mut Ui) {
        let color = ui.visuals().text_color();
        icon(ui, "circle-user-round", 18., color);
        ComboBox::from_id_salt("profile")
            .selected_text(self.s.profile(self.s.current))
            .width(146.)
            .show_ui(ui, |ui| {
                for i in 0..self.s.profiles.len() {
                    if ui
                        .selectable_label(i == self.s.current, self.s.profile(i))
                        .clicked()
                    {
                        self.s.current = i;
                        self.ui.selected = 0;
                    }
                }
            });
    }
    fn home(&mut self, ui: &mut Ui, r: Rect) {
        let en = self.s.en;
        let foot = r.bottom() - 72.;
        let stage = Rect::from_min_max(r.min, pos2(r.right(), foot));
        let size = (stage.height() - 92.).min(524.).min(stage.width() - 44.);
        let wheel = Rect::from_center_size(stage.center() + vec2(0., 4.), Vec2::splat(size));
        glass::stage(ui, stage, wheel);
        let left = r.left() + 24.;
        let right = r.right() - 24.;
        child(ui, rect(left, r.top() + 16., 236., 36.), |ui| {
            ui.horizontal_centered(|ui| self.profile_picker(ui));
        });
        let try_width = if en { 144. } else { 196. };
        let try_rect = rect(right - try_width, r.top() + 16., try_width, 36.);
        ui.painter().rect(
            try_rect,
            10.,
            ui.visuals().widgets.inactive.weak_bg_fill,
            ui.visuals().window_stroke,
            StrokeKind::Inside,
        );
        if action(
            ui,
            try_rect,
            "test-wheel",
            "mouse-pointer-click",
            t(en, "Проверить у курсора", "Try at cursor"),
            false,
        )
        .clicked()
        {
            self.native.preview(false);
        }
        self.preview(ui, wheel, false);
        let slots = self.s.slots("", false);
        let caption = if let Some(id) = self.ui.hover.and_then(|i| slots.get(i)) {
            self.s.tool(id).2
        } else {
            t(
                en,
                "Нажмите для запуска или перетащите сектор",
                "Click to launch or drag a sector to move it",
            )
        };
        ui.painter().text(
            pos2(r.center().x, foot - 28.),
            Align2::CENTER_CENTER,
            caption,
            FontId::proportional(14.),
            muted(ui),
        );
        ui.painter()
            .hline(r.left()..=r.right(), foot, ui.visuals().window_stroke);
        let edit = rect(right - 168., foot + 16., 168., 40.);
        let accent = ui.visuals().selection.stroke.color;
        let label = t(en, "Настроить меню", "Edit menu");
        let button = ui
            .interact(edit, ui.id().with("edit-menu"), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        button.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, label));
        let ink = if self.s.light {
            Color32::WHITE
        } else {
            rgb(0x191622)
        };
        let fill = if button.hovered() {
            accent.lerp_to_gamma(ink, 0.09)
        } else {
            accent
        };
        ui.painter().rect_filled(edit, 12., fill);
        if button.has_focus() {
            ui.painter().rect_stroke(
                edit.expand(3.),
                14.,
                ui.visuals().selection.stroke,
                StrokeKind::Outside,
            );
        }
        let text = ui.painter().layout_no_wrap(label.into(), font(14.), ink);
        let x = edit.center().x - (26. + text.size().x) * 0.5;
        wheel::ui_icon(
            ui,
            "sliders-horizontal",
            rect(x, edit.center().y - 9., 18., 18.),
            ink,
        );
        ui.painter().galley(
            pos2(x + 26., edit.center().y - text.size().y / 2.),
            text,
            ink,
        );
        if button.clicked() {
            self.ui.page = 1
        }
        child(
            ui,
            rect(left, foot + 16., edit.left() - left - 12., 40.),
            |ui| {
                ui.horizontal_centered(|ui| {
                    if self.s.paused {
                        ui.label(t(en, "Вызов меню приостановлен", "Menu paused"));
                    } else if let Some(key) = &self.bound {
                        ui.spacing_mut().item_spacing.x = 6.;
                        keycaps(ui, key);
                        if ui.available_width() > 148. {
                            ui.add_space(6.);
                            ui.colored_label(
                                muted(ui),
                                t(en, "Удержите для вызова", "Hold to open"),
                            );
                        }
                    } else if ui
                        .button(t(en, "Назначить сочетание", "Set shortcut"))
                        .clicked()
                    {
                        self.ui.page = 7;
                    }
                });
            },
        );
    }
    fn preview(&mut self, ui: &mut Ui, r: Rect, edit: bool) {
        let ids = self.s.slots("", false);
        self.ui.selected = self.ui.selected.min(ids.len() - 1);
        let resp = ui.interact(r, ui.id().with("wheel"), Sense::click_and_drag());
        resp.widget_info(|| {
            WidgetInfo::labeled(
                WidgetType::Button,
                true,
                t(self.s.en, "Радиальное меню", "Radial menu"),
            )
        });
        let hover = ui
            .input(|i| i.pointer.hover_pos())
            .filter(|p| r.contains(*p))
            .and_then(|p| {
                let d = (p - r.center()) * 360. / r.width();
                if d.length() > 167. {
                    None
                } else {
                    wheel::hit(d.x, d.y, ids.len(), 54.)
                }
            });
        if resp.drag_started() {
            self.ui.drag = ui.input(|i| i.pointer.press_origin()).and_then(|p| {
                let d = (p - r.center()) * 360. / r.width();
                wheel::hit(d.x, d.y, ids.len(), 54.)
            })
        }
        if resp.drag_stopped() {
            if let (Some(a), Some(b)) = (self.ui.drag.take(), hover) {
                if a < ids.len() {
                    self.s.profiles[self.s.current].items.swap(a, b);
                    self.ui.selected = b
                }
            }
        }
        if let Some(i) = hover {
            if let Some(id) = resp.dnd_release_payload::<String>() {
                self.s.profiles[self.s.current].items[i] = (*id).clone();
                self.ui.selected = i;
            }
            ui.ctx().set_cursor_icon(if resp.dragged() {
                CursorIcon::Grabbing
            } else {
                CursorIcon::PointingHand
            });
            if resp.clicked() {
                if edit {
                    self.ui.selected = i
                } else {
                    self.run_tool(&ids[i]);
                }
            }
        }
        if resp.has_focus() {
            let n = ids.len();
            if ui.input(|i| i.key_pressed(Key::ArrowRight)) {
                self.ui.selected = (self.ui.selected + 1) % n;
            }
            if ui.input(|i| i.key_pressed(Key::ArrowLeft)) {
                self.ui.selected = (self.ui.selected + n - 1) % n;
            }
            if !edit && ui.input(|i| i.key_pressed(Key::Enter)) {
                self.run_tool(&ids[self.ui.selected]);
            }
        }
        let active = hover.or_else(|| (edit || resp.has_focus()).then_some(self.ui.selected));
        if active != self.ui.hover {
            self.ui.hover = active;
            self.ui.since = Instant::now();
        }
        let h = if self.s.motion {
            (self.ui.since.elapsed().as_secs_f32() * 10. * self.s.speed).min(1.)
        } else {
            1.
        };
        let size = (r.width() * ui.ctx().pixels_per_point())
            .round()
            .clamp(128., 1400.) as u32;
        if self.ui.last != Some((size, active)) || h < 1. {
            let mut data = wheel::render(&self.s, &ids, size, active, 1., h);
            for p in data.chunks_exact_mut(4) {
                p.swap(0, 2)
            }
            let img = ColorImage::from_rgba_premultiplied([size as usize; 2], &data);
            if let Some(handle) = &mut self.ui.texture {
                handle.set(img, TextureOptions::LINEAR)
            } else {
                self.ui.texture = Some(ui.ctx().load_texture("wheel", img, TextureOptions::LINEAR))
            }
            self.ui.last = if h < 1. {
                ui.ctx().request_repaint();
                None
            } else {
                Some((size, active))
            };
        }
        ui.painter().image(
            self.ui.texture.as_ref().unwrap().id(),
            r.round_to_pixels(ui.ctx().pixels_per_point()),
            Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
            Color32::WHITE,
        );
        if let Some(i) = self.ui.drag.filter(|&i| i < ids.len() && resp.dragged()) {
            if let Some(pos) = resp.interact_pointer_pos() {
                let (_, name, _, _) = self.s.tool(&ids[i]);
                let pos = pos + vec2(9., -12.);
                ui.painter()
                    .circle_filled(pos, 18., ui.visuals().window_fill);
                wheel::ui_icon(
                    ui,
                    name,
                    Rect::from_center_size(pos, Vec2::splat(22.)),
                    tone(&self.s, self.s.accent),
                );
            }
        }
    }
}
