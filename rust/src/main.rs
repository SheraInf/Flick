#![cfg_attr(not(test), windows_subsystem = "windows")]

mod actions;
mod capture;
mod model;
mod native;
mod store;
mod wheel;
mod words;

pub use model::Settings;
pub use wheel::icon;
pub fn t(en: bool, ru: &'static str, eng: &'static str) -> &'static str {
    if en {
        eng
    } else {
        ru
    }
}
pub enum Event {
    Run(String, isize),
    Show,
    Quit,
    Pause,
    Bound(Option<String>),
    Toast(String),
    Cycle,
    Recognized(String, [i32; 4], bool),
    Selected(Option<image::RgbaImage>),
    Profile(String),
}

mod flows;
mod os;
mod translate;
mod ui;
mod updates;
use egui::{ViewportBuilder, ViewportCommand as Cmd, ViewportId};
use os::{confirm, screen_position};
use std::{
    path::PathBuf,
    sync::mpsc::{self, Receiver, Sender},
    time::{Duration, Instant},
};

struct Flick {
    s: Settings,
    saved: Settings,
    db: Option<store::Db>,
    dirty: Option<Instant>,
    save_error: bool,
    tx: Sender<Event>,
    rx: Receiver<Event>,
    native: native::Native,
    bound: Option<String>,
    ui: ui::Shell,
    updates: updates::Updates,
    language_pack: updates::LanguagePack,
    actions: actions::Actions,
    capture: capture::Capture,
    translator: translate::Translator,
    flows: flows::Flows,
    toast: Option<(String, Instant)>,
    hidden: bool,
    acrylic: bool,
    started: bool,
    quit: bool,
    check: Option<Check>,
}
struct Check {
    interactive: bool,
    dir: PathBuf,
    step: usize,
    after: Instant,
    sent: bool,
}
impl Flick {
    fn new(
        ctx: &egui::Context,
        db: Option<store::Db>,
        mut s: Settings,
        check: Option<Check>,
        tray: bool,
    ) -> Self {
        ui::fonts(ctx);
        ui::theme(ctx, &mut s);
        let (tx, rx) = mpsc::channel();
        let native = native::Native::start(tx.clone(), ctx.clone(), s.native());
        if check.is_some() && tray {
            let commands = native.check_sender();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(1200));
                commands();
                std::thread::sleep(Duration::from_secs(6));
                std::process::exit(2);
            });
        }
        let ui = ui::Shell::new(&s);
        Self {
            s: s.clone(),
            saved: s,
            db,
            dirty: None,
            save_error: false,
            tx,
            rx,
            native,
            bound: None,
            ui,
            updates: Default::default(),
            language_pack: Default::default(),
            actions: Default::default(),
            capture: Default::default(),
            translator: Default::default(),
            flows: Default::default(),
            toast: None,
            hidden: tray,
            acrylic: false,
            started: false,
            quit: false,
            check,
        }
    }
    fn show(&mut self, ctx: &egui::Context) {
        self.hidden = false;
        for command in [Cmd::Visible(true), Cmd::Minimized(false), Cmd::Focus] {
            ctx.send_viewport_cmd(command)
        }
    }
    fn notify(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), Instant::now()))
    }
    fn events(&mut self, ctx: &egui::Context) {
        while let Ok(event) = self.rx.try_recv() {
            ctx.request_repaint_of(ViewportId::ROOT);
            match event {
                Event::Show => self.show(ctx),
                Event::Quit => {
                    self.quit = true;
                    ctx.send_viewport_cmd(Cmd::Close);
                    // eframe consumes Close on the *next* frame. Windows skips
                    // normal redraws for invisible and minimized root windows.
                    os::wake_after(20);
                    return;
                }
                Event::Bound(chord) => {
                    if let Some(combo) = &chord {
                        self.s.chord.clone_from(combo);
                        self.ui.combo.clone_from(combo)
                    }
                    self.bound = chord;
                }
                Event::Pause => self.s.paused = !self.s.paused,
                Event::Toast(msg) => self.notify(msg),
                Event::Recognized(text, rect, grab) => {
                    self.translator.show(text, rect, grab, ctx, &self.s)
                }
                Event::Cycle => {
                    self.s.current = (self.s.current + 1) % self.s.profiles.len();
                    self.notify(self.s.profile(self.s.current).to_owned())
                }
                Event::Profile(name) => {
                    if let Some(i) = self.s.profiles.iter().position(|p| p.name == name) {
                        self.s.current = i
                    }
                }
                Event::Selected(image) => self.flows.selected(image),
                Event::Run(id, target) => {
                    if self.s.sound {
                        os::sound()
                    }
                    if self.ui.welcome == 3 && !matches!(id.as_str(), "home" | "settings") {
                        self.ui.welcome = 4;
                        self.notify(self.s.tool(&id).0.to_string());
                        self.show(ctx);
                        continue;
                    }
                    match id.as_str() {
                        "home" | "settings" => {
                            self.ui.page = if id == "home" { 0 } else { 7 };
                            self.show(ctx)
                        }
                        "more" => self.native.preview(true),
                        "paste" | "shelf" | "quick" | "commands" => {
                            self.actions.run(&id, target, ctx, &mut self.s, &self.tx)
                        }
                        "type-translate" => {
                            self.translator
                                .show(String::new(), [0; 4], false, ctx, &self.s)
                        }
                        "text" | "translate" | "color" | "pin" | "freeze" | "palette" | "shot"
                        | "flow" | "qr" | "qr-scan" | "qr-image" => {
                            self.capture.run(&id, ctx, &mut self.s, &self.tx)
                        }
                        _ if id.starts_with("flow-") => {
                            self.flows.run(&id, ctx, &mut self.s, &self.tx)
                        }
                        _ => {}
                    }
                }
            }
        }
    }
    fn persist(&mut self) {
        if let Some(db) = &self.db {
            self.save_error = db.save(&self.s).is_err()
        }
        self.dirty = None;
    }
    fn check_ui(&mut self, ctx: &egui::Context) {
        let Some(test) = &mut self.check else { return };
        if test.interactive {
            return;
        }
        if let Some(image) = ctx.input(|i| {
            i.events.iter().find_map(|e| {
                if let egui::Event::Screenshot { image, .. } = e {
                    Some(image.clone())
                } else {
                    None
                }
            })
        }) {
            let bytes = image
                .pixels
                .iter()
                .flat_map(|c| c.to_array())
                .collect::<Vec<_>>();
            let _ = image::save_buffer(
                test.dir.join(format!("rust-{}.png", test.step)),
                &bytes,
                image.width() as _,
                image.height() as _,
                image::ColorType::Rgba8,
            );
            test.step += 1;
            test.after = Instant::now();
            test.sent = false;
            if test.step < 8 {
                self.ui.page = test.step
            } else if test.step == 8 {
                self.s.theme = "light".into();
                self.s.en = true;
                self.ui.page = 0;
            } else if test.step == 9 {
                self.s.en = false;
                self.s.theme = "dark".into();
                self.ui.welcome = 1;
            } else {
                self.quit = true;
                ctx.send_viewport_cmd(Cmd::Close);
                return;
            }
        }
        if !test.sent && test.after.elapsed() > Duration::from_millis(330) {
            test.sent = true;
            ctx.send_viewport_cmd(Cmd::Screenshot(Default::default()))
        }
        ctx.request_repaint_after(Duration::from_millis(40));
    }
}
impl eframe::App for Flick {
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        [0.; 4]
    }
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        let first = !self.started;
        if !self.started {
            ui::set_glass(ctx, self.s.blur);
            self.acrylic = os::backdrop(frame, self.s.light, self.s.blur != 0);
        }
        if self.quit {
            return;
        }
        if ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(Cmd::CancelClose);
            self.hidden = true;
            ctx.send_viewport_cmd(Cmd::Visible(false))
        }
        if !self.started {
            self.started = true;
            if self.hidden {
                ctx.send_viewport_cmd(Cmd::Visible(false))
            }
        }
        self.events(ctx);
        if self.quit {
            return;
        }
        if let Some(message) = self.language_pack.poll(self.s.en) {
            self.notify(message);
        }
        self.updates.tick(
            ctx,
            self.s.auto_updates && self.check.is_none(),
            self.hidden,
        );
        if !self.hidden {
            self.draw(ctx);
        }
        let panel_was_open =
            self.capture.has_panel() || self.actions.has_panel() || self.translator.has_panel();
        self.capture.ui(ctx, &mut self.s, &self.tx);
        self.actions.ui(ctx, &mut self.s, &self.tx);
        self.translator.ui(ctx, &mut self.s);
        self.events(ctx);
        if self.quit {
            return;
        }
        if let Some((msg, start)) = &self.toast {
            let span = Duration::from_millis(2450);
            if start.elapsed() < span {
                let at = screen_position([i32::MAX / 4, i32::MAX / 4, 0, 0], 365., 76.);
                let vp = ViewportBuilder::default()
                    .with_inner_size([365., 76.])
                    .with_position(at)
                    .with_decorations(false)
                    .with_always_on_top()
                    .with_taskbar(false)
                    .with_active(false)
                    .with_mouse_passthrough(true);
                ctx.show_viewport_immediate(ViewportId::from_hash_of("toast"), vp, |ctx, _| {
                    egui::CentralPanel::default()
                        .frame(
                            egui::Frame::central_panel(&ctx.style())
                                .inner_margin(14)
                                .stroke(ctx.style().visuals.window_stroke),
                        )
                        .show(ctx, |ui| {
                            ui.horizontal_centered(|ui| {
                                icon(ui, "F", 25., ui.visuals().selection.stroke.color);
                                ui.label(msg);
                            });
                        });
                });
                ctx.request_repaint_after(span.saturating_sub(start.elapsed()))
            } else {
                self.toast = None
            }
        }
        if self.s.theme == "system"
            && ctx.input(|i| i.viewport().focused.unwrap_or(false))
            && self.ui.theme_check.elapsed() > Duration::from_secs(1)
        {
            self.ui.theme_check = Instant::now();
            self.s.light = os::system_light();
        }
        if self.saved != self.s {
            if self.s.theme != self.saved.theme
                || self.s.light != self.saved.light
                || self.s.accent != self.saved.accent
                || self.s.motion != self.saved.motion
                || self.s.speed != self.saved.speed
            {
                ui::theme(ctx, &mut self.s);
            }
            if self.s.blur != self.saved.blur {
                ui::set_glass(ctx, self.s.blur);
            }
            if self.s.light != self.saved.light || (self.s.blur == 0) != (self.saved.blur == 0) {
                self.acrylic = os::backdrop(frame, self.s.light, self.s.blur != 0);
            }
            self.native.sync(self.s.native());
            self.ui.invalidate();
            self.saved = self.s.clone();
            self.dirty = Some(Instant::now());
            ctx.request_repaint()
        }
        if self.hidden && self.dirty.is_some() {
            self.persist()
        }
        if let Some(start) = self.dirty {
            if start.elapsed() > Duration::from_millis(200) {
                self.persist()
            } else {
                ctx.request_repaint_after(Duration::from_millis(210))
            }
        }
        if self.hidden {
            // Immediate secondary windows depend on their parent's event loop.
            // The tray alone needs no timer.
            if panel_was_open
                || self.capture.has_panel()
                || self.actions.has_panel()
                || self.translator.has_panel()
            {
                os::wake_after(25);
            } else if let Some((_, since)) = &self.toast {
                os::wake_after(
                    Duration::from_millis(2460)
                        .saturating_sub(since.elapsed())
                        .as_millis() as u32,
                );
            }
        }
        if !self.hidden {
            self.check_ui(ctx)
        }
        if first && self.check.is_none() {
            updates::finish_update();
        }
    }
}
impl Drop for Flick {
    fn drop(&mut self) {
        os::detach();
        if self.dirty.is_some() || self.save_error {
            self.persist()
        }
    }
}

fn main() {
    let args = std::env::args().collect::<Vec<_>>();
    let check = args.iter().any(|s| s == "--check-ui");
    let interactive = check && args.iter().any(|s| s == "--interactive");
    if args.iter().any(|s| s == "--after-update") {
        os::wait_previous();
    }
    if !check && !os::single() {
        return;
    }
    let (db, s, test) = if check {
        let dir = PathBuf::from("artifacts");
        if std::fs::create_dir_all(&dir).is_err() {
            return;
        }
        let s = Settings {
            onboarded: true,
            chord: "Ctrl+Shift+F19".into(),
            ..Default::default()
        };
        (
            None,
            s,
            Some(Check {
                interactive,
                dir,
                step: 0,
                after: Instant::now(),
                sent: false,
            }),
        )
    } else {
        let Some(base) = std::env::var_os("LOCALAPPDATA") else {
            return;
        };
        match store::Db::init(&PathBuf::from(base).join("Flick")) {
            Ok((db, s)) => (Some(db), s, None),
            Err(_) => {
                os::error(
                    "Не удалось открыть настройки Flick. Проверьте доступ к локальной базе данных.",
                );
                return;
            }
        }
    };
    let tray = if check {
        args.iter().any(|s| s == "--check-tray-exit")
    } else {
        s.onboarded && args.iter().any(|s| s == "--tray")
    };
    let mut view = ViewportBuilder::default()
        .with_title(if interactive {
            "Flick · UI test"
        } else {
            "Flick"
        })
        .with_inner_size([1050., 720.])
        .with_min_inner_size([880., 615.])
        .with_decorations(false)
        .with_transparent(true)
        .with_drag_and_drop(false)
        .with_active(!tray);
    if let Ok(icon) = image::load_from_memory_with_format(
        include_bytes!("../../src/Assets/Flick.ico"),
        image::ImageFormat::Ico,
    ) {
        view = view.with_icon(egui::IconData {
            width: icon.width(),
            height: icon.height(),
            rgba: icon.into_rgba8().into_raw(),
        });
    }
    let options = eframe::NativeOptions {
        viewport: view,
        centered: true,
        ..Default::default()
    };
    std::thread::spawn(wheel::warm);
    if eframe::run_native(
        "Flick",
        options,
        Box::new(move |cc| Ok(Box::new(Flick::new(&cc.egui_ctx, db, s, test, tray)))),
    )
    .is_err()
    {
        os::error("Flick не удалось создать окно. Проверьте драйвер OpenGL.")
    }
}
