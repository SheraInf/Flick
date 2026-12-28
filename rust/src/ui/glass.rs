use super::*;

// The window compositor supplies the blur. Keep text and icons at full opacity.
fn opacity(acrylic: bool, amount: u32, light: bool) -> f32 {
    if !acrylic {
        return 1.;
    }
    let limit = if light { 0.48 } else { 0.56 };
    1. - limit * amount.min(100) as f32 / 100.
}

pub(super) fn shell(ui: &Ui, side: f32, head: f32, acrylic: bool, amount: u32, home: bool) {
    let bounds = ui.max_rect();
    let v = ui.visuals();
    let p = ui.painter();
    let alpha = opacity(acrylic, amount, !v.dark_mode);
    let edge = if v.dark_mode {
        Color32::WHITE.gamma_multiply(0.11)
    } else {
        Color32::from_black_alpha(26)
    };
    let base = if v.dark_mode {
        rgb(0x1a191f)
    } else {
        rgb(0xf7f7fc)
    };
    p.rect_filled(bounds, 0., base.gamma_multiply(alpha));
    let pane = Rect::from_min_max(pos2(side, 8.), bounds.max - vec2(8., 8.));
    p.rect(
        pane,
        16.,
        v.panel_fill.gamma_multiply(if home { 0.32 } else { 0.62 }),
        Stroke::new(1_f32, edge),
        StrokeKind::Inside,
    );
    p.hline(
        side + 1.0..=pane.right() - 1.,
        head,
        Stroke::new(1_f32, edge),
    );
}

// Translucent folds behind the wheel. Each edge is a single strip, at any DPI.
pub(super) fn stage(ui: &Ui, area: Rect, wheel: Rect) {
    let p = ui.painter().with_clip_rect(area);
    let v = ui.visuals();
    let accent = v.selection.stroke.color;
    let mut mesh = Mesh::default();
    let light = if v.dark_mode {
        Color32::WHITE
    } else {
        Color32::BLACK
    };
    let tint = accent.lerp_to_gamma(light, 0.1);
    let center = wheel.center();
    let span = area.height().min(660.);
    let layers = [
        (0.23, 0.16, -0.18, 0.38, 0.12),
        (0.11, 0.23, 0.08, 0.30, 0.24),
        (0.04, 0.16, 0.23, 0.21, 0.16),
    ];
    for (offset, amplitude, phase, depth, alpha) in layers {
        let start = mesh.vertices.len() as u32;
        for n in 0..=96 {
            let t = n as f32 / 96.;
            let x = area.left() + area.width() * t;
            let y = center.y
                + span
                    * (offset - 0.16
                        + (t * 4.8 + phase + 0.7).sin() * amplitude
                        + (0.5 - t) * 0.16);
            let intensity = alpha * if v.dark_mode { 1. } else { 0.68 };
            let d = depth * span * (0.78 + 0.22 * (t * std::f32::consts::TAU + phase).cos());
            for (dy, c) in [
                (-1., Color32::TRANSPARENT),
                (0., tint.gamma_multiply(intensity * 1.65)),
                (1.5, accent.gamma_multiply(intensity)),
                (d * 0.48, accent.gamma_multiply(intensity * 0.32)),
                (d, Color32::TRANSPARENT),
            ] {
                mesh.colored_vertex(pos2(x, y + dy), c);
            }
            if n > 0 {
                for row in 0..4 {
                    let i = start + (n - 1) * 5 + row;
                    mesh.add_triangle(i, i + 1, i + 5);
                    mesh.add_triangle(i + 5, i + 1, i + 6);
                }
            }
        }
    }
    p.add(Shape::mesh(mesh));
    let radius = wheel.width() * 160. / 360.;
    for i in (1..=10).rev() {
        p.circle_filled(
            center + vec2(0., 6.),
            radius + i as f32 * 1.6,
            Color32::from_black_alpha(if v.dark_mode { 7 } else { 3 }),
        );
    }
}

pub(super) fn shortcut(ui: &Ui, right: f32, center: f32, text: &str) {
    let v = ui.visuals();
    let r = rect(right - 48., center - 11., 48., 22.);
    ui.painter().rect(
        r,
        6.,
        v.window_fill.gamma_multiply(0.62),
        v.window_stroke,
        StrokeKind::Inside,
    );
    ui.painter().text(
        r.center(),
        Align2::CENTER_CENTER,
        text,
        font(12.),
        muted(ui),
    );
}

pub(crate) fn set_glass(ctx: &Context, amount: u32) {
    ctx.data_mut(|d| d.insert_temp(Id::new("flick-glass"), amount));
}

pub(crate) fn panel_frame(ctx: &Context, title: &str) -> Frame {
    let v = &ctx.style().visuals;
    let light = !v.dark_mode;
    let id = ctx.viewport_id().0.with("backdrop");
    let amount = ctx
        .data(|d| d.get_temp::<u32>(Id::new("flick-glass")))
        .unwrap_or(0);
    let enabled = amount > 0;
    let previous = ctx.data(|d| d.get_temp::<(bool, bool, bool)>(id));
    let active = match previous {
        Some((l, e, active))
            if ctx.cumulative_pass_nr() > 0
                && (l, e) == (light, enabled)
                && (active || !enabled || ctx.cumulative_pass_nr() > 1) =>
        {
            active
        }
        _ => {
            let active = os::panel_backdrop(title, light, enabled);
            ctx.data_mut(|d| d.insert_temp(id, (light, enabled, active)));
            active
        }
    };
    let alpha = opacity(active, amount, light);
    Frame::central_panel(&ctx.style())
        .fill(v.window_fill.gamma_multiply(alpha))
        .stroke(v.window_stroke)
        .corner_radius(if active { 12. } else { 0. })
}

#[test]
fn glass_fallback_and_range() {
    for light in [false, true] {
        assert_eq!(opacity(false, 100, light), 1.);
        assert_eq!(opacity(true, 0, light), 1.);
        assert!(opacity(true, 55, light) > opacity(true, 100, light));
        assert!(opacity(true, 101, light) > 0.4);
    }
}
