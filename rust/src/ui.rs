use crate::{icon, model::*, os, t, wheel, Event, Flick, Settings};
use egui::*;
use std::time::Instant;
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
    v.window_stroke = Stroke::new(1_f32, c(0x2a2a2e, 0xdedfe6));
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
        w.corner_radius = CornerRadius::same(8);
        w.bg_stroke = v.window_stroke;
        w.fg_stroke = Stroke::new(1.3_f32, c(0xf5f5f7, 0x242427));
        w.expansion = 0.;
    }
    v.widgets.noninteractive.bg_stroke = v.window_stroke;
    v.widgets.inactive.weak_bg_fill = c(0x242427, 0xe8e9ef);
    v.widgets.inactive.bg_fill = c(0x353539, 0xd4d5dc);
    v.widgets.hovered.weak_bg_fill = c(0x303035, 0xdcdee6);
    v.widgets.hovered.bg_fill = v.widgets.hovered.weak_bg_fill;
    v.widgets.hovered.bg_stroke = Stroke::new(1_f32, accent.gamma_multiply(0.6));
    v.widgets.active.bg_fill = accent;
    v.widgets.active.weak_bg_fill = v.selection.bg_fill;
    ctx.set_visuals(v);
    ctx.style_mut(|style| {
        style.spacing.item_spacing = vec2(9., 9.);
        style.spacing.button_padding = vec2(13., 7.);
        style.spacing.interact_size.y = 30.;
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
fn muted(ui: &Ui) -> Color32 {
    rgb(if ui.visuals().dark_mode {
        0x9b9ba3
    } else {
        0x60616d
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
    resp.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, text));
    let v = ui.visuals();
    let active = selected || resp.hovered() || resp.has_focus();
    if active {
        ui.painter().rect_filled(
            r,
            9.,
            if selected {
                v.widgets.inactive.weak_bg_fill
            } else {
                v.widgets.hovered.weak_bg_fill
            },
        );
    }
    let fg = if active { v.text_color() } else { muted(ui) };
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
        Frame::new()
            .fill(ui.visuals().widgets.inactive.weak_bg_fill)
            .corner_radius(6.)
            .inner_margin(Margin::symmetric(9, 3))
            .show(ui, |ui| {
                ui.spacing_mut().interact_size.y = 20.;
                ui.label(RichText::new(k).font(font(13.)));
            });
    }
}
impl Flick {
    fn run_tool(&self, id: &str) {
        let _ = self.tx.send(Event::Run(id.into(), 0));
    }
    pub fn draw(&mut self, ctx: &Context) {
        let en = self.s.en;
        let side = 215.;
        let head = 57.;
        CentralPanel::default().frame(Frame::new()).show(ctx, |ui| {
            let bounds = ui.max_rect();
            let w = bounds.width();
            let h = bounds.height();
            let surface = ui.visuals().window_fill;
            let line = ui.visuals().window_stroke;
            let fg = ui.visuals().text_color();
            let accent = tone(&self.s, self.s.accent);
            ui.painter()
                .rect_filled(rect(side, 0., w - side, h), 0., ui.visuals().panel_fill);
            let alpha = if self.acrylic {
                1. - self.s.blur as f32 * 0.0035
            } else {
                1.
            };
            ui.painter()
                .rect_filled(rect(0., 0., side, h), 0., surface.gamma_multiply(alpha));
            ui.painter().vline(side, 0.0..=h, line);
            wheel::ui_icon(ui, "F", rect(23., 21., 34., 34.), accent);
            ui.painter()
                .text(pos2(59., 37.), Align2::LEFT_CENTER, "Flick", font(24.), fg);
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
                    rect(w - 132. + i as f32 * 42., 10., 38., 36.),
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
            let search = rect(14., 78., side - 28., 36.);
            ui.painter()
                .rect_filled(search, 9., ui.visuals().extreme_bg_color);
            let clicked = action(
                ui,
                search,
                "find-command",
                "command",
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
            ui.painter().text(
                pos2(search.right() - 11., search.center().y),
                Align2::RIGHT_CENTER,
                "Ctrl+K",
                FontId::proportional(12.),
                muted(ui),
            );
            for (i, (g, ru, eng)) in NAV.iter().copied().enumerate() {
                let y = 128. + i as f32 * 42. + if i >= 6 { 35. } else { 0. };
                if action(
                    ui,
                    rect(14., y, side - 28., 37.),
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
            ui.painter().hline(26.0..=side - 26., 395., line);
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
                    rect(19., h - 54., side - 38., 41.),
                    ui.id().with("pause"),
                    Sense::click(),
                )
                .on_hover_cursor(CursorIcon::PointingHand);
            toggle.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, status));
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
                pos2(46., h - 34.),
                4.,
                if paused || self.bound.is_none() {
                    rgb(0xffb980)
                } else {
                    rgb(0x66cf9f)
                },
            );
            ui.painter().text(
                pos2(60., h - 35.),
                Align2::LEFT_CENTER,
                status,
                FontId::proportional(13.),
                fg,
            );
            wheel::ui_icon(
                ui,
                if paused { "play" } else { "pause" },
                rect(157., h - 41., 14., 14.),
                muted(ui),
            );
            let (_, ru, eng) = NAV[self.ui.page];
            ui.painter().text(
                pos2(side + 29., 27.),
                Align2::LEFT_CENTER,
                t(en, ru, eng),
                font(17.),
                fg,
            );
            if self.save_error {
                ui.painter().text(
                    pos2(w - 150., 28.),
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
                    let r = rect(w - 332., 10., 190., 36.);
                    let label = format!("{} {version}", t(en, "Обновить до", "Update to"));
                    if action(ui, r, "update-available", "refresh-cw", &label, true).clicked() {
                        self.ui.page = 7
                    }
                }
            }
            ui.painter().hline(side..=w, head, line);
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
            let body = rect(side + 1., head + 1. + dy, w - side - 1., h - head - 1. - dy);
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
        let foot = r.bottom() - 74.;
        let dots = if self.s.light {
            rgb(0xdedfe5)
        } else {
            rgb(0x202024)
        };
        for y in (r.top() as i32 + 11..foot as i32).step_by(22) {
            for x in (r.left() as i32 + 11..r.right() as i32).step_by(22) {
                ui.painter().circle_filled(pos2(x as _, y as _), 0.85, dots);
            }
        }
        child(ui, rect(r.left() + 27., r.top() + 12., 270., 38.), |ui| {
            ui.horizontal(|ui| self.profile_picker(ui));
        });
        let side = (foot - r.top() - 88.).min(500.).min(r.width() - 24.);
        let wheel =
            Rect::from_center_size(pos2(r.center().x, (r.top() + foot) / 2.), Vec2::splat(side));
        self.preview(ui, wheel, false);
        ui.painter().text(
            pos2(r.center().x, foot - 34.),
            Align2::CENTER_CENTER,
            t(
                en,
                "Нажмите на сектор для запуска или перетащите его",
                "Click a sector to run or drag it to swap",
            ),
            FontId::proportional(13.),
            muted(ui),
        );
        let bar = rect(r.left(), foot, r.width(), 74.);
        ui.painter().rect_filled(bar, 0., ui.visuals().window_fill);
        child(ui, bar.shrink2(vec2(28., 15.)), |ui| {
            ui.horizontal_centered(|ui| {
                if let Some(key) = &self.bound {
                    keycaps(ui, key);
                    ui.add_space(5.);
                    ui.label(
                        RichText::new(t(en, "Удерживайте для вызова", "Hold to open"))
                            .color(muted(ui))
                            .size(13.),
                    );
                } else if self.s.paused {
                    ui.label(t(en, "Вызов меню приостановлен", "Menu paused"));
                } else if ui
                    .button(t(en, "Назначить сочетание", "Set shortcut"))
                    .clicked()
                {
                    self.ui.page = 7;
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button(t(en, "Настроить меню", "Edit menu")).clicked() {
                        self.ui.page = 1;
                    }
                });
            });
        });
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
