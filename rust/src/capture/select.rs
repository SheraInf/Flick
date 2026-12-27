use super::{native::*, palette::formats, t};
use image::RgbaImage;

pub(super) enum Choice {
    Color([String; 3], usize),
    Area(RgbaImage, [i32; 4]),
}

fn sample(src: &Surface, p: POINT) -> [u8; 3] {
    let pixel = unsafe { GetPixel(src.dc, p.x.clamp(0, src.w - 1), p.y.clamp(0, src.h - 1)) };
    let [r, g, b, _] = pixel.to_le_bytes();
    [r, g, b]
}

pub(super) fn pick(color: bool, en: bool) -> Result<Option<Choice>, ()> {
    unsafe {
        let [x, y, w, h] = [
            SM_XVIRTUALSCREEN,
            SM_YVIRTUALSCREEN,
            SM_CXVIRTUALSCREEN,
            SM_CYVIRTUALSCREEN,
        ]
        .map(|code| GetSystemMetrics(code));
        let mut original = Surface::grab([x, y, w, h])?;
        let canvas = Surface::new(w, h)?;
        let title = if color {
            t(en, "Пипетка", "Color picker")
        } else {
            t(en, "Выделение", "Select area")
        };
        let window = Popup::new(title, [x, y, w, h], false, true)?;
        let mut anchor = None;
        let mut format = 0;
        let mut point = local(window.0);
        loop {
            let absolute = POINT {
                x: x + point.x,
                y: y + point.y,
            };
            let screen = monitor(absolute);
            let scale = dpi(absolute);
            let px = |n: i32| (n as f32 * scale).round() as i32;
            let width = px(if color { 214 } else { 255 });
            let height = px(if color { 302 } else { 40 });
            let mut hx = point.x + px(22);
            let mut hy = point.y + px(22);
            if hx + width > screen.right - x {
                hx = point.x - px(22) - width;
            }
            if hy + height > screen.bottom - y {
                hy = point.y - px(22) - height;
            }
            hx = hx.max(screen.left - x);
            hy = hy.max(screen.top - y);
            if color {
                canvas.copy(&original);
                canvas.panel([hx, hy, width, height], px(12), DARK, 0x343434);
                let step = px(16);
                let start = hx + (width - step * 11) / 2;
                for row in 0..11 {
                    for col in 0..11 {
                        let [r, g, b] = sample(
                            &original,
                            POINT {
                                x: point.x + col - 5,
                                y: point.y + row - 5,
                            },
                        );
                        canvas.panel(
                            [
                                start + step * col,
                                hy + px(12) + step * row,
                                step + 1,
                                step + 1,
                            ],
                            0,
                            u32::from_le_bytes([r, g, b, 0]),
                            if row == 5 && col == 5 {
                                WHITE
                            } else {
                                0x373737
                            },
                        );
                    }
                }
                for (i, value) in formats(sample(&original, point)).iter().enumerate() {
                    let color = if format == i { ACCENT } else { WHITE };
                    canvas.text(
                        hx + px(16),
                        hy + px(198 + i as i32 * 23),
                        px(14),
                        color,
                        value,
                    );
                }
                canvas.text(
                    hx + px(16),
                    hy + px(274),
                    px(12),
                    0x989292,
                    t(en, "Tab  формат    Esc  выход", "Tab  format    Esc  exit"),
                );
            } else {
                PatBlt(canvas.dc, 0, 0, w, h, BLACKNESS);
                AlphaBlend(
                    canvas.dc,
                    0,
                    0,
                    w,
                    h,
                    original.dc,
                    0,
                    0,
                    w,
                    h,
                    BLENDFUNCTION {
                        BlendOp: 0,
                        BlendFlags: 0,
                        SourceConstantAlpha: 154,
                        AlphaFormat: 0,
                    },
                );
                let label = if let Some(a) = anchor {
                    let [left, top, rw, rh] = area(a, point, w, h);
                    canvas.panel([left - 2, top - 2, rw + 4, rh + 4], 0, ACCENT, ACCENT);
                    BitBlt(
                        canvas.dc,
                        left,
                        top,
                        rw,
                        rh,
                        original.dc,
                        left,
                        top,
                        SRCCOPY,
                    );
                    format!("{rw} × {rh} px")
                } else {
                    t(
                        en,
                        "Выделите область    ·    Esc  отмена",
                        "Drag to select    ·    Esc  cancel",
                    )
                    .into()
                };
                canvas.panel([hx, hy, width, height], px(10), DARK, 0x343434);
                canvas.text(hx + px(12), hy + px(11), px(13), WHITE, &label);
            }
            canvas.present(window.0);
            let Some(message) = window.next() else {
                return Ok(None);
            };
            point = pointer(&message, window.0);
            match message.message {
                WM_RBUTTONDOWN => return Ok(None),
                WM_KEYDOWN if color => {
                    match message.wParam as u16 {
                        VK_TAB => format = (format + 1) % 3,
                        VK_RETURN => {
                            return Ok(Some(Choice::Color(
                                formats(sample(&original, point)),
                                format,
                            )))
                        }
                        VK_LEFT => point.x -= 1,
                        VK_RIGHT => point.x += 1,
                        VK_UP => point.y -= 1,
                        VK_DOWN => point.y += 1,
                        _ => continue,
                    }
                    SetCursorPos(point.x + x, point.y + y);
                    point = local(window.0);
                }
                WM_LBUTTONDOWN | WM_LBUTTONDBLCLK if color => {
                    return Ok(Some(Choice::Color(
                        formats(sample(&original, point)),
                        format,
                    )))
                }
                WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                    anchor = Some(point);
                    SetCapture(window.0);
                }
                WM_LBUTTONUP if anchor.is_some() => {
                    ReleaseCapture();
                    let r = area(anchor.unwrap(), point, w, h);
                    let [left, top, rw, rh] = r;
                    if rw < 1 || rh < 1 {
                        return Ok(None);
                    }
                    return Ok(Some(Choice::Area(
                        original.image(r),
                        [x + left, y + top, rw, rh],
                    )));
                }
                _ => {}
            }
        }
    }
}

pub(super) fn pointer(msg: &MSG, hwnd: windows_sys::Win32::Foundation::HWND) -> POINT {
    match msg.message {
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK | WM_LBUTTONUP | WM_MOUSEMOVE => POINT {
            x: msg.lParam as i16 as i32,
            y: (msg.lParam >> 16) as i16 as i32,
        },
        _ => local(hwnd),
    }
}
