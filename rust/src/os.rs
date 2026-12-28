use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicIsize, Ordering};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{Registry::*, Threading::*},
        UI::{HiDpi::*, WindowsAndMessaging::*},
    },
};
static MAIN: AtomicIsize = AtomicIsize::new(0);
// RedrawWindow(RDW_INTERNALPAINT) is suppressed on hidden windows.
// Wake the UI explicitly without activating or showing the settings window.
pub fn wake() {
    let hwnd = MAIN.load(Ordering::Relaxed) as HWND;
    unsafe {
        if !hwnd.is_null() && (IsWindowVisible(hwnd) == 0 || IsIconic(hwnd) != 0) {
            PostMessageW(hwnd, WM_PAINT, 0, 0);
        }
    }
}
pub fn wake_after(ms: u32) {
    let hwnd = MAIN.load(Ordering::Relaxed) as HWND;
    unsafe extern "system" fn tick(hwnd: HWND, _: u32, id: usize, _: u32) {
        KillTimer(hwnd, id);
        wake();
    }
    if !hwnd.is_null() {
        unsafe {
            SetTimer(hwnd, 0x71F1, ms.max(12), Some(tick));
        }
    }
}
pub fn detach() {
    MAIN.store(0, Ordering::Relaxed);
}
pub fn backdrop(frame: &eframe::Frame, light: bool, enabled: bool) -> bool {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let Ok(handle) = frame.window_handle() else {
        return false;
    };
    let RawWindowHandle::Win32(window) = handle.as_raw() else {
        return false;
    };
    MAIN.store(window.hwnd.get(), Ordering::Relaxed);
    material(window.hwnd.get() as HWND, light, enabled)
}

pub fn panel_backdrop(title: &str, light: bool, enabled: bool) -> bool {
    // eframe provides a raw handle only for the main window. Secondary
    // windows have unique titles. Never apply attributes outside our UI thread.
    let title = wide(title);
    let hwnd = unsafe { FindWindowW(null(), title.as_ptr()) };
    if hwnd.is_null()
        || hwnd as isize == MAIN.load(Ordering::Relaxed)
        || unsafe { GetWindowThreadProcessId(hwnd, null_mut()) != GetCurrentThreadId() }
    {
        return false;
    }
    // On WGL, glutin can drop the transparent flag on secondary windows.
    // Explicitly enable alpha composition before applying the system backdrop.
    if enabled {
        use windows_sys::Win32::Graphics::Dwm::*;
        unsafe {
            let region = CreateRectRgn(0, 0, 0, 0);
            if region.is_null() {
                return false;
            }
            let options = DWM_BLURBEHIND {
                dwFlags: DWM_BB_ENABLE | DWM_BB_BLURREGION,
                fEnable: 1,
                hRgnBlur: region,
                fTransitionOnMaximized: 0,
            };
            let result = DwmEnableBlurBehindWindow(hwnd, &options);
            DeleteObject(region);
            if result < 0 {
                return false;
            }
        }
    }
    material(hwnd, light, enabled)
}

fn material(hwnd: HWND, light: bool, enabled: bool) -> bool {
    use windows_sys::Win32::Graphics::Dwm::*;
    let set = |key: i32, v: i32| unsafe {
        DwmSetWindowAttribute(hwnd, key as u32, (&v as *const i32).cast(), 4) >= 0
    };
    set(DWMWA_USE_IMMERSIVE_DARK_MODE, (!light) as i32);
    set(DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND);
    set(
        DWMWA_SYSTEMBACKDROP_TYPE,
        if enabled {
            DWMSBT_TRANSIENTWINDOW
        } else {
            DWMSBT_NONE
        },
    ) && enabled
}
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
pub fn confirm(question: &str) -> bool {
    unsafe {
        MessageBoxW(
            null_mut(),
            wide(question).as_ptr(),
            w!("Flick"),
            MB_YESNO | MB_DEFBUTTON2 | MB_ICONQUESTION | MB_TOPMOST,
        ) == IDYES
    }
}
pub fn error(message: &str) {
    unsafe {
        MessageBoxW(
            null_mut(),
            wide(message).as_ptr(),
            w!("Flick"),
            MB_OK | MB_ICONERROR,
        );
    }
}
pub fn screen_position([x, y, w, h]: [i32; 4], width: f32, height: f32) -> egui::Pos2 {
    unsafe {
        let monitor = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of_val(&info) as _;
        GetMonitorInfoW(monitor, &mut info);
        let r = info.rcWork;
        let (mut dx, mut dy) = (96, 96);
        GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        let scale = dx.max(1) as f32 / 96.;
        let bound_x = r.right - (width * scale) as i32 - 10;
        let bound_y = r.bottom - (height * scale) as i32 - 12;
        let px = if x + w + 10 <= bound_x {
            x + w + 10
        } else {
            x - (width * scale) as i32 - 10
        };
        let py = if px < r.left { y + h + 12 } else { y };
        egui::pos2(
            px.min(bound_x).max(r.left) as f32 / scale,
            py.min(bound_y).max(r.top + 30) as f32 / scale,
        )
    }
}
pub fn system_light() -> bool {
    unsafe {
        let mut v = 0u32;
        let mut size = 4;
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            null_mut(),
            (&mut v as *mut u32).cast(),
            &mut size,
        ) == 0
            && v == 1
    }
}
const RUN: *const u16 = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
pub fn autostart() -> bool {
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            RUN,
            w!("FlickRust"),
            RRF_RT_REG_SZ,
            null_mut(),
            null_mut(),
            null_mut(),
        ) == 0
    }
}
pub fn set_autostart(enabled: bool) -> bool {
    unsafe {
        if !enabled {
            return RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, w!("FlickRust")) == 0;
        }
        let Ok(exe) = std::env::current_exe() else {
            return false;
        };
        let cmd = wide(&format!("\"{}\" --tray", exe.display()));
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            RUN,
            w!("FlickRust"),
            REG_SZ,
            cmd.as_ptr().cast(),
            (cmd.len() * 2) as _,
        ) == 0
    }
}
pub fn installed() -> bool {
    use std::os::windows::ffi::OsStringExt;
    let mut buffer = vec![0u16; 32768];
    let mut bytes = (buffer.len() * 2) as u32;
    unsafe {
        if RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Flick\\Rust"),
            w!("InstallPath"),
            RRF_RT_REG_SZ,
            null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut bytes,
        ) != 0
        {
            return false;
        }
    }
    let n = buffer.iter().position(|c| *c == 0).unwrap_or(0);
    if n == 0 {
        return false;
    }
    let target =
        std::path::PathBuf::from(std::ffi::OsString::from_wide(&buffer[..n])).join("Flick.exe");
    std::env::current_exe()
        .is_ok_and(|exe| exe.as_os_str().eq_ignore_ascii_case(target.as_os_str()))
}
pub fn wait_previous() {
    for _ in 0..100 {
        let mutex = unsafe { OpenMutexW(0x00100000, 0, w!("Local\\Flick.Rust.02")) };
        if mutex.is_null() {
            return;
        }
        unsafe {
            CloseHandle(mutex);
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}
pub fn single() -> bool {
    unsafe {
        let h = CreateMutexW(null(), 0, w!("Local\\Flick.Rust.02"));
        if h.is_null() {
            return false;
        }
        if GetLastError() != ERROR_ALREADY_EXISTS {
            return true;
        }
        let other = FindWindowW(w!("FlickRustWheel"), null());
        if !other.is_null() {
            PostMessageW(other, WM_APP + 33, 0, WM_LBUTTONUP as _);
        }
        false
    }
}
pub fn sound() {
    #[link(name = "winmm")]
    extern "system" {
        fn PlaySoundW(name: *const u16, h: HMODULE, flags: u32) -> i32;
    }
    unsafe {
        PlaySoundW(w!("SystemAsterisk"), null_mut(), 0x10003);
    }
}
