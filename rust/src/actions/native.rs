use std::{
    mem::size_of,
    ptr::null_mut,
    thread::sleep,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::{BOOL, HWND, LPARAM},
    Graphics::{
        Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED},
        Gdi::*,
    },
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Target {
    hwnd: isize,
    pid: u32,
}

impl Target {
    pub(super) fn handle(self) -> isize {
        self.hwnd
    }
    pub(super) fn new(handle: isize) -> Option<Self> {
        let hwnd = handle as HWND;
        let mut pid = 0;
        unsafe {
            if hwnd.is_null()
                || GetWindowThreadProcessId(hwnd, &mut pid) == 0
                || pid == std::process::id()
                || IsWindowVisible(hwnd) == 0
                || hwnd == GetShellWindow()
                || !GetWindow(hwnd, GW_OWNER).is_null()
            {
                return None;
            }
        }
        Some(Self { hwnd: handle, pid })
    }
    pub(super) fn valid(self) -> bool {
        Self::new(self.hwnd) == Some(self)
    }
    pub(super) fn title(self) -> String {
        let mut buf = [0; 512];
        let n = unsafe { GetWindowTextW(self.hwnd as HWND, buf.as_mut_ptr(), buf.len() as i32) };
        String::from_utf16_lossy(&buf[..n as usize])
    }
    pub(super) fn pinned(self) -> bool {
        unsafe { (GetWindowLongW(self.hwnd as HWND, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST) != 0 }
    }
    pub(super) fn toggle_pin(self) -> bool {
        let after = if self.pinned() {
            HWND_NOTOPMOST
        } else {
            HWND_TOPMOST
        };
        self.valid()
            && unsafe {
                SetWindowPos(
                    self.hwnd as HWND,
                    after,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                ) != 0
            }
    }
    pub(super) fn minimize(self) -> bool {
        self.valid() && unsafe { ShowWindowAsync(self.hwnd as HWND, SW_MINIMIZE) != 0 }
    }
    pub(super) fn paste(self, text: &str) -> Result<(), String> {
        const LOST: &str = "Paste cancelled. Check the original window.";
        if !self.valid() {
            return Err(LOST.into());
        }
        let hwnd = self.hwnd as HWND;
        unsafe {
            SetForegroundWindow(hwnd);
        }
        let modifiers = || {
            [VK_SHIFT, VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN]
                .iter()
                .any(|&key| unsafe { GetAsyncKeyState(key as i32) < 0 })
        };
        for _ in 0..40 {
            if !modifiers() {
                break;
            }
            sleep(Duration::from_millis(15));
        }
        let safe = || !modifiers() && self.valid() && unsafe { GetForegroundWindow() == hwnd };
        if !safe() {
            return Err(LOST.into());
        }
        crate::capture::copy_text(text)?;
        if !safe() {
            return Err(LOST.into());
        }
        press(VK_V, true)
    }
}

pub(super) fn windows() -> Vec<Target> {
    unsafe extern "system" fn collect(hwnd: HWND, data: LPARAM) -> BOOL {
        let Some(target) = Target::new(hwnd as isize) else {
            return 1;
        };
        let mut cloaked: u32 = 0;
        if GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW == 0
            && GetWindowTextLengthW(hwnd) > 0
            && (DwmGetWindowAttribute(
                hwnd,
                DWMWA_CLOAKED as u32,
                (&mut cloaked as *mut u32).cast(),
                4,
            ) != 0
                || cloaked == 0)
        {
            // EnumWindows calls this callback synchronously on the current thread.
            (*(data as *mut Vec<Target>)).push(target);
        }
        1
    }
    let mut result = Vec::<Target>::new();
    unsafe {
        EnumWindows(Some(collect), (&mut result as *mut Vec<Target>) as LPARAM);
    }
    result
}

pub(super) fn minimizable() -> Vec<Target> {
    windows()
        .into_iter()
        .filter(|w| unsafe { IsIconic(w.hwnd as HWND) == 0 })
        .collect()
}

pub fn arrange(pids: &[u32]) -> Result<(), String> {
    if pids.is_empty() {
        return Err("No apps selected".into());
    }
    let deadline = Instant::now() + Duration::from_secs(8);
    let mut targets = Vec::new();
    loop {
        targets.clear();
        let open = windows();
        for pid in pids {
            if let Some(&target) = open.iter().find(|w| w.pid == *pid) {
                if !targets.contains(&target) {
                    targets.push(target);
                }
            } else {
                break;
            }
        }
        if pids.iter().all(|&id| targets.iter().any(|t| t.pid == id)) {
            break;
        }
        if Instant::now() >= deadline {
            return Err("Could not find all launched windows".into());
        }
        sleep(Duration::from_millis(120));
    }
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..unsafe { std::mem::zeroed() }
    };
    unsafe {
        let monitor = MonitorFromWindow(targets[0].hwnd as HWND, MONITOR_DEFAULTTONEAREST);
        if GetMonitorInfoW(monitor, &mut info) == 0 {
            return Err("Monitor unavailable".into());
        }
    }
    let area = info.rcWork;
    let n = targets.len() as i32;
    let cols = (n as f64).sqrt().ceil() as i32;
    let rows = (n + cols - 1) / cols;
    for (i, t) in targets.into_iter().enumerate() {
        if !t.valid() {
            return Err("Window closed".into());
        }
        let (row, col) = (i as i32 / cols, i as i32 % cols);
        let width = (area.right - area.left) / cols.min(n - row * cols);
        let height = (area.bottom - area.top) / rows;
        let hwnd = t.hwnd as HWND;
        unsafe {
            if IsIconic(hwnd) != 0 || IsZoomed(hwnd) != 0 {
                ShowWindowAsync(hwnd, SW_RESTORE);
            }
            if SetWindowPos(
                hwnd,
                null_mut(),
                area.left + col * width,
                area.top + row * height,
                width,
                height,
                SWP_ASYNCWINDOWPOS | SWP_NOACTIVATE | SWP_NOZORDER,
            ) == 0
            {
                return Err("Window placement failed".into());
            }
        }
    }
    Ok(())
}

pub(super) fn press(key: u16, ctrl: bool) -> Result<(), String> {
    fn event(vk: u16, up: bool) -> INPUT {
        let mut ev: INPUT = unsafe { std::mem::zeroed() };
        ev.r#type = INPUT_KEYBOARD;
        ev.Anonymous.ki.wVk = vk;
        ev.Anonymous.ki.dwFlags = if up { KEYEVENTF_KEYUP } else { 0 }
            | if vk >= VK_VOLUME_MUTE {
                KEYEVENTF_EXTENDEDKEY
            } else {
                0
            };
        ev
    }
    let events = [
        event(VK_CONTROL, false),
        event(key, false),
        event(key, true),
        event(VK_CONTROL, true),
    ];
    let events = if ctrl { &events[..] } else { &events[1..3] };
    let sent = unsafe {
        SendInput(
            events.len() as u32,
            events.as_ptr(),
            size_of::<INPUT>() as i32,
        )
    };
    if sent as usize != events.len() {
        if ctrl && sent > 0 {
            unsafe {
                SendInput(1, &event(VK_CONTROL, true), size_of::<INPUT>() as i32);
            }
        }
        Err("Windows blocked input".into())
    } else {
        Ok(())
    }
}

pub fn volume(percent: u32) -> Result<(), String> {
    use windows::Win32::{
        Media::Audio::{Endpoints::IAudioEndpointVolume, *},
        System::Com::*,
    };
    if percent > 100 {
        return Err("Expected volume from 0 to 100".into());
    }
    unsafe {
        let initialized = CoInitializeEx(None, COINIT_MULTITHREADED);
        if initialized.is_err() && initialized != windows::Win32::Foundation::RPC_E_CHANGED_MODE {
            return Err(initialized.message().to_string());
        }
        let result = (|| -> windows::core::Result<()> {
            let devices: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let endpoint = devices.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
            let volume: IAudioEndpointVolume = endpoint.Activate(CLSCTX_ALL, None)?;
            volume.SetMasterVolumeLevelScalar(percent as f32 / 100., std::ptr::null())
        })();
        if initialized.is_ok() {
            CoUninitialize();
        }
        result.map_err(|error| error.to_string())
    }
}

pub(super) fn local(path: &str) -> bool {
    let b = path.as_bytes();
    if b.len() < 3
        || !b[0].is_ascii_alphabetic()
        || b[1] != b':'
        || !matches!(b[2], b'\\' | b'/')
        || b[3..].contains(&b':')
    {
        return false;
    }
    let drive = [b[0] as u16, 58, 92, 0];
    // Windows DRIVE_REMOVABLE / DRIVE_FIXED. Never probe a UNC or mapped network path.
    matches!(
        unsafe { windows_sys::Win32::Storage::FileSystem::GetDriveTypeW(drive.as_ptr()) },
        2 | 3
    )
}

pub(super) fn launch(kind: &str, value: &str) -> bool {
    if !super::quick::allowed(kind, value) {
        return false;
    }
    if kind == "exe" {
        return std::process::Command::new(value).spawn().is_ok();
    }
    use windows::core::{w, HSTRING};
    use windows::Win32::{
        Foundation::HWND,
        UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
    };
    let url = HSTRING::from(value);
    unsafe {
        ShellExecuteW(HWND::default(), w!("open"), &url, None, None, SW_SHOWNORMAL).0 as isize > 32
    }
}
