use super::*;
use std::time::{Duration, Instant};

pub(super) fn cursor() -> Option<POINT> {
    let mut p = POINT { x: 0, y: 0 };
    unsafe { (GetCursorPos(&mut p) != 0).then_some(p) }
}

pub(super) fn dpi(p: POINT) -> f32 {
    let mut x = 96;
    let mut y = 96;
    unsafe {
        if GetDpiForMonitor(
            MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST),
            MDT_EFFECTIVE_DPI,
            &mut x,
            &mut y,
        ) == 0
        {
            return x as f32 / 96.0;
        }
    }
    1.0
}

fn animations_enabled() -> bool {
    let mut on = 1_i32;
    unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            (&mut on as *mut i32).cast(),
            0,
        );
    }
    on != 0
}

struct Placement {
    origin: POINT,
    center: POINT,
    side: i32,
    dead: f32,
}

impl Placement {
    fn new(origin: POINT, work: RECT, requested: i32, threshold: u32) -> Self {
        let side = requested
            .min(work.right - work.left)
            .min(work.bottom - work.top)
            & !1;
        let radius = side / 2;
        let center = POINT {
            x: origin.x.clamp(work.left + radius, work.right - radius),
            y: origin.y.clamp(work.top + radius, work.bottom - radius),
        };
        Self {
            origin,
            center,
            side,
            dead: threshold as f32 * side as f32 / 360.0,
        }
    }

    fn hit(&self, p: POINT, count: usize, click: bool) -> Option<usize> {
        // Clamping near screen edges moves the wheel, never the starting
        // point. Letting go without leaving the start zone always cancels.
        if !click {
            let dx = (p.x - self.origin.x) as f32;
            let dy = (p.y - self.origin.y) as f32;
            if dx * dx + dy * dy <= self.dead * self.dead {
                return None;
            }
        }
        let dx = (p.x - self.center.x) as f32;
        let dy = (p.y - self.center.y) as f32;
        let outer = 168.0 * self.side as f32 / 360.0;
        if click && dx * dx + dy * dy > outer * outer {
            return None;
        }
        wheel::hit(dx, dy, count, self.dead)
    }
}

// A top-down DIB survives for the duration of the gesture, including
// dismissal. Idle time needs neither a drawing surface nor a render timer.
struct Surface {
    dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    bits: *mut u8,
    side: i32,
}

impl Surface {
    fn new(side: i32) -> Option<Self> {
        unsafe {
            let mut info: BITMAPINFO = zeroed();
            info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
            info.bmiHeader.biWidth = side;
            info.bmiHeader.biHeight = -side;
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            info.bmiHeader.biCompression = BI_RGB;
            let mut bits = null_mut();
            let dc = CreateCompatibleDC(null_mut());
            if dc.is_null() {
                return None;
            }
            let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if bitmap.is_null() {
                DeleteDC(dc);
                return None;
            }
            let previous = SelectObject(dc, bitmap);
            if previous.is_null() || bits.is_null() {
                DeleteDC(dc);
                DeleteObject(bitmap);
                return None;
            }
            Some(Self {
                dc,
                bitmap,
                previous,
                bits: bits.cast(),
                side,
            })
        }
    }

    fn upload(&mut self, pixels: &[u8]) -> bool {
        if pixels.len() != 4 * self.side as usize * self.side as usize {
            return false;
        }
        unsafe {
            std::ptr::copy_nonoverlapping(pixels.as_ptr(), self.bits, pixels.len());
        }
        true
    }

    fn composite(&self, hwnd: HWND, center: POINT, alpha: u8) -> bool {
        let dst = POINT {
            x: center.x - self.side / 2,
            y: center.y - self.side / 2,
        };
        let src = POINT { x: 0, y: 0 };
        let size = SIZE {
            cx: self.side,
            cy: self.side,
        };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: alpha,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        unsafe {
            UpdateLayeredWindow(
                hwnd,
                null_mut(),
                &dst,
                &size,
                self.dc,
                &src,
                0,
                &blend,
                ULW_ALPHA,
            ) != 0
        }
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.previous);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}

pub(super) struct Overlay {
    pub target: isize,
    pub hold: Option<Chord>,
    ids: Vec<String>,
    placement: Placement,
    last: POINT,
    selected: Option<usize>,
    surface: Surface,
    start: Instant,
    change: Instant,
    closing: Option<Instant>,
    speed: f32,
    settled: bool,
}

impl Overlay {
    pub fn new(
        settings: &Settings,
        target: isize,
        ids: Vec<String>,
        hold: Option<Chord>,
        p: POINT,
    ) -> Option<Self> {
        let mut info: MONITORINFO = unsafe { zeroed() };
        info.cbSize = size_of::<MONITORINFO>() as u32;
        unsafe {
            if GetMonitorInfoW(MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST), &mut info) == 0 {
                return None;
            }
        }
        let work = info.rcWork;
        if work.right <= work.left || work.bottom <= work.top || ids.is_empty() {
            return None;
        }
        let side = (settings.size.clamp(180, 600) as f32 * 1.125 * dpi(p)).round() as i32;
        let placement = Placement::new(p, work, side, settings.threshold);
        let surface = Surface::new(placement.side)?;
        let speed = if settings.motion && animations_enabled() {
            settings.speed.clamp(0.25, 4.0)
        } else {
            0.0
        };
        let start = Instant::now();
        Some(Self {
            target,
            ids,
            hold,
            placement,
            last: p,
            selected: None,
            surface,
            start,
            change: start,
            closing: None,
            speed,
            settled: false,
        })
    }

    pub fn expired(&self) -> bool {
        self.start.elapsed() >= Duration::from_secs(30)
    }
    pub fn closing(&self) -> bool {
        self.closing.is_some()
    }
    pub fn cancel(&mut self) {
        self.closing = Some(Instant::now());
    }

    fn select(&mut self, next: Option<usize>) {
        if next != self.selected {
            self.selected = next;
            self.change = Instant::now();
            self.settled = false;
        }
    }

    pub fn move_to(&mut self, p: POINT, click: bool) {
        if click || self.last.x != p.x || self.last.y != p.y {
            self.last = p;
            self.select(self.placement.hit(p, self.ids.len(), click));
        }
    }

    pub fn navigate(&mut self, vk: u32) {
        let n = self.ids.len();
        let i = match vk {
            37 | 38 => (self.selected.unwrap_or(0) + n - 1) % n,
            39 | 40 => self.selected.map_or(0, |i| (i + 1) % n),
            49..=57 => (vk - 49) as usize,
            97..=105 => (vk - 97) as usize,
            _ => return,
        };
        if i < n {
            self.select(Some(i));
        }
    }

    pub fn action(&self) -> Option<String> {
        self.selected.map(|i| self.ids[i].clone())
    }

    fn progress(&self, since: Instant, seconds: f32) -> f32 {
        if self.speed == 0.0 {
            return 1.0;
        }
        (since.elapsed().as_secs_f32() * self.speed / seconds).min(1.0)
    }

    pub fn frame(&mut self, hwnd: HWND, settings: &Settings) -> bool {
        if let Some(since) = self.closing {
            let alpha = ((1.0 - self.progress(since, 0.110)) * 255.0) as u8;
            return alpha > 0 && self.surface.composite(hwnd, self.placement.center, alpha);
        }
        if self.settled {
            return true;
        }
        let open = self.progress(self.start, 0.162).max(0.12);
        let hover = if self.selected.is_some() {
            self.progress(self.change, 0.095)
        } else {
            1.0
        };
        let pixels = wheel::render(
            settings,
            &self.ids,
            self.placement.side as u32,
            self.selected,
            open,
            hover,
        );
        self.settled = open == 1.0 && hover == 1.0;
        self.surface.upload(&pixels) && self.surface.composite(hwnd, self.placement.center, 255)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn negative_monitor_corner_and_clicks() {
        let p = POINT { x: -1919, y: 1 };
        let work = RECT {
            left: -1920,
            top: 0,
            right: 0,
            bottom: 1040,
        };
        let place = Placement::new(p, work, 360, 52);
        assert_eq!((place.center.x, place.center.y), (-1740, 180));
        assert_eq!(place.hit(POINT { x: -1905, y: 20 }, 8, false), None);
        assert_eq!(place.hit(POINT { x: -1740, y: 60 }, 8, true), Some(0));
        assert_eq!(place.hit(POINT { x: -1400, y: 180 }, 8, true), None);
        assert_eq!(place.hit(POINT { x: -1400, y: 180 }, 8, false), Some(2));
    }

    #[test]
    fn scaled_wheel_fits_small_work_area() {
        let p = POINT { x: 1070, y: -120 };
        let work = RECT {
            left: 800,
            top: -300,
            right: 1280,
            bottom: 0,
        };
        let place = Placement::new(p, work, 540, 60);
        assert_eq!(place.side, 300);
        assert_eq!(place.dead, 50.0);
    }
}
