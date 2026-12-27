use image::RgbaImage;
use std::{
    mem::{size_of, zeroed},
    ptr::{null, null_mut},
};
pub(super) use windows_sys::Win32::{
    Foundation::{HWND, POINT, RECT},
    Graphics::Gdi::*,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};
use windows_sys::Win32::{
    Graphics::Dwm::DwmFlush,
    System::LibraryLoader::GetModuleHandleW,
    UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
};

pub(super) const WHITE: u32 = 0xF7F5F5;
pub(super) const DARK: u32 = 0x191717;
pub(super) const ACCENT: u32 = 0xFFA0B9;

pub(super) fn cursor() -> POINT {
    unsafe {
        let mut p = zeroed();
        GetCursorPos(&mut p);
        p
    }
}
pub(super) fn local(hwnd: HWND) -> POINT {
    unsafe {
        let mut p = cursor();
        ScreenToClient(hwnd, &mut p);
        p
    }
}
pub(super) fn monitor(p: POINT) -> RECT {
    unsafe {
        let mut info: MONITORINFO = zeroed();
        info.cbSize = size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST), &mut info);
        info.rcMonitor
    }
}
pub(super) fn dpi(p: POINT) -> f32 {
    unsafe {
        let (mut x, mut y) = (96, 96);
        GetDpiForMonitor(
            MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST),
            MDT_EFFECTIVE_DPI,
            &mut x,
            &mut y,
        );
        (x as f32 / 96.).clamp(1., 4.)
    }
}
pub(super) fn ctrl() -> bool {
    unsafe { GetKeyState(VK_CONTROL as i32) < 0 }
}
pub(super) fn area(a: POINT, b: POINT, w: i32, h: i32) -> [i32; 4] {
    let x = a.x.min(b.x).clamp(0, w);
    let y = a.y.min(b.y).clamp(0, h);
    [
        x,
        y,
        a.x.max(b.x).clamp(0, w) - x,
        a.y.max(b.y).clamp(0, h) - y,
    ]
}

// The DIB remains selected on this worker thread. Its allocation belongs to
// the bitmap. Synchronize pending GDI operations before accessing its memory.
pub(super) struct Surface {
    pub dc: HDC,
    pub w: i32,
    pub h: i32,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u8,
}
impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}
impl Surface {
    pub fn new(w: i32, h: i32) -> Result<Self, ()> {
        unsafe {
            if w < 1 || h < 1 || i64::from(w) * i64::from(h) > 128_000_000 {
                return Err(());
            }
            let dc = CreateCompatibleDC(null_mut());
            if dc.is_null() {
                return Err(());
            }
            let mut info: BITMAPINFO = zeroed();
            info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
            info.bmiHeader.biWidth = w;
            info.bmiHeader.biHeight = -h;
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            let mut data = null_mut();
            let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut data, null_mut(), 0);
            let old = SelectObject(dc, bitmap);
            if old.is_null() || data.is_null() {
                DeleteObject(bitmap);
                DeleteDC(dc);
                return Err(());
            }
            SetBkMode(dc, TRANSPARENT as i32);
            Ok(Self {
                dc,
                w,
                h,
                bitmap,
                old,
                bits: data.cast(),
            })
        }
    }
    pub fn grab([x, y, w, h]: [i32; 4]) -> Result<Self, ()> {
        unsafe {
            let surface = Self::new(w, h)?;
            DwmFlush();
            let screen = GetDC(null_mut());
            if screen.is_null() {
                return Err(());
            }
            let ok = BitBlt(surface.dc, 0, 0, w, h, screen, x, y, SRCCOPY | CAPTUREBLT);
            ReleaseDC(null_mut(), screen);
            if ok == 0 {
                return Err(());
            }
            Ok(surface)
        }
    }
    pub fn pixels(&mut self) -> &mut [u8] {
        unsafe {
            GdiFlush();
            std::slice::from_raw_parts_mut(self.bits, (self.w * self.h * 4) as usize)
        }
    }
    pub fn image(&mut self, [x, y, w, h]: [i32; 4]) -> RgbaImage {
        let stride = (self.w * 4) as usize;
        let bytes = self.pixels();
        let mut dst = RgbaImage::new(w as u32, h as u32);
        for (i, row) in dst.as_mut().chunks_exact_mut(w as usize * 4).enumerate() {
            let offset = (i + y as usize) * stride + x as usize * 4;
            row.copy_from_slice(&bytes[offset..offset + row.len()]);
            for p in row.chunks_exact_mut(4) {
                p.swap(0, 2);
                p[3] = 255;
            }
        }
        dst
    }
    pub fn copy(&self, src: &Self) {
        unsafe {
            BitBlt(self.dc, 0, 0, self.w, self.h, src.dc, 0, 0, SRCCOPY);
        }
    }
    pub fn present(&self, hwnd: HWND) {
        unsafe {
            let dc = GetDC(hwnd);
            if !dc.is_null() {
                BitBlt(dc, 0, 0, self.w, self.h, self.dc, 0, 0, SRCCOPY);
                ReleaseDC(hwnd, dc);
                ValidateRect(hwnd, null());
            }
        }
    }
    pub fn panel(&self, [x, y, w, h]: [i32; 4], radius: i32, fill: u32, border: u32) {
        unsafe {
            let brush = CreateSolidBrush(fill);
            let pen = CreatePen(PS_SOLID, 1, border);
            let old = SelectObject(self.dc, brush);
            let previous = SelectObject(self.dc, pen);
            RoundRect(self.dc, x, y, x + w, y + h, 2 * radius, 2 * radius);
            SelectObject(self.dc, previous);
            SelectObject(self.dc, old);
            DeleteObject(brush);
            DeleteObject(pen);
        }
    }
    pub fn text(&self, x: i32, y: i32, px: i32, color: u32, value: &str) {
        unsafe {
            let face = CreateFontW(
                -px,
                0,
                0,
                0,
                500,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                0,
                0,
                ANTIALIASED_QUALITY as u32,
                0,
                windows_sys::w!("Segoe UI Variable Text"),
            );
            let old = SelectObject(self.dc, face);
            SetTextColor(self.dc, color);
            for (index, line) in value.lines().enumerate() {
                let words: Vec<u16> = line.encode_utf16().collect();
                TextOutW(
                    self.dc,
                    x,
                    y + (index as i32) * (px + px / 3),
                    words.as_ptr(),
                    words.len() as i32,
                );
            }
            SelectObject(self.dc, old);
            DeleteObject(face);
        }
    }
    pub fn icon(&mut self, name: &str, x: i32, y: i32, side: i32, color: u32) {
        let Some(mut icon) = tiny_skia::Pixmap::new(side as u32, side as u32) else {
            return;
        };
        let center = side as f32 / 2.;
        crate::wheel::draw_icon(
            &mut icon,
            name,
            center,
            center,
            side as f32 * 0.57,
            [color as u8, (color >> 8) as u8, (color >> 16) as u8, 255],
        );
        let (w, h) = (self.w, self.h);
        let bytes = self.pixels();
        for j in 0..side {
            if !(0..h).contains(&(j + y)) {
                continue;
            }
            for i in 0..side {
                if !(0..w).contains(&(i + x)) {
                    continue;
                }
                let pixel = icon.pixels()[(j * side + i) as usize];
                let offset = 4 * ((j + y) * w + i + x) as usize;
                for (k, c) in [pixel.blue(), pixel.green(), pixel.red()]
                    .into_iter()
                    .enumerate()
                {
                    let dst = &mut bytes[offset + k];
                    *dst =
                        c.saturating_add((*dst as u16 * (255 - pixel.alpha() as u16) / 255) as u8);
                }
            }
        }
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, w: usize, l: isize) -> isize {
    if msg == WM_CLOSE
        || (msg == WM_ACTIVATE && w & 0xffff == 0 && GetWindowLongPtrW(hwnd, GWLP_USERDATA) == 1)
    {
        PostMessageW(hwnd, WM_APP, 0, 0);
        return 0;
    }
    if msg == WM_DISPLAYCHANGE && GetWindowLongPtrW(hwnd, GWLP_USERDATA) == 1 {
        PostMessageW(hwnd, WM_APP, 0, 0);
    }
    DefWindowProcW(hwnd, msg, w, l)
}

pub(super) const PIN_CLASS: *const u16 = windows_sys::w!("Flick.Rust.Pinned");
pub(super) struct Popup(pub HWND);
impl raw_window_handle::HasDisplayHandle for Popup {
    fn display_handle(
        &self,
    ) -> Result<raw_window_handle::DisplayHandle<'_>, raw_window_handle::HandleError> {
        Ok(raw_window_handle::DisplayHandle::windows())
    }
}
impl raw_window_handle::HasWindowHandle for Popup {
    fn window_handle(
        &self,
    ) -> Result<raw_window_handle::WindowHandle<'_>, raw_window_handle::HandleError> {
        use raw_window_handle::{Win32WindowHandle, WindowHandle};
        let hwnd = std::num::NonZeroIsize::new(self.0 as isize)
            .ok_or(raw_window_handle::HandleError::Unavailable)?;
        // Popup owns this HWND on the current thread until Drop.
        Ok(unsafe { WindowHandle::borrow_raw(Win32WindowHandle::new(hwnd).into()) })
    }
}
impl Drop for Popup {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.0);
        }
    }
}
impl Popup {
    pub fn new(
        title: &str,
        [x, y, w, h]: [i32; 4],
        pin: bool,
        selection: bool,
    ) -> Result<Self, ()> {
        unsafe {
            let instance = GetModuleHandleW(null());
            let class = if pin {
                PIN_CLASS
            } else {
                windows_sys::w!("Flick.Rust.Snapshot")
            };
            RegisterClassW(&WNDCLASSW {
                style: CS_DBLCLKS,
                hInstance: instance,
                lpszClassName: class,
                lpfnWndProc: Some(wndproc),
                hCursor: LoadCursorW(null_mut(), if pin { IDC_SIZEALL } else { IDC_CROSS }),
                ..zeroed()
            });
            let caption: Vec<u16> = title.encode_utf16().chain([0]).collect();
            let hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_TOPMOST | if pin { WS_EX_LAYERED } else { 0 },
                class,
                caption.as_ptr(),
                WS_POPUP,
                x,
                y,
                w,
                h,
                null_mut(),
                null_mut(),
                instance,
                null(),
            );
            if hwnd.is_null() {
                return Err(());
            }
            if pin {
                SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA);
            }
            SetWindowPos(hwnd, HWND_TOPMOST, x, y, w, h, SWP_NOACTIVATE);
            ShowWindow(hwnd, if pin { SW_SHOWNOACTIVATE } else { SW_SHOW });
            if !pin {
                SetForegroundWindow(hwnd);
                SetFocus(hwnd);
            }
            if selection {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 1);
            }
            Ok(Self(hwnd))
        }
    }
    // Only this popup runs on the worker thread. Keep state out of the native
    // callback so nested message loops cannot alias a mutable Rust reference.
    pub fn next(&self) -> Option<MSG> {
        unsafe {
            let mut m: MSG = zeroed();
            while GetMessageW(&mut m, null_mut(), 0, 0) > 0 {
                if m.hwnd == self.0 {
                    match m.message {
                        WM_APP | WM_CLOSE => return None,
                        WM_KEYDOWN if m.wParam == VK_ESCAPE as usize => return None,
                        WM_KEYDOWN => {
                            TranslateMessage(&m);
                            return Some(m);
                        }
                        WM_PAINT | WM_CHAR | WM_MOUSEMOVE | WM_MOUSEWHEEL | WM_LBUTTONUP
                        | WM_LBUTTONDOWN | WM_LBUTTONDBLCLK | WM_RBUTTONDOWN | 0x02A3 | WM_SIZE
                        | WM_APP_UNLOCK => return Some(m),
                        _ => {}
                    }
                }
                TranslateMessage(&m);
                DispatchMessageW(&m);
            }
            None
        }
    }
}
pub(super) const WM_APP_UNLOCK: u32 = WM_APP + 7;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn area_reversed_and_clipped() {
        assert_eq!(
            area(POINT { x: 72, y: 55 }, POINT { x: -5, y: 30 }, 100, 50),
            [0, 30, 72, 20]
        );
        assert_eq!(
            area(POINT { x: 200, y: 31 }, POINT { x: 150, y: 34 }, 100, 50),
            [100, 31, 0, 3]
        );
    }
    #[test]
    fn crop_owns_only_selected_pixels() {
        let mut frame = Surface::new(2, 2).unwrap();
        frame.pixels()[12..].copy_from_slice(&[19, 20, 21, 0]);
        let output = frame.image([1, 1, 1, 1]);
        drop(frame);
        assert_eq!(output.as_raw(), &[21, 20, 19, 255]);
    }
}
