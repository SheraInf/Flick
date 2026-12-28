use crate::Settings;
use std::{collections::HashMap, f32::consts::TAU, sync::OnceLock};
use svgtypes::{SimplePathSegment::*, SimplifyingPathParser};
use tiny_skia::*;

pub fn hit(dx: f32, dy: f32, count: usize, dead: f32) -> Option<usize> {
    if count == 0 || dx * dx + dy * dy <= dead * dead {
        return None;
    }
    Some(((dx.atan2(-dy) / TAU + 1.) * count as f32 + 0.5).floor() as usize % count)
}
type Rgba = [u8; 4];
fn paint([r, g, b, a]: Rgba) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color_rgba8(r, g, b, a);
    p
}
fn paths() -> &'static HashMap<String, Path> {
    static CACHE: OnceLock<HashMap<String, Path>> = OnceLock::new();
    CACHE.get_or_init(|| {
        let mut svg: HashMap<String, String> =
            serde_json::from_str(include_str!("../../src/Assets/icons.json")).unwrap();
        svg.insert(
            "F".into(),
            "M2 3H23L18.5 7.5H9L10 10.5H17L12.5 15H11L8 22Z".into(),
        );
        svg.into_iter()
            .filter_map(|(name, d)| {
                let mut b = PathBuilder::new();
                for cmd in SimplifyingPathParser::from(d.as_str()).flatten() {
                    match cmd {
                        MoveTo { x, y } => b.move_to(x as _, y as _),
                        LineTo { x, y } => b.line_to(x as _, y as _),
                        CurveTo {
                            x1,
                            y1,
                            x2,
                            y2,
                            x,
                            y,
                        } => b.cubic_to(x1 as _, y1 as _, x2 as _, y2 as _, x as _, y as _),
                        Quadratic { x1, y1, x, y } => b.quad_to(x1 as _, y1 as _, x as _, y as _),
                        ClosePath => b.close(),
                    }
                }
                Some((name, b.finish()?))
            })
            .collect()
    })
}
pub fn names() -> Vec<&'static str> {
    let mut v = paths().keys().map(String::as_str).collect::<Vec<_>>();
    v.sort_unstable();
    v
}
pub fn draw_icon(p: &mut Pixmap, name: &str, cx: f32, cy: f32, size: f32, color: Rgba) {
    let path = paths().get(name).unwrap_or(&paths()["workflow"]);
    let tr = Transform::from_row(
        size / 24.,
        0.,
        0.,
        size / 24.,
        cx - size / 2.,
        cy - size / 2.,
    );
    if name == "F" {
        p.fill_path(path, &paint(color), FillRule::Winding, tr, None)
    } else {
        p.stroke_path(
            path,
            &paint(color),
            &Stroke {
                width: 1.85,
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                ..Default::default()
            },
            tr,
            None,
        )
    }
}
pub fn ui_icon(ui: &egui::Ui, name: &str, rect: egui::Rect, color: egui::Color32) {
    let key = egui::Id::new(("lucide", name));
    let handle = ui
        .ctx()
        .data(|d| d.get_temp::<egui::TextureHandle>(key))
        .unwrap_or_else(|| {
            let mut p = Pixmap::new(72, 72).unwrap();
            draw_icon(&mut p, name, 36., 36., 68., [255; 4]);
            let h = ui.ctx().load_texture(
                name,
                egui::ColorImage::from_rgba_premultiplied([72; 2], p.data()),
                egui::TextureOptions::LINEAR,
            );
            ui.ctx().data_mut(|d| d.insert_temp(key, h.clone()));
            h
        });
    ui.painter().image(
        handle.id(),
        rect,
        egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
        color,
    );
}
pub fn icon(ui: &mut egui::Ui, name: &str, size: f32, color: egui::Color32) -> egui::Response {
    let (rect, r) = ui.allocate_exact_size(egui::Vec2::splat(size), egui::Sense::hover());
    ui_icon(ui, name, rect, color);
    r
}
pub fn font_file(bold: bool) -> Vec<u8> {
    let dir = std::path::PathBuf::from(
        std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into()),
    )
    .join("Fonts");
    std::fs::read(dir.join(if bold { "seguisb.ttf" } else { "segoeui.ttf" }))
        .or_else(|_| std::fs::read(dir.join("arial.ttf")))
        .unwrap_or_default()
}
pub fn warm() {
    let _ = paths();
    let _ = font();
}
fn font() -> Option<&'static fontdue::Font> {
    static FONT: OnceLock<Option<fontdue::Font>> = OnceLock::new();
    FONT.get_or_init(|| fontdue::Font::from_bytes(font_file(true), Default::default()).ok())
        .as_ref()
}
type Glyphs = HashMap<(char, u16), (fontdue::Metrics, Vec<u8>)>;
thread_local! {static GLYPHS:std::cell::RefCell<Glyphs>=std::cell::RefCell::new(HashMap::new());}
fn label(p: &mut Pixmap, text: &str, x: f32, y: f32, size: f32, max: f32, color: Rgba) {
    let Some(f) = font() else { return };
    let mut s = text.chars().take(24).collect::<String>();
    let width = |text: &str| {
        text.chars()
            .map(|c| f.metrics(c, size).advance_width)
            .sum::<f32>()
    };
    if width(&s) > max {
        while !s.is_empty() && width(&s) + size > max {
            s.pop();
        }
        s.push('…');
    }
    let mut left = x - width(&s) / 2.;
    let side = p.width() as i32;
    let base = (y + size * 0.34).round() as i32;
    GLYPHS.with_borrow_mut(|cache| {
        if cache.len() > 1800 {
            cache.clear()
        }
        for ch in s.chars() {
            let px = size.round() as u16;
            let (m, data) = cache
                .entry((ch, px))
                .or_insert_with(|| f.rasterize(ch, px as f32));
            for (i, &alpha) in data.iter().enumerate().filter(|(_, a)| **a > 0) {
                let xx = left.round() as i32 + m.xmin + (i % m.width) as i32;
                let yy = base - m.ymin - m.height as i32 + (i / m.width) as i32;
                if !(0..side).contains(&xx) || !(0..side).contains(&yy) {
                    continue;
                }
                let k = ((yy * side + xx) * 4) as usize;
                let a = alpha as u32 * color[3] as u32 / 255;
                for (i, d) in p.data_mut()[k..k + 4].iter_mut().enumerate() {
                    let src = if i == 3 { 255 } else { color[i] as u32 };
                    *d = ((src * a + *d as u32 * (255 - a)) / 255) as u8;
                }
            }
            left += m.advance_width;
        }
    });
}
fn sector(angle: f32, half: f32, offset: f32) -> Path {
    let mut b = PathBuilder::new();
    let pt = |r: f32, a: f32| {
        (
            180. + angle.sin() * offset + r * a.sin(),
            180. - angle.cos() * offset - r * a.cos(),
        )
    };
    let a = angle - half;
    let z = angle + half;

    let (x, y) = pt(154., a + 0.011);
    b.move_to(x, y);
    let arc = |b: &mut PathBuilder, r: f32, start: f32, end: f32, corner: f32| {
        let (x, y) = pt(r, start);
        let (xx, yy) = pt(r, start + corner);
        b.quad_to(x, y, xx, yy);
        let delta = (end - start - 2. * corner) / 32.;
        for i in 1..=32 {
            let (x, y) = pt(r, start + corner + delta * i as f32);
            b.line_to(x, y)
        }
    };
    arc(&mut b, 160., a + 0.011, z - 0.011, 0.041);
    let (x, y) = pt(160., z - 0.011);
    let (xx, yy) = pt(154., z - 0.011);
    b.quad_to(x, y, xx, yy);
    let (x, y) = pt(64., z - 0.028);
    b.line_to(x, y);
    arc(&mut b, 58., z - 0.028, a + 0.028, -0.095);
    let (x, y) = pt(58., a + 0.028);
    let (xx, yy) = pt(64., a + 0.028);
    b.quad_to(x, y, xx, yy);
    b.close();
    b.finish().unwrap()
}
fn mix(a: Rgba, b: Rgba, f: f32) -> Rgba {
    std::array::from_fn(|i| (a[i] as f32 * (1. - f) + b[i] as f32 * f) as u8)
}

// Shade in wheel coordinates so the reflection stays aligned across all sectors.
fn glass(top: Rgba, bottom: Rgba) -> Paint<'static> {
    let color = |[r, g, b, a]: Rgba| Color::from_rgba8(r, g, b, a);
    Paint {
        shader: LinearGradient::new(
            Point::from_xy(114., 20.),
            Point::from_xy(246., 340.),
            vec![
                GradientStop::new(0., color(top)),
                GradientStop::new(1., color(bottom)),
            ],
            SpreadMode::Pad,
            Transform::identity(),
        )
        .unwrap(),
        ..Default::default()
    }
}
pub fn render(
    s: &Settings,
    ids: &[String],
    size: u32,
    active: Option<usize>,
    progress: f32,
    hover: f32,
) -> Vec<u8> {
    let mut p = Pixmap::new(size, size).unwrap();
    let side = size as f32;
    let spring = 1. - (1. - progress).powi(3) * (1. - 1.4 * progress);
    let scale = side / 360. * (0.82 + 0.18 * spring);
    let mid = side / 2.;
    let dx = mid - 180. * scale;
    let tr = Transform::from_row(scale, 0., 0., scale, dx, dx);
    let fg = if s.light {
        [29, 28, 34, 255]
    } else {
        [245, 245, 247, 255]
    };
    let bg = if s.light {
        [252, 252, 255, 255]
    } else {
        [30, 29, 37, 255]
    };
    let rim = if s.light {
        [24, 20, 54, 42]
    } else {
        [255, 255, 255, 48]
    };
    let alpha = (s.opacity * 255 / 100) as u8;
    let accent = s.tone(s.accent);
    let shape = |p: &mut Pixmap, path: &Path, mut fill: Rgba, border: Rgba, opacity: f32| {
        fill[3] = (alpha as f32 * opacity) as _;
        let highlight = mix(
            fill,
            [255, 255, 255, fill[3]],
            if s.light { 0.56 } else { 0.12 },
        );
        let shade = mix(
            fill,
            [12, 11, 19, fill[3]],
            if s.light { 0.045 } else { 0.32 },
        );
        p.fill_path(path, &glass(highlight, shade), FillRule::Winding, tr, None);
        let mut glint = border;
        glint[3] = border[3].saturating_add((opacity * 38.) as u8);
        let mut low = border;
        low[3] = (border[3] as f32 * 0.57) as _;
        p.stroke_path(
            path,
            &glass(glint, low),
            &Stroke {
                width: 1.,
                ..Default::default()
            },
            tr,
            None,
        );
    };
    let half = TAU / (ids.len() * 2) as f32;
    for (i, id) in ids.iter().enumerate() {
        let a = i as f32 * half * 2.;
        let fade = ((progress * 1.22 - i as f32 * 0.03) * 1.3).clamp(0., 1.);
        let h = if active == Some(i) {
            1. - (1. - hover).powi(3)
        } else {
            0.
        };
        let (name, icon, _, tone) = s.tool(id);
        let tone = tone.map_or(accent, |n| s.tone(n));
        let mut border = mix(rim, tone, h * 0.8);
        border[3] = (border[3] as f32 * fade) as _;
        shape(
            &mut p,
            &sector(a, half, 5. * h),
            mix(bg, tone, if s.light { 0.13 * h } else { 0.24 * h }),
            border,
            fade,
        );
        if h > 0. {
            let mut marker = PathBuilder::new();
            for j in 0..=12 {
                let angle = a + (j as f32 - 6.) * 0.016 * h;
                let x = 180. + a.sin() * 5. * h + angle.sin() * 155.;
                let y = 180. - a.cos() * 5. * h - angle.cos() * 155.;
                if j == 0 {
                    marker.move_to(x, y)
                } else {
                    marker.line_to(x, y)
                }
            }
            if let Some(path) = marker.finish() {
                let mut color = tone;
                color[3] = (255. * h * fade) as u8;
                p.stroke_path(
                    &path,
                    &paint(color),
                    &Stroke {
                        width: 2.,
                        line_cap: LineCap::Round,
                        ..Default::default()
                    },
                    tr,
                    None,
                );
            }
        }
        let r = (111. + h * 5.) * scale;
        let x = mid + a.sin() * r;
        let y = mid - a.cos() * r;
        let mut ink = if s.tones.contains_key(id) || id.starts_with("flow-") {
            tone
        } else {
            mix(fg, tone, 0.42 + h * 0.58)
        };
        ink[3] = (255. * fade) as _;
        draw_icon(
            &mut p,
            icon,
            x,
            y - if s.compact { 0. } else { 9. * scale },
            (if s.compact { 26. } else { 22. } + h * 2.) * scale,
            ink,
        );
        if !s.compact {
            label(
                &mut p,
                name,
                x,
                y + 15. * scale,
                11.4 * scale,
                74. * scale,
                [fg[0], fg[1], fg[2], ink[3]],
            )
        }
    }
    shape(
        &mut p,
        &PathBuilder::from_circle(180., 180., 52.).unwrap(),
        if s.light {
            [243, 243, 248, 255]
        } else {
            mix([22, 21, 29, 255], accent, 0.09)
        },
        mix(rim, accent, 0.18),
        1.,
    );
    if let Some(id) = active.and_then(|i| ids.get(i)) {
        let (name, ic, _, tone) = s.tool(id);
        draw_icon(
            &mut p,
            ic,
            mid,
            mid - 10. * scale,
            23. * scale,
            s.tone(tone.unwrap_or(s.accent)),
        );
        label(
            &mut p,
            name,
            mid,
            mid + 15. * scale,
            12. * scale,
            87. * scale,
            fg,
        );
    } else {
        draw_icon(&mut p, "F", mid, mid, 46. * scale, accent)
    }
    let mut out = p.take();
    for pixel in out.chunks_exact_mut(4) {
        pixel.swap(0, 2);
        if progress < 1. {
            for c in pixel {
                *c = (*c as f32 * progress) as _
            }
        }
    }
    out
}
#[test]
fn glass_respects_opacity_and_fade() {
    for light in [true, false] {
        let mut s = Settings {
            light,
            ..Default::default()
        };
        let ids = s.slots("", false);
        for opacity in [65, 88, 100] {
            s.opacity = opacity;
            let frame = render(&s, &ids, 360, Some(0), 1., 1.);
            assert_eq!(frame[3], 0);
            let alpha = frame[(44 * 360 + 180) * 4 + 3];
            assert!(alpha.abs_diff((opacity * 255 / 100) as u8) <= 1);
            assert!(frame
                .chunks_exact(4)
                .all(|p| p[..3].iter().all(|v| *v <= p[3])));
        }
        assert!(render(&s, &ids, 270, None, 0., 0.).iter().all(|v| *v == 0));
    }
}
#[test]
fn compass() {
    for n in 3..=8 {
        assert_eq!(hit(1., 1., n, 10.), None);
        for i in 0..n {
            let a = i as f32 * TAU / n as f32;
            assert_eq!(hit(a.sin() * 100., -a.cos() * 100., n, 10.), Some(i))
        }
    }
}
#[test]
fn draw() {
    let s = Settings::default();
    let ids = s.slots("", false);
    assert!(ids.iter().all(|id| paths().contains_key(s.tool(id).1)));
    let now = std::time::Instant::now();
    warm();
    let t = std::time::Instant::now();
    for i in 0..32 {
        let bytes = render(&s, &ids, 360, Some(i % 8), 1., 1.);
        assert_eq!(bytes[3], 0);
        assert!(bytes[(180 * 360 + 180) * 4 + 3] > 220)
    }
    println!("warm {:?} avg render {:?}", t - now, t.elapsed() / 32);
}
