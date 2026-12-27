use super::{native::*, t, Host};
use image::RgbaImage;
use std::{
    mem::size_of,
    ptr::{null, null_mut},
};
use windows_sys::Win32::System::Threading::GetCurrentProcessId;

pub(super) fn unlock() {
    unsafe {
        let mut hwnd = null_mut();
        loop {
            hwnd = FindWindowExW(null_mut(), hwnd, PIN_CLASS, null());
            if hwnd.is_null() {
                break;
            }
            let mut pid = 0;
            GetWindowThreadProcessId(hwnd, &mut pid);
            if pid == GetCurrentProcessId() {
                PostMessageW(hwnd, WM_APP_UNLOCK, 0, 0);
            }
        }
    }
}

const ICONS: [&str; 5] = ["copy", "save", "contrast", "mouse-pointer-2", "x"];
fn captions(en: bool) -> [&'static str; 5] {
    if en {
        [
            "Copy    Ctrl+C",
            "Save PNG    Ctrl+S",
            "Opacity    Ctrl+wheel",
            "Click through",
            "Close    Esc",
        ]
    } else {
        [
            "Копировать    Ctrl+C",
            "Сохранить PNG    Ctrl+S",
            "Прозрачность    Ctrl+колесо",
            "Пропускать клики",
            "Закрыть    Esc",
        ]
    }
}
unsafe fn menu(hwnd: HWND, en: bool) -> Option<usize> {
    let menu = CreatePopupMenu();
    for (i, s) in captions(en).iter().enumerate() {
        let title: Vec<u16> = s.encode_utf16().chain([0]).collect();
        AppendMenuW(menu, MF_STRING, i + 1, title.as_ptr());
    }
    let p = cursor();
    let index = TrackPopupMenu(
        menu,
        TPM_RETURNCMD | TPM_RIGHTBUTTON,
        p.x,
        p.y,
        0,
        hwnd,
        null(),
    );
    DestroyMenu(menu);
    (index as usize).checked_sub(1)
}
pub(super) fn run(host: &Host, image: RgbaImage, bounds: [i32; 4]) -> Result<(), ()> {
    unsafe {
        let [_, _, w, h] = bounds;
        let title = t(host.en, "Закреплённый фрагмент", "Pinned image");
        let mut source = Surface::new(w, h)?;
        source.pixels().copy_from_slice(image.as_raw());
        for pixel in source.pixels().chunks_exact_mut(4) {
            pixel.swap(0, 2);
        }
        let window = Popup::new(title, bounds, true, false)?;
        let hwnd = window.0;
        let mut scale = 1.0f64;
        let mut opacity = 255u8;
        let mut hover = false;
        let mut pass = false;
        let mut drag = None;
        let mut canvas = Surface::new(w, h)?;
        loop {
            let (cw, ch) = (canvas.w, canvas.h);
            SetStretchBltMode(canvas.dc, HALFTONE);
            StretchBlt(canvas.dc, 0, 0, cw, ch, source.dc, 0, 0, w, h, SRCCOPY);
            let cell = ((dpi(cursor()) * 32.) as i32).min((cw - 8) / 5).min(ch - 8);
            let visible = hover && !pass && drag.is_none() && cell >= 20;
            let left = (cw - cell * 5) / 2;
            let hit = |p: POINT| -> Option<usize> {
                if visible && (left..left + 5 * cell).contains(&p.x) && (4..4 + cell).contains(&p.y)
                {
                    Some(((p.x - left) / cell) as usize)
                } else {
                    None
                }
            };
            if visible {
                let hovered = hit(local(hwnd));
                canvas.panel([left - 4, 0, 5 * cell + 8, cell + 8], 10, DARK, 0x383838);
                for (i, name) in ICONS.iter().enumerate() {
                    let x = left + i as i32 * cell;
                    if hovered == Some(i) {
                        canvas.panel([x, 4, cell, cell], 7, 0x3B3430, 0x3B3430);
                    }
                    canvas.icon(
                        name,
                        x,
                        4,
                        cell,
                        if hovered == Some(i) { ACCENT } else { WHITE },
                    );
                }
                if let Some(i) = hovered.filter(|_| ch > cell * 2 + 8) {
                    let label = captions(host.en)[i];
                    let width = (label.chars().count() as i32 * cell / 4 + 16).min(cw);
                    canvas.panel(
                        [(cw - width) / 2, cell + 10, width, cell],
                        8,
                        DARK,
                        0x383838,
                    );
                    canvas.text(
                        (cw - width) / 2 + 6,
                        cell + 10 + cell / 4,
                        cell * 2 / 5,
                        WHITE,
                        label,
                    );
                }
            }
            canvas.present(hwnd);
            let Some(msg) = window.next() else { break };
            let p = super::select::pointer(&msg, hwnd);
            let mut action = None;
            match msg.message {
                WM_LBUTTONDBLCLK => break,
                WM_LBUTTONDOWN => {
                    action = hit(p);
                    if action.is_none() {
                        SetCapture(hwnd);
                        drag = Some(p);
                    }
                }
                WM_LBUTTONUP => {
                    ReleaseCapture();
                    drag = None;
                }
                WM_RBUTTONDOWN => {
                    action = menu(hwnd, host.en);
                }
                WM_MOUSEMOVE => {
                    if let Some(origin) = drag {
                        let c = cursor();
                        SetWindowPos(
                            hwnd,
                            HWND_TOPMOST,
                            c.x - origin.x,
                            c.y - origin.y,
                            0,
                            0,
                            SWP_NOSIZE | SWP_NOACTIVATE,
                        );
                    } else if !hover {
                        hover = true;
                        TrackMouseEvent(&mut TRACKMOUSEEVENT {
                            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                            dwFlags: TME_LEAVE,
                            hwndTrack: hwnd,
                            dwHoverTime: 0,
                        });
                    }
                }
                0x02A3 => hover = false, // WM_MOUSELEAVE
                WM_MOUSEWHEEL => {
                    let delta = (msg.wParam >> 16) as i16;
                    if ctrl() {
                        opacity =
                            (opacity as i32 + 25 * delta.signum() as i32).clamp(51, 255) as u8;
                        SetLayeredWindowAttributes(hwnd, 0, opacity, LWA_ALPHA);
                    } else {
                        let limit = (8000. / w.max(h) as f64)
                            .min((24_000_000. / (w as f64 * h as f64)).sqrt())
                            .clamp(1., 12.);
                        let new = (scale * 1.12f64.powf(delta as f64 / 120.)).clamp(0.05, limit);
                        let width = (new * w as f64).round().max(1.) as i32;
                        let height = (new * h as f64).round().max(1.) as i32;
                        if let Ok(buffer) = Surface::new(width, height) {
                            let c = cursor();
                            let left = c.x - (p.x as f64 * new / scale).round() as i32;
                            let top = c.y - (p.y as f64 * new / scale).round() as i32;
                            SetWindowPos(
                                hwnd,
                                HWND_TOPMOST,
                                left,
                                top,
                                width,
                                height,
                                SWP_NOACTIVATE,
                            );
                            canvas = buffer;
                            scale = new;
                        }
                    }
                }
                WM_APP_UNLOCK if pass => action = Some(3),
                WM_KEYDOWN if ctrl() => {
                    action = match msg.wParam as u16 {
                        VK_C => Some(0),
                        VK_S => Some(1),
                        _ => None,
                    }
                }
                _ => {}
            }
            match action {
                Some(0) => host.copied(super::copy_image(&image)),
                Some(1) => host.export(&window, image.clone(), true),
                Some(2) => {
                    opacity = if opacity <= 90 { 255 } else { opacity - 51 };
                    SetLayeredWindowAttributes(hwnd, 0, opacity, LWA_ALPHA);
                }
                Some(3) => {
                    let style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
                    SetWindowLongW(hwnd, GWL_EXSTYLE, (style ^ WS_EX_TRANSPARENT) as i32);
                    let previous = pass;
                    pass = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT != 0;
                    hover = false;
                    if pass == previous {
                        host.toast(t(
                            host.en,
                            "Не удалось изменить режим кликов",
                            "Cannot change click mode",
                        ));
                    } else if pass {
                        host.toast(t(
                            host.en,
                            "Вернуть клики можно через значок Flick в трее",
                            "Restore clicks via the Flick tray menu",
                        ));
                    }
                }
                Some(4) => break,
                _ => {}
            }
        }
        Ok(())
    }
}
