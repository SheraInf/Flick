//! Only install the keyboard hook while a wheel is open. The hook never
//! renders or runs a tool. Forward just navigation and dismissal signals.
use super::*;
use std::cell::Cell;

pub(super) const NAVIGATE: u32 = WM_APP + 41;
pub(super) const CLICK: u32 = WM_APP + 42;
pub(super) const GESTURE: u32 = WM_APP + 43;
pub(super) const RELEASE: u32 = 0;
pub(super) const ESCAPE: u32 = 27;
pub(super) const ENTER: u32 = 13;
pub(super) const DIRECTIONS: [&str; 8] = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Chord {
    mods: u32,
    vk: u32,
}

impl Chord {
    pub fn parse(text: &str) -> Option<Self> {
        let upper = text.to_ascii_uppercase();
        let mut parts = upper.split('+').map(str::trim);
        let key = parts.next_back()?;
        let mut mods = 0;
        for part in parts {
            let flag = match part {
                "ALT" => MOD_ALT,
                "CTRL" | "CONTROL" => MOD_CONTROL,
                "SHIFT" => MOD_SHIFT,
                "WIN" => MOD_WIN,
                _ => return None,
            };
            if mods & flag != 0 {
                return None;
            }
            mods |= flag;
        }
        let vk = match key {
            "SPACE" => 32,
            "TAB" => 9,
            "ENTER" | "RETURN" => ENTER,
            "ESC" | "ESCAPE" => ESCAPE,
            "BACK" | "BACKSPACE" => 8,
            "END" => 35,
            "HOME" => 36,
            "PAGEUP" | "PRIOR" => 33,
            "PAGEDOWN" | "NEXT" => 34,
            "LEFT" => 37,
            "UP" => 38,
            "RIGHT" => 39,
            "DOWN" => 40,
            "INSERT" => 45,
            "DELETE" => 46,
            "OEMTILDE" | "OEM3" | "\u{60}" => 192,
            "OEMMINUS" | "-" => 189,
            "OEMPLUS" | "=" => 187,
            "OEMCOMMA" | "," => 188,
            "OEMPERIOD" | "." => 190,
            _ => match key.as_bytes() {
                [c] if c.is_ascii_alphanumeric() => *c as u32,
                [b'D', d @ b'0'..=b'9'] => *d as u32,
                [b'N', b'U', b'M', b'P', b'A', b'D', d @ b'0'..=b'9'] => 96 + (*d - b'0') as u32,
                [b'F', b'1'..=b'9', ..] => {
                    let n = key[1..].parse::<u32>().ok()?;
                    // F12 is reserved for the debugger by Windows.
                    if n > 24 || n == 12 {
                        return None;
                    }
                    111 + n
                }
                _ => return None,
            },
        };
        (mods != 0 || (112..=135).contains(&vk)).then_some(Self { mods, vk })
    }

    pub fn register(self, hwnd: HWND, id: i32) -> bool {
        unsafe { RegisterHotKey(hwnd, id, self.mods | MOD_NOREPEAT, self.vk) != 0 }
    }

    pub fn matches(self, data: LPARAM) -> bool {
        self.mods == data as u32 & 15 && self.vk == (data as u32 >> 16)
    }

    fn includes(self, vk: u32) -> bool {
        self.vk == vk
            || self.mods
                & match vk {
                    18 | 164 | 165 => MOD_ALT,
                    17 | 162 | 163 => MOD_CONTROL,
                    16 | 160 | 161 => MOD_SHIFT,
                    91 | 92 => MOD_WIN,
                    _ => 0,
                }
                != 0
    }

    pub fn held(self) -> bool {
        let down = |vk| unsafe { GetAsyncKeyState(vk) < 0 };
        down(self.vk as i32)
            && (!self.includes(18) || down(18))
            && (!self.includes(17) || down(17))
            && (!self.includes(16) || down(16))
            && (!self.includes(91) || down(91) || down(92))
    }
}

#[derive(Clone, Copy)]
struct Route {
    hwnd: HWND,
    token: usize,
    menu: bool,
    hold: Option<Chord>,
    gestures: bool,
    skip_fullscreen: bool,
}

thread_local! {
    static ROUTE: Cell<Option<Route>> = const { Cell::new(None) };
    static START: Cell<Option<POINT>> = const { Cell::new(None) };
}

#[derive(Default)]
pub(super) struct Hooks {
    pub token: usize,
    keyboard: HHOOK,
    mouse: HHOOK,
}

impl Hooks {
    pub fn configure(
        &mut self,
        hwnd: HWND,
        settings: &Settings,
        menu: bool,
        hold: Option<Chord>,
    ) -> bool {
        let gestures = !settings.paused && !settings.gestures.is_empty() && !menu;
        self.token = self.token.wrapping_add(1);
        START.set(None);
        ROUTE.set(Some(Route {
            hwnd,
            token: self.token,
            menu,
            hold,
            gestures,
            skip_fullscreen: settings.fullscreen,
        }));
        unsafe {
            let module = GetModuleHandleW(null());
            if !menu {
                unhook(&mut self.keyboard);
            } else if self.keyboard.is_null() {
                self.keyboard = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard), module, 0);
            }
            if !(menu || gestures) {
                unhook(&mut self.mouse);
            } else if self.mouse.is_null() {
                self.mouse = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse), module, 0);
            }
        }
        (!menu || !self.keyboard.is_null()) && (!(menu || gestures) || !self.mouse.is_null())
    }
}

fn unhook(hook: &mut HHOOK) {
    if !hook.is_null() {
        unsafe {
            UnhookWindowsHookEx(std::mem::replace(hook, null_mut()));
        }
    }
}

impl Drop for Hooks {
    fn drop(&mut self) {
        ROUTE.set(None);
        unhook(&mut self.keyboard);
        unhook(&mut self.mouse);
    }
}

unsafe extern "system" fn keyboard(code: i32, msg: WPARAM, data: LPARAM) -> LRESULT {
    if code >= 0 {
        if let Some(route) = ROUTE.get().filter(|r| r.menu) {
            let vk = (*(data as *const KBDLLHOOKSTRUCT)).vkCode;
            if matches!(msg as u32, WM_KEYUP | WM_SYSKEYUP) {
                if route.hold.is_some_and(|key| key.includes(vk)) {
                    PostMessageW(route.hwnd, NAVIGATE, route.token, RELEASE as isize);
                }
            } else if !route.hold.is_some_and(|key| key.vk == vk)
                && matches!(vk, ESCAPE | ENTER | 37..=40 | 49..=57 | 97..=105)
            {
                PostMessageW(route.hwnd, NAVIGATE, route.token, vk as isize);
                return 1;
            }
        }
    }
    CallNextHookEx(null_mut(), code, msg, data)
}

unsafe extern "system" fn mouse(code: i32, msg: WPARAM, data: LPARAM) -> LRESULT {
    if code >= 0 {
        if let Some(route) = ROUTE.get() {
            match msg as u32 {
                WM_LBUTTONDOWN if route.menu => {
                    let p = (*(data as *const MSLLHOOKSTRUCT)).pt;
                    let packed = ((p.y as isize) << 32) | p.x as u32 as isize;
                    PostMessageW(route.hwnd, CLICK, route.token, packed);
                    return 1;
                }
                WM_RBUTTONDOWN if route.menu => {
                    PostMessageW(route.hwnd, NAVIGATE, route.token, ESCAPE as isize);
                    return 1;
                }
                WM_XBUTTONDOWN | WM_XBUTTONUP if route.gestures => {
                    let event = &*(data as *const MSLLHOOKSTRUCT);
                    if event.mouseData >> 16 == 2 && event.flags & LLMHF_INJECTED == 0 {
                        if msg as u32 == WM_XBUTTONDOWN {
                            if !route.skip_fullscreen || !fullscreen() {
                                START.set(Some(event.pt));
                                return 1;
                            }
                        } else if let Some(p) = START.take() {
                            if let Some(i) = wheel::hit(
                                (event.pt.x - p.x) as f32,
                                (event.pt.y - p.y) as f32,
                                DIRECTIONS.len(),
                                48.0 * overlay::dpi(p),
                            ) {
                                PostMessageW(route.hwnd, GESTURE, route.token, i as isize);
                            }
                            return 1;
                        }
                    }
                }
                _ => (),
            }
        }
    }
    CallNextHookEx(null_mut(), code, msg, data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chord_identity_and_key_release() {
        let a = Chord::parse("Alt+Space").unwrap();
        assert!(a.matches((32 << 16) | 1));
        assert!(!a.matches((32 << 16) | 3));
        assert!(a.includes(164) && a.includes(165) && a.includes(32));
        assert!(!a.includes(17));
        assert_eq!(
            Chord::parse(" Control + alt + D1 "),
            Chord::parse("ALT+ctrl+1")
        );
        for valid in ["F1", "F24", "Win+Shift+A", "Ctrl+NumPad5"] {
            assert!(valid_chord(valid));
        }
        for invalid in [
            "",
            "1",
            "Alt",
            "Ctrl+",
            "Alt++A",
            "Alt+ALT+Space",
            "F25",
            "Ctrl+F12",
            "Shift+Win",
        ] {
            assert!(!valid_chord(invalid));
        }
    }
}
