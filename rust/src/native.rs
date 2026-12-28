//! A single Win32 thread owns the tray, registrations, hooks and layered
//! window. Only commands and results cross the egui thread boundary.
mod input;
mod overlay;
#[cfg(test)]
mod smoke;

use crate::{wheel, Event, Settings};
use input::{Chord, Hooks};
use overlay::{cursor, Overlay};
use std::{
    collections::HashMap,
    mem::{size_of, zeroed},
    ptr::{null, null_mut},
    sync::mpsc::{self, Receiver, Sender},
    thread::{self, JoinHandle},
};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{LibraryLoader::GetModuleHandleW, Threading::*},
        UI::{
            HiDpi::*,
            Input::KeyboardAndMouse::*,
            Shell::{
                Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE,
                NOTIFYICONDATAW,
            },
            WindowsAndMessaging::*,
        },
    },
};

const WAKE: u32 = WM_APP + 32;
const TRAY: u32 = WM_APP + 33;
const POWER: u32 = WM_APP + 34;
const RECOVER_TRAY: u32 = WM_APP + 35;
const TRAY_ACTION: u32 = WM_APP + 36;
const HOTKEY: i32 = 0x3100;
const TIMER: usize = 1;

pub fn valid_chord(text: &str) -> bool {
    Chord::parse(text).is_some()
}

enum Command {
    Sync(Box<Settings>),
    Preview(bool),
    Exit,
    CheckTrayExit,
}

pub struct Native {
    hwnd: isize,
    commands: Sender<Command>,
    thread: Option<JoinHandle<()>>,
}

impl Native {
    pub fn start(tx: Sender<Event>, ctx: egui::Context, settings: Settings) -> Self {
        let (commands, rx) = mpsc::channel();
        let (ready, handle) = mpsc::sync_channel(1);
        let worker = thread::spawn(move || unsafe {
            SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let instance = GetModuleHandleW(null());
            let class = WNDCLASSW {
                hInstance: instance,
                lpfnWndProc: Some(window_proc),
                lpszClassName: w!("FlickRustWheel"),
                ..zeroed()
            };
            RegisterClassW(&class);
            let hwnd = CreateWindowExW(
                WS_EX_LAYERED
                    | WS_EX_TOOLWINDOW
                    | WS_EX_TOPMOST
                    | WS_EX_NOACTIVATE
                    | WS_EX_TRANSPARENT,
                class.lpszClassName,
                w!("Flick Wheel"),
                WS_POPUP,
                0,
                0,
                1,
                1,
                null_mut(),
                null_mut(),
                instance,
                null(),
            );
            let _ = ready.send(hwnd as isize);
            if hwnd.is_null() {
                let _ = tx.send(Event::Bound(None));
                let _ = tx.send(Event::Toast(
                    local(
                        settings.en,
                        "Не удалось запустить меню",
                        "Cannot initialize wheel",
                    )
                    .into(),
                ));
                ctx.request_repaint();
                return;
            }
            TASKBAR.set(RegisterWindowMessageW(w!("TaskbarCreated")));
            let mut runtime = Runtime {
                hwnd,
                tx,
                ctx,
                settings,
                hooks: Hooks::default(),
                binding: None,
                shortcuts: HashMap::new(),
                wheel: None,
            };
            runtime.run(rx);
            drop(runtime);
            DestroyWindow(hwnd);
            UnregisterClassW(class.lpszClassName, instance);
        });
        Self {
            hwnd: handle.recv().unwrap_or_default(),
            commands,
            thread: Some(worker),
        }
    }

    fn post(&self, command: Command) {
        if self.hwnd != 0 && self.commands.send(command).is_ok() {
            unsafe {
                PostMessageW(self.hwnd as HWND, WAKE, 0, 0);
            }
        }
    }

    pub fn sync(&self, settings: Settings) {
        self.post(Command::Sync(Box::new(settings)));
    }
    pub fn preview(&self, nested: bool) {
        self.post(Command::Preview(nested));
    }
    pub fn check_sender(&self) -> impl FnOnce() + Send + 'static {
        let commands = self.commands.clone();
        let hwnd = self.hwnd;
        move || {
            if hwnd != 0 && commands.send(Command::CheckTrayExit).is_ok() {
                unsafe {
                    PostMessageW(hwnd as HWND, WAKE, 0, 0);
                }
            }
        }
    }
}

impl Drop for Native {
    fn drop(&mut self) {
        if self.hwnd != 0 {
            unsafe {
                PostMessageW(self.hwnd as HWND, WM_CANCELMODE, 0, 0);
            }
        }
        self.post(Command::Exit);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

thread_local! {
    static TASKBAR: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    static TEST_MENU: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

// Sent broadcasts can also arrive during API calls and modal tray menus.
// Defer them so the runtime is only ever borrowed by the outer message loop.
unsafe extern "system" fn window_proc(hwnd: HWND, id: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match id {
        TRAY => {
            // Shell notifications may arrive as sent messages, including
            // during nested Win32 loops. Dispatch outside this callback.
            if matches!(l as u32, WM_LBUTTONUP | WM_RBUTTONUP | WM_CONTEXTMENU) {
                PostMessageW(hwnd, TRAY_ACTION, w, l);
            }
            return 0;
        }
        WM_ENTERIDLE if TEST_MENU.replace(false) => {
            // Only in --check-ui --check-tray-exit. Exercise this thread's
            // real popup without injecting keyboard input into the desktop.
            PostMessageW(hwnd, WM_KEYDOWN, VK_DOWN as usize, 1);
            PostMessageW(hwnd, WM_KEYDOWN, VK_UP as usize, 1);
            PostMessageW(hwnd, WM_KEYDOWN, VK_RETURN as usize, 1);
        }
        WM_MOUSEACTIVATE => return MA_NOACTIVATE as isize,
        WM_CLOSE => return 0,
        WM_POWERBROADCAST => {
            PostMessageW(hwnd, POWER, w, 0);
            return 1;
        }
        _ if id != 0 && id == TASKBAR.get() => {
            PostMessageW(hwnd, RECOVER_TRAY, 0, 0);
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(hwnd, id, w, l)
}

fn local(en: bool, ru: &'static str, english: &'static str) -> &'static str {
    if en {
        english
    } else {
        ru
    }
}

struct Runtime {
    hwnd: HWND,
    tx: Sender<Event>,
    ctx: egui::Context,
    settings: Settings,
    hooks: Hooks,
    binding: Option<(i32, Chord, String)>,
    shortcuts: HashMap<i32, (Chord, String)>,
    wheel: Option<Overlay>,
}

impl Runtime {
    fn emit(&self, event: Event) {
        if self.tx.send(event).is_ok() {
            self.ctx.request_repaint_of(egui::ViewportId::ROOT);
            crate::os::wake();
        }
    }

    fn warn(&self, ru: &'static str, en: &'static str) {
        self.emit(Event::Toast(local(self.settings.en, ru, en).into()));
    }

    fn run(&mut self, rx: Receiver<Command>) {
        self.tray(true);
        self.bind();
        let mut msg: MSG = unsafe { zeroed() };
        'pump: while unsafe { GetMessageW(&mut msg, null_mut(), 0, 0) } > 0 {
            let w = msg.wParam;
            let l = msg.lParam;
            match msg.message {
                WAKE => {
                    for command in rx.try_iter() {
                        match command {
                            Command::Exit => break 'pump,
                            Command::CheckTrayExit => unsafe {
                                TEST_MENU.set(true);
                                SendMessageW(self.hwnd, TRAY, 1, WM_RBUTTONUP as isize);
                            },
                            Command::Sync(next) => {
                                let rebind = self.settings.paused != next.paused
                                    || self.settings.shortcuts != next.shortcuts
                                    || self.settings.chord != next.chord;
                                let gestures = self.settings.gestures != next.gestures
                                    || self.settings.fullscreen != next.fullscreen;
                                self.hide();
                                self.settings = *next;
                                if rebind || self.binding.is_none() && !self.settings.paused {
                                    self.bind();
                                } else if gestures {
                                    self.background_hooks();
                                }
                            }
                            Command::Preview(nested) => {
                                if self.settings.paused {
                                    self.warn("Сначала возобновите Flick", "Resume Flick first");
                                } else {
                                    self.open(nested, None, unsafe { GetForegroundWindow() }
                                        as isize);
                                }
                            }
                        }
                    }
                }
                TRAY_ACTION => match l as u32 {
                    WM_LBUTTONUP => self.emit(Event::Show),
                    WM_RBUTTONUP | WM_CONTEXTMENU => self.popup(),
                    _ => {}
                },
                RECOVER_TRAY => self.tray(true),
                POWER => match w as u32 {
                    PBT_APMSUSPEND => self.hide(),
                    PBT_APMRESUMEAUTOMATIC => {
                        self.hide();
                        self.unbind();
                        self.hooks = Hooks::default();
                        self.bind();
                    }
                    _ => {}
                },
                WM_HOTKEY => self.hotkey(w as i32, l),
                WM_TIMER if w == TIMER => self.tick(),
                input::GESTURE if w == self.hooks.token && self.allowed() => {
                    if let Some(action) = input::DIRECTIONS
                        .get(l as usize)
                        .and_then(|d| self.settings.gestures.get(*d))
                    {
                        self.action(action.clone(), unsafe { GetForegroundWindow() } as isize);
                    }
                }
                input::CLICK if w == self.hooks.token => {
                    self.finish(
                        input::ENTER,
                        Some(POINT {
                            x: l as i32,
                            y: (l >> 32) as i32,
                        }),
                    );
                }
                input::NAVIGATE if w == self.hooks.token => match l as u32 {
                    input::ESCAPE | input::ENTER | input::RELEASE => self.finish(l as u32, None),
                    vk => {
                        if let Some(wheel) = &mut self.wheel {
                            wheel.navigate(vk);
                        }
                    }
                },
                _ => unsafe {
                    DispatchMessageW(&msg);
                },
            }
        }
        self.hide();
        self.unbind();
        self.tray(false);
    }

    fn background_hooks(&mut self) {
        if !self.hooks.configure(self.hwnd, &self.settings, false, None) {
            self.warn("Не удалось включить жесты", "Cannot enable gestures");
        }
    }

    fn unbind(&mut self) {
        self.release_shortcuts();
        if let Some((id, _, _)) = self.binding.take() {
            unsafe {
                UnregisterHotKey(self.hwnd, id);
            }
        }
    }

    fn release_shortcuts(&mut self) {
        for id in self.shortcuts.keys() {
            unsafe {
                UnregisterHotKey(self.hwnd, *id);
            }
        }
        self.shortcuts.clear();
    }

    fn reserve_menu(&mut self, text: &str) -> bool {
        let Some(chord) = Chord::parse(text) else {
            return false;
        };
        if let Some((_, previous, name)) = &mut self.binding {
            if chord == *previous {
                *name = text.to_owned();
                return true;
            }
        }
        // Reserve the replacement before releasing the last working key.
        let id = if self.binding.as_ref().is_some_and(|b| b.0 == HOTKEY) {
            HOTKEY + 1
        } else {
            HOTKEY
        };
        if !chord.register(self.hwnd, id) {
            return false;
        }
        if let Some((old, _, _)) = self.binding.replace((id, chord, text.into())) {
            unsafe {
                UnregisterHotKey(self.hwnd, old);
            }
        }
        true
    }

    fn bind(&mut self) {
        self.background_hooks();
        if self.settings.paused {
            self.unbind();
            self.emit(Event::Bound(None));
            return;
        }
        self.release_shortcuts();
        let mut conflicts = Vec::new();
        let wanted = self.settings.chord.clone();
        let menu = Chord::parse(&wanted);
        // On startup the main menu wins duplicate shortcuts. A later edit
        // cannot silently steal a shortcut from an existing automation.
        let reserved = self.binding.as_ref().is_some_and(|b| Some(b.1) != menu)
            && menu.is_some()
            && self
                .settings
                .shortcuts
                .keys()
                .any(|s| Chord::parse(s) == menu);
        if reserved || !self.reserve_menu(&wanted) {
            let fallback = self.binding.is_none()
                && [Chord::parse("Alt+Space"), Chord::parse("Ctrl+Alt+Space")].contains(&menu)
                && ["Ctrl+Alt+Space", "Ctrl+Alt+Shift+Space"]
                    .into_iter()
                    .any(|key| {
                        Chord::parse(key) != menu
                            && !self
                                .settings
                                .shortcuts
                                .keys()
                                .any(|x| Chord::parse(x) == Chord::parse(key))
                            && self.reserve_menu(key)
                    });
            if fallback {
                let key = &self.binding.as_ref().unwrap().2;
                self.emit(Event::Toast(format!(
                    "{wanted} {} {key}",
                    local(self.settings.en, "занято. Используйте", "is busy. Use")
                )));
            } else {
                conflicts.push(wanted);
            }
        }
        let actual = self.binding.as_ref().map(|b| b.2.clone());
        if let Some(name) = &actual {
            self.settings.chord.clone_from(name);
        }
        self.emit(Event::Bound(actual));
        let mut bindings: Vec<_> = self.settings.shortcuts.iter().collect();
        bindings.sort_by_key(|(name, _)| *name);
        for (id, (name, tool)) in (HOTKEY + 2..0xc000).zip(bindings) {
            let Some(chord) = Chord::parse(name) else {
                conflicts.push(name.clone());
                continue;
            };
            if self.binding.as_ref().is_some_and(|b| b.1 == chord)
                || self.shortcuts.values().any(|(key, _)| *key == chord)
                || !chord.register(self.hwnd, id)
            {
                conflicts.push(name.clone());
            } else {
                self.shortcuts.insert(id, (chord, tool.clone()));
            }
        }
        if !conflicts.is_empty() {
            let message = local(
                self.settings.en,
                "Сочетание недоступно",
                "Shortcut unavailable",
            );
            self.emit(Event::Toast(format!(
                "{message} · {}",
                conflicts.join(", ")
            )));
        }
    }

    fn allowed(&self) -> bool {
        !self.settings.paused
            && !self.wheel.as_ref().is_some_and(|m| !m.closing())
            && (!self.settings.fullscreen || !fullscreen())
    }

    fn hotkey(&mut self, id: i32, data: LPARAM) {
        if !self.allowed() {
            return;
        }
        let target = unsafe { GetForegroundWindow() } as isize;
        if let Some((chord, tool)) = self.shortcuts.get(&id) {
            if chord.matches(data) {
                self.action(tool.clone(), target);
            }
        } else if let Some((registered, chord, _)) = &self.binding {
            if *registered == id && chord.matches(data) {
                self.open(false, Some(*chord), target);
            }
        }
    }

    fn open(&mut self, nested: bool, hold: Option<Chord>, target: isize) {
        self.hide();
        let Some(p) = cursor() else {
            return;
        };
        let ids = self.settings.slots(&exe_name(target as HWND), nested);
        let Some(wheel) = Overlay::new(&self.settings, target, ids, hold, p) else {
            self.warn("Не удалось подготовить меню", "Cannot prepare wheel");
            return;
        };
        self.wheel = Some(wheel);
        if !self.hooks.configure(self.hwnd, &self.settings, true, hold)
            || unsafe { SetTimer(self.hwnd, TIMER, 10, None) } == 0
        {
            self.hide();
            self.warn(
                "Не удалось включить управление меню",
                "Wheel controls unavailable",
            );
            return;
        }
        self.tick();
        if self.wheel.as_ref().is_some_and(|wheel| !wheel.closing()) {
            unsafe {
                SetWindowPos(
                    self.hwnd,
                    HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            }
        }
    }

    fn tick(&mut self) {
        let Some(wheel) = &mut self.wheel else {
            return;
        };
        if !wheel.closing() {
            if wheel.expired() {
                self.hide();
                return;
            }
            let Some(p) = cursor() else {
                self.hide();
                return;
            };
            wheel.move_to(p, false);
            // A short press can end before WM_HOTKEY or the first frame.
            if wheel.hold.is_some_and(|key| !key.held()) {
                self.finish(input::RELEASE, None);
                return;
            }
        }
        if !wheel.frame(self.hwnd, &self.settings) {
            self.hide();
        }
    }

    fn finish(&mut self, vk: u32, click: Option<POINT>) {
        let Some(wheel) = &mut self.wheel else {
            return;
        };
        if wheel.closing() {
            return;
        }
        if let Some(p) = click {
            wheel.move_to(p, true);
        } else if vk == input::RELEASE {
            if wheel.hold.is_none() {
                return;
            }
            let Some(p) = cursor() else {
                self.hide();
                return;
            };
            wheel.move_to(p, false);
        }
        if let Some(tool) = wheel.action().filter(|_| vk != input::ESCAPE) {
            let target = wheel.target;
            self.action(tool, target);
        } else {
            wheel.cancel();
            self.background_hooks();
        }
    }

    fn action(&mut self, tool: String, target: isize) {
        self.hide();
        if tool == "more" {
            self.open(true, None, target);
        } else {
            self.emit(Event::Run(tool, target));
        }
    }

    fn hide(&mut self) {
        if self.wheel.take().is_some() {
            unsafe {
                KillTimer(self.hwnd, TIMER);
                ShowWindow(self.hwnd, SW_HIDE);
            }
            self.background_hooks();
        }
    }

    fn tray(&self, add: bool) {
        unsafe {
            let mut icon: NOTIFYICONDATAW = zeroed();
            icon.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
            icon.hWnd = self.hwnd;
            icon.uID = 1;
            if !add {
                Shell_NotifyIconW(NIM_DELETE, &icon);
                return;
            }
            icon.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
            icon.uCallbackMessage = TRAY;
            icon.hIcon = LoadIconW(GetModuleHandleW(null()), 1usize as *const u16);
            if icon.hIcon.is_null() {
                icon.hIcon = LoadIconW(null_mut(), IDI_APPLICATION);
            }
            for (ch, unit) in icon.szTip.iter_mut().zip("Flick".encode_utf16()) {
                *ch = unit;
            }
            if Shell_NotifyIconW(NIM_ADD, &icon) == 0 {
                self.warn("Не удалось добавить значок в трей", "Cannot add tray icon");
            }
        }
    }

    fn popup(&mut self) {
        self.hide();
        let Some(p) = cursor() else {
            return;
        };
        let en = self.settings.en;
        unsafe {
            let menu = CreatePopupMenu();
            if menu.is_null() {
                return;
            }
            let item = |id, title: &str| {
                let wide: Vec<u16> = title.encode_utf16().chain(Some(0)).collect();
                AppendMenuW(menu, MF_STRING, id, wide.as_ptr());
            };
            item(1, local(en, "Открыть Flick", "Open Flick"));
            item(3, local(en, "Поиск команд", "Find a command"));
            item(
                2,
                if self.settings.paused {
                    local(en, "Возобновить", "Resume")
                } else {
                    local(en, "Приостановить", "Pause")
                },
            );
            AppendMenuW(menu, MF_SEPARATOR, 0, null());
            item(4, local(en, "Выйти из Flick", "Quit Flick"));
            // The wheel is a hidden, non-activating click-through overlay.
            // Give the tray menu a separate, activatable owner instead.
            let owner = CreateWindowExW(
                WS_EX_TOOLWINDOW,
                w!("FlickRustWheel"),
                w!("Flick Tray"),
                WS_POPUP,
                p.x,
                p.y,
                1,
                1,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            );
            if owner.is_null() {
                DestroyMenu(menu);
                self.emit(Event::Show);
                return;
            }
            ShowWindow(owner, SW_SHOW);
            SetForegroundWindow(owner);
            let id = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_RIGHTBUTTON,
                p.x,
                p.y,
                0,
                owner,
                null(),
            );
            DestroyWindow(owner);
            DestroyMenu(menu);
            // The nested popup loop may have consumed a wake message.
            PostMessageW(self.hwnd, WAKE, 0, 0);
            self.tray_choice(id);
        }
    }
    fn tray_choice(&self, id: i32) {
        match id {
            1 => self.emit(Event::Show),
            2 => self.emit(Event::Pause),
            3 => self.emit(Event::Run("commands".into(), 0)),
            4 => self.emit(Event::Quit),
            _ => {}
        }
    }
}

fn fullscreen() -> bool {
    unsafe {
        let hwnd = GetForegroundWindow();
        let mut rect: RECT = zeroed();
        if hwnd.is_null() || hwnd == GetShellWindow() || GetWindowRect(hwnd, &mut rect) == 0 {
            return false;
        }
        let mut name = [0u16; 64];
        let n = GetClassNameW(hwnd, name.as_mut_ptr(), name.len() as i32);
        if matches!(
            String::from_utf16_lossy(&name[..n as usize]).as_str(),
            "Progman" | "WorkerW"
        ) {
            return false;
        }
        let mut info: MONITORINFO = zeroed();
        info.cbSize = size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut info) == 0 {
            return false;
        }
        let screen = info.rcMonitor;
        rect.left <= screen.left
            && rect.top <= screen.top
            && rect.right >= screen.right
            && rect.bottom >= screen.bottom
    }
}

fn exe_name(hwnd: HWND) -> String {
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return String::new();
        }
        let mut path = [0u16; 1024];
        let mut n = path.len() as u32;
        let ok = QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut n);
        CloseHandle(process);
        if ok == 0 {
            return String::new();
        }
        String::from_utf16_lossy(&path[..n as usize])
            .rsplit('\\')
            .next()
            .unwrap_or_default()
            .to_owned()
    }
}
