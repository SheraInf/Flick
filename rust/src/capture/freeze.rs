use super::{native::*, t, Host};
use std::ptr::null_mut;

// All positions refer to the original monitor's physical pixel grid, including
// stroke widths. The UI is drawn separately and never reaches the exporter.
#[derive(Clone, Copy, PartialEq)]
enum Tool {
    Pen,
    Marker,
    Arrow,
    Rect,
    Text,
    Blur,
    Eraser,
}
use Tool::*;
const TOOLS: [Tool; 7] = [Pen, Marker, Arrow, Rect, Text, Blur, Eraser];
const COLORS: [u32; 6] = [0x5858FF, 0x5AE6FF, ACCENT, 0xBADF50, WHITE, DARK];
const ICONS: [&str; 15] = [
    "grip-vertical",
    "pencil",
    "highlighter",
    "move-up-right",
    "square",
    "type",
    "eye-off",
    "eraser",
    "dot",
    "plus",
    "undo-2",
    "redo-2",
    "copy",
    "save",
    "x",
];
const RU: [&str; 15] = [
    "Переместить",
    "Карандаш  1",
    "Маркер  2",
    "Стрелка  3",
    "Прямоугольник  4",
    "Текст  5",
    "Размытие  6",
    "Ластик  7",
    "Сменить цвет",
    "Толщина линии",
    "Отмена  Ctrl+Z",
    "Повтор  Ctrl+Y",
    "Копировать  Ctrl+C",
    "Сохранить PNG  Ctrl+S",
    "Закрыть  Esc",
];
const EN: [&str; 15] = [
    "Move",
    "Pencil  1",
    "Marker  2",
    "Arrow  3",
    "Rectangle  4",
    "Text  5",
    "Blur  6",
    "Eraser  7",
    "Change color",
    "Line width",
    "Undo  Ctrl+Z",
    "Redo  Ctrl+Y",
    "Copy  Ctrl+C",
    "Save PNG  Ctrl+S",
    "Close  Esc",
];

struct Mark {
    tool: Tool,
    color: u32,
    size: i32,
    points: Vec<POINT>,
    text: String,
}
fn distance(p: POINT, a: POINT, b: POINT) -> f32 {
    let (dx, dy) = ((b.x - a.x) as f32, (b.y - a.y) as f32);
    let (x, y) = ((p.x - a.x) as f32, (p.y - a.y) as f32);
    let t = ((x * dx + y * dy) / (dx * dx + dy * dy).max(1.)).clamp(0., 1.);
    (x - dx * t).hypot(y - dy * t)
}
fn blur(buffer: &mut Surface, [x, y, w, h]: [i32; 4]) {
    if w < 1 || h < 1 {
        return;
    }
    let stride = buffer.w;
    let data = buffer.pixels();
    let (cols, rows) = ((w / 28).max(1), (h / 28).max(1));
    // Average complete blocks. Do not preserve an editable source layer in PNG.
    for row in 0..rows {
        for col in 0..cols {
            let (l, r) = (x + w * col / cols, x + w * (col + 1) / cols);
            let (top, bottom) = (y + h * row / rows, y + h * (row + 1) / rows);
            let count = ((r - l) * (bottom - top)) as u32;
            let mut sum = [0u32; 3];
            for j in top..bottom {
                let range = ((j * stride + l) * 4) as usize..((j * stride + r) * 4) as usize;
                for pixel in data[range].chunks_exact(4) {
                    for k in 0..3 {
                        sum[k] += pixel[k] as u32;
                    }
                }
            }
            let [b, g, rgb] = sum.map(|n| (n / count) as u8);
            for j in top..bottom {
                let range = ((j * stride + l) * 4) as usize..((j * stride + r) * 4) as usize;
                for pixel in data[range].chunks_exact_mut(4) {
                    pixel.copy_from_slice(&[b, g, rgb, 255]);
                }
            }
        }
    }
}
impl Mark {
    fn line(&self) -> Vec<POINT> {
        let a = self.points[0];
        let b = *self.points.last().unwrap();
        match self.tool {
            Rect => vec![a, POINT { x: b.x, y: a.y }, b, POINT { x: a.x, y: b.y }, a],
            Arrow => {
                let (x, y) = ((b.x - a.x) as f32, (b.y - a.y) as f32);
                let ratio = ((self.size * 4).max(14) as f32 / x.hypot(y).max(1.)).min(0.45);
                let wing = |sign: f32| POINT {
                    x: b.x - ((x + sign * y) * ratio) as i32,
                    y: b.y - ((y - sign * x) * ratio) as i32,
                };
                vec![a, b, wing(0.55), b, wing(-0.55)]
            }
            _ => self.points.clone(),
        }
    }
    fn hit(&self, p: POINT, w: i32, h: i32) -> bool {
        let a = self.points[0];
        let b = *self.points.last().unwrap();
        match self.tool {
            Blur => {
                let [x, y, w, h] = area(a, b, w, h);
                (x..x + w).contains(&p.x) && (y..y + h).contains(&p.y)
            }
            Text => {
                let len = self
                    .text
                    .lines()
                    .map(|l| l.chars().count())
                    .max()
                    .unwrap_or(0) as i32;
                (a.x..a.x + len * self.size * 3 / 4).contains(&p.x)
                    && (a.y..a.y + self.text.lines().count() as i32 * self.size * 4 / 3)
                        .contains(&p.y)
            }
            _ => self
                .line()
                .windows(2)
                .any(|s| distance(p, s[0], s[1]) <= self.size as f32 * 0.5 + 5.),
        }
    }
    fn draw(&self, dest: &mut Surface, temp: &Surface, preview: bool) {
        unsafe {
            let a = self.points[0];
            match self.tool {
                Text => {
                    dest.text(
                        a.x,
                        a.y,
                        self.size,
                        self.color,
                        &if preview {
                            format!("{}│", self.text)
                        } else {
                            self.text.clone()
                        },
                    );
                }
                Blur => {
                    let bounds = area(a, *self.points.last().unwrap(), dest.w, dest.h);
                    if preview {
                        dest.panel(bounds, 0, DARK, ACCENT);
                    } else {
                        blur(dest, bounds);
                    }
                }
                _ => {
                    let points = self.line();
                    let target = if self.tool == Marker {
                        temp.copy(dest);
                        temp.dc
                    } else {
                        dest.dc
                    };
                    let pen = CreatePen(PS_SOLID, self.size, self.color);
                    let old = SelectObject(target, pen);
                    Polyline(target, points.as_ptr(), points.len() as i32);
                    SelectObject(target, old);
                    DeleteObject(pen);
                    if self.tool == Marker {
                        AlphaBlend(
                            dest.dc,
                            0,
                            0,
                            dest.w,
                            dest.h,
                            temp.dc,
                            0,
                            0,
                            dest.w,
                            dest.h,
                            BLENDFUNCTION {
                                BlendOp: 0,
                                BlendFlags: 0,
                                SourceConstantAlpha: 108,
                                AlphaFormat: 0,
                            },
                        );
                    }
                }
            }
        }
    }
}

// An inverse edit owns removed strokes. Undo/redo do not duplicate the screen.
enum Edit {
    Insert(usize, Mark),
    Remove(usize),
}
#[derive(Default)]
struct History {
    marks: Vec<Mark>,
    undo: Vec<Edit>,
    redo: Vec<Edit>,
    dirty: bool,
}
impl History {
    fn apply(&mut self, edit: Edit) -> Edit {
        self.dirty = true;
        match edit {
            Edit::Insert(i, mark) => {
                self.marks.insert(i, mark);
                Edit::Remove(i)
            }
            Edit::Remove(i) => Edit::Insert(i, self.marks.remove(i)),
        }
    }
    fn record(&mut self, edit: Edit) {
        let inverse = self.apply(edit);
        self.undo.push(inverse);
        self.redo.clear();
    }
    fn travel(&mut self, forward: bool) {
        if let Some(change) = if forward {
            self.redo.pop()
        } else {
            self.undo.pop()
        } {
            let inverse = self.apply(change);
            if forward {
                self.undo.push(inverse);
            } else {
                self.redo.push(inverse);
            }
        }
    }
    fn commit(&mut self, pending: &mut Option<Mark>) {
        if let Some(mark) = pending.take() {
            if mark.tool != Text || !mark.text.trim().is_empty() {
                self.record(Edit::Insert(self.marks.len(), mark));
            }
        }
    }
    fn erase(&mut self, p: POINT, w: i32, h: i32) {
        if let Some(i) = self.marks.iter().rposition(|m| m.hit(p, w, h)) {
            self.record(Edit::Remove(i));
        }
    }
}
fn update(pending: &mut Option<Mark>, p: POINT) {
    if let Some(m) = pending {
        match m.tool {
            Pen | Marker => m.points.push(p),
            Text => {}
            _ => m.points[1] = p,
        }
    }
}
pub(super) fn run(host: &Host) -> Result<(), ()> {
    unsafe {
        let c = cursor();
        let monitor = monitor(c);
        let (w, h) = (monitor.right - monitor.left, monitor.bottom - monitor.top);
        let bounds = [monitor.left, monitor.top, w, h];
        let scale = dpi(c);
        let px = |n: i32| (scale * n as f32).round() as i32;
        let original = Surface::grab(bounds)?;
        let mut base = Surface::new(w, h)?;
        let mut canvas = Surface::new(w, h)?;
        let scratch = Surface::new(w, h)?;
        let popup = Popup::new(t(host.en, "Заморозка", "Freeze"), bounds, false, false)?;
        let cell = px(34).min((w - 12) / 15).max(12);
        let (bar_w, bar_h) = (15 * cell + 8, cell + 8);
        let (mut x, mut y) = ((w - bar_w) / 2, px(16));
        let mut tool = Pen;
        let mut color = 0;
        let mut thickness = 4;
        let mut history = History {
            dirty: true,
            ..History::default()
        };
        let mut pending: Option<Mark> = None;
        let mut grip: Option<POINT> = None;
        let mut drawing = false;
        let mut export = None;
        loop {
            if history.dirty {
                base.copy(&original);
                for m in &history.marks {
                    m.draw(&mut base, &scratch, false);
                }
                history.dirty = false;
            }
            if let Some(file) = export.take() {
                host.export(&popup, base.image([0, 0, w, h]), file);
            }
            canvas.copy(&base);
            if let Some(m) = &pending {
                m.draw(&mut canvas, &scratch, true);
            }
            let hit = |p: POINT| {
                if (x..x + bar_w).contains(&p.x) && (y..y + bar_h).contains(&p.y) {
                    Some(((p.x - x - 4) / cell).clamp(0, 14) as usize)
                } else {
                    None
                }
            };
            let hover = hit(local(popup.0));
            let cursor_icon = LoadCursorW(
                null_mut(),
                if hover.is_some() {
                    IDC_ARROW
                } else if tool == Text {
                    IDC_IBEAM
                } else {
                    IDC_CROSS
                },
            );
            SetCursor(cursor_icon);
            canvas.panel([x, y, bar_w, bar_h], px(13), DARK, 0x403939);
            for (i, name) in ICONS.iter().enumerate() {
                let bx = x + 4 + i as i32 * cell;
                let by = y + 4;
                let active = i > 0 && TOOLS.get(i - 1) == Some(&tool);
                let disabled =
                    i == 10 && history.undo.is_empty() || i == 11 && history.redo.is_empty();
                if hover == Some(i) || active {
                    canvas.panel(
                        [bx, by, cell, cell],
                        px(8),
                        0x342C2A,
                        if active { ACCENT } else { 0x342C2A },
                    );
                }
                let ink = if active {
                    ACCENT
                } else if disabled {
                    0x595858
                } else {
                    WHITE
                };
                match i {
                    8 => canvas.panel(
                        [bx + cell / 4, by + cell / 4, cell / 2, cell / 2],
                        cell / 4,
                        COLORS[color],
                        0x969696,
                    ),
                    9 => canvas.text(
                        bx + cell / 3,
                        by + cell / 4,
                        cell * 2 / 5,
                        ink,
                        &thickness.to_string(),
                    ),
                    _ => canvas.icon(name, bx, by, cell, ink),
                }
            }
            if let Some(i) = hover.filter(|_| grip.is_none() && !drawing) {
                let label = if host.en { EN[i] } else { RU[i] };
                let width = px(16 + label.chars().count() as i32 * 8);
                let bx = (x + i as i32 * cell).min(w - width);
                let by = if y + bar_h + cell + 8 < h {
                    y + bar_h + 4
                } else {
                    y - cell - 4
                };
                canvas.panel([bx, by, width, cell], px(8), DARK, 0x343434);
                canvas.text(bx + px(8), by + cell / 4, px(13), WHITE, label);
            }
            canvas.present(popup.0);
            // The pointer itself is managed by Windows. Repaint an idle
            // canvas only when moving into or out of a toolbar button.
            let msg = loop {
                let Some(msg) = popup.next() else {
                    return Ok(());
                };
                if msg.message != WM_MOUSEMOVE
                    || drawing
                    || grip.is_some()
                    || hit(super::select::pointer(&msg, popup.0)) != hover
                {
                    break msg;
                }
                SetCursor(cursor_icon);
            };
            let p = super::select::pointer(&msg, popup.0);
            let editing = pending.as_ref().is_some_and(|m| m.tool == Text);
            let mut action = None;
            match msg.message {
                WM_KEYDOWN if editing => {
                    let key = msg.wParam as u16;
                    if ctrl() && matches!(key, VK_C | VK_S) {
                        history.commit(&mut pending);
                        export = Some(key == VK_S);
                    } else if key == VK_RETURN && GetKeyState(VK_SHIFT as i32) >= 0 {
                        history.commit(&mut pending);
                    }
                }
                WM_CHAR if editing => {
                    let text = &mut pending.as_mut().unwrap().text;
                    match char::from_u32(msg.wParam as u32) {
                        Some('\u{8}') => {
                            text.pop();
                        }
                        Some('\r') => text.push('\n'),
                        Some(c) if !c.is_control() => text.push(c),
                        _ => {}
                    }
                }
                WM_KEYDOWN if !drawing => {
                    let key = msg.wParam as u16;
                    action = if ctrl() {
                        match key {
                            VK_Z if GetKeyState(VK_SHIFT as i32) < 0 => Some(11),
                            VK_Z => Some(10),
                            VK_Y => Some(11),
                            VK_C => Some(12),
                            VK_S => Some(13),
                            _ => None,
                        }
                    } else if (VK_1..=VK_7).contains(&key) {
                        Some((key - VK_1 + 1) as usize)
                    } else {
                        None
                    };
                }
                WM_MOUSEWHEEL => {
                    thickness =
                        (thickness + ((msg.wParam >> 16) as i16).signum() as i32).clamp(1, 16)
                }
                WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                    history.commit(&mut pending);
                    if let Some(i) = hit(p) {
                        if i == 0 {
                            grip = Some(POINT {
                                x: p.x - x,
                                y: p.y - y,
                            });
                            SetCapture(popup.0);
                        } else {
                            action = Some(i);
                        }
                    } else if !editing {
                        if tool != Text {
                            drawing = true;
                            SetCapture(popup.0);
                        }
                        if tool == Eraser {
                            history.erase(p, w, h);
                        } else {
                            let size = px(match tool {
                                Marker => 5 * thickness,
                                Text => 18 + thickness * 2,
                                _ => thickness,
                            });
                            pending = Some(Mark {
                                tool,
                                color: COLORS[color],
                                size,
                                points: vec![p, p],
                                text: String::new(),
                            });
                        }
                    }
                }
                WM_MOUSEMOVE => {
                    if let Some(offset) = grip {
                        x = (p.x - offset.x).clamp(0, (w - bar_w).max(0));
                        y = (p.y - offset.y).clamp(0, (h - bar_h).max(0));
                    } else if drawing {
                        if tool == Eraser {
                            history.erase(p, w, h);
                        } else {
                            update(&mut pending, p);
                        }
                    }
                }
                WM_LBUTTONUP => {
                    ReleaseCapture();
                    grip = None;
                    if drawing {
                        update(&mut pending, p);
                        history.commit(&mut pending);
                        drawing = false;
                    }
                }
                _ => {}
            }
            match action {
                Some(i @ 1..=7) => tool = TOOLS[i - 1],
                Some(8) => color = (color + 1) % COLORS.len(),
                Some(9) => thickness = thickness % 16 + 1,
                Some(10) => history.travel(false),
                Some(11) => history.travel(true),
                Some(12) => export = Some(false),
                Some(13) => export = Some(true),
                Some(14) => break,
                _ => {}
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn blur_averages_full_region() {
        let mut frame = Surface::new(3, 1).unwrap();
        frame
            .pixels()
            .copy_from_slice(&[10, 20, 30, 255, 40, 50, 60, 255, 1, 2, 3, 255]);
        blur(&mut frame, [0, 0, 2, 1]);
        assert_eq!(
            frame.pixels(),
            [25, 35, 45, 255, 25, 35, 45, 255, 1, 2, 3, 255]
        );
    }
    #[test]
    fn erase_undo_redo() {
        let mut history = History::default();
        let p = POINT { x: 1, y: 1 };
        history.record(Edit::Insert(
            0,
            Mark {
                tool: Pen,
                color: WHITE,
                size: 3,
                points: vec![p, p],
                text: String::new(),
            },
        ));
        history.erase(p, 10, 10);
        assert!(history.marks.is_empty());
        history.travel(false);
        assert_eq!(history.marks.len(), 1);
        history.travel(true);
        assert!(history.marks.is_empty());
    }
}
