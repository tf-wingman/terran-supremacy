//! Orbit overlays in screen space. The ship and its editable bounds stay put.
use crate::art::{AMBER, DEEP, FG, font, line, title};
use crate::icons::{Icon, glyph};
use bevy_egui::egui::*;
use station::Node;
use std::f32::consts::{FRAC_PI_4, PI, TAU};

/// The four real resize points sit in the open corners of this bracket.
pub(super) fn brackets(p: &Painter, r: Rect, tint: Color32) {
    let arm = (r.size().min_elem() * 0.24).min(22.);
    let cut = (arm * 0.52).min(10.);
    for q in [r.min, r.max, r.left_bottom(), r.right_top()] {
        let delta = r.center() - q;
        let sign = vec2(delta.x.signum(), delta.y.signum());
        let corner = [
            q + sign * vec2(arm, 0.),
            q + sign * vec2(cut, 0.),
            q + sign * vec2(0., cut),
            q + sign * vec2(0., arm),
        ];
        p.add(Shape::line(corner.to_vec(), Stroke::new(3.5_f32, DEEP)));
        p.add(Shape::line(corner.to_vec(), Stroke::new(1.4_f32, tint)));
    }
}

/// Leave the launch and docking axes open. Only the index on the upper
/// scale moves, driven by the scene clock independently of the pointer.
pub(super) fn lock_on(p: &Painter, r: Rect, tint: Color32, time: f32) {
    let span = r.size().min_elem();
    if span < 72. {
        return;
    }
    let radius = r.size() * 0.54;
    let at = |angle: f32, extra| r.center() + Vec2::angled(angle) * (radius + Vec2::splat(extra));
    let extent = 0.47;
    for center in [FRAC_PI_4, FRAC_PI_4 + PI] {
        let arc = (0..=20)
            .map(|i| at(center + (i as f32 / 10. - 1.) * extent, 0.))
            .collect();
        p.add(Shape::line(
            arc,
            Stroke::new(1.0_f32, tint.gamma_multiply(0.60)),
        ));
        for i in -3..=3 {
            let angle = center + i as f32 * extent / 3.;
            let (depth, alpha) = if i == -3 || i == 3 {
                (5., 0.8)
            } else {
                (2., 0.48)
            };
            line(
                p,
                at(angle, 1.),
                at(angle, 1. + depth),
                tint.gamma_multiply(alpha),
                1.,
            );
        }
    }
    let index = FRAC_PI_4 + PI + (time * 0.78).sin() * extent * 0.85;
    bloom(p, at(index, 1.), Vec2::splat(8.), tint.gamma_multiply(0.48));
    line(p, at(index, -2.), at(index, 5.), FG, 1.55);
}

fn cut_corners(r: Rect, cut: f32) -> Vec<Pos2> {
    vec![
        r.min + vec2(cut, 0.),
        r.right_top(),
        r.max - vec2(0., cut),
        r.max - vec2(cut, 0.),
        r.left_bottom(),
        r.min + vec2(0., cut),
    ]
}

pub(super) fn field_tag(p: &Painter, r: Rect, accent: Option<Color32>, protocol: bool) {
    let ink = Color32::from_rgba_unmultiplied(3, 11, 20, if protocol { 176 } else { 213 });
    p.add(Shape::convex_polygon(
        cut_corners(r, if protocol { 3. } else { 5. }),
        ink,
        Stroke::NONE,
    ));
    if let Some(c) = accent {
        let rail = [r.left_bottom(), r.max - vec2(5., 0.), r.max - vec2(0., 5.)];
        p.add(Shape::line(
            rail.to_vec(),
            Stroke::new(4.0_f32, c.gamma_multiply(0.16)),
        ));
        p.add(Shape::line(rail.to_vec(), Stroke::new(1.25_f32, c)));
    }
}

/// In normalized diamond coordinates, the far corner of the text rectangle
/// must stay inside the inner bevel, including any lock glyph.
pub(super) fn fits_decision(r: Rect, text: Vec2) -> bool {
    r.is_positive() && text.x / r.width() + text.y / r.height() <= 0.76
}

pub(super) fn decision(p: &Painter, r: Rect, tint: Color32, inlay: bool) {
    let q = r.center();
    let size = r.size().min_elem();
    let corners = [
        r.center_top(),
        r.right_center(),
        r.center_bottom(),
        r.left_center(),
    ];
    let bevel = corners.map(|pt| pt.lerp(q, 0.16));
    bloom(p, q, r.size() * 0.76, tint.gamma_multiply(0.35));
    p.add(Shape::convex_polygon(
        corners.to_vec(),
        DEEP,
        Stroke::new(3.0_f32, DEEP),
    ));
    for (i, light) in [0.50, 0.21, 0.33, 0.82].into_iter().enumerate() {
        let j = (i + 1) % 4;
        let (a, b) = (corners[i], corners[j]);
        p.add(Shape::convex_polygon(
            vec![a, b, bevel[j], bevel[i]],
            tint.gamma_multiply(light),
            Stroke::NONE,
        ));
        line(p, a, b, tint, 1.15);
        if size > 46. {
            line(p, a.lerp(b, 0.29), a.lerp(b, 0.71), FG, 1.25);
            for t in [0.16, 0.84] {
                line(p, a.lerp(b, t), bevel[i].lerp(bevel[j], t), DEEP, 1.5);
            }
        }
    }
    p.add(Shape::convex_polygon(
        bevel.to_vec(),
        Color32::from_rgb(6, 17, 30),
        Stroke::new(1.5_f32, DEEP),
    ));
    bloom(p, q, r.size() * 0.4, tint.gamma_multiply(0.27));
    if !inlay && size > 14. {
        title(p, q, Align2::CENTER_CENTER, "?", (size * 0.42).min(32.), FG);
    }
}

/// The ink follows the note's visible rows. Editing still uses the full
/// rectangle so a short note can be resized before more text is added.
pub(super) fn note(p: &Painter, node: &Node, r: Rect, scale: f32, locked: bool) {
    let compact = r.width() < 120. || r.height() < 54.;
    let pad = if compact { vec2(5., 3.) } else { vec2(12., 8.) };
    let body = r.shrink2(pad);
    let gap = if compact { 1. } else { 4. };
    let mark = if compact { 0. } else { 20. * scale };
    let lock = if locked {
        16. * scale.max(0.86) + 4.
    } else {
        0.
    };
    let width = body.width() - mark - lock;
    if width < 12. || body.height() < 12. {
        glyph(
            p,
            Icon::Note,
            r.center(),
            r.size().min_elem().min(16.),
            AMBER,
        );
        return;
    }
    let mut title = text::LayoutJob::simple(
        node.label.clone(),
        font((15. * scale).clamp(10.5, 20.)),
        AMBER,
        width,
    );
    title.wrap.max_rows = 1;
    let heading = p.layout_job(title);
    let font = FontId::proportional((12.5 * scale).clamp(10., 17.));
    let room = body.height() - heading.size().y - gap;
    let rows = (room / p.fonts_mut(|f| f.row_height(&font))) as usize;
    let excerpt = (rows > 0 && !node.note.is_empty()).then(|| {
        let mut job = text::LayoutJob::simple(node.note.clone(), font, FG, body.width());
        job.wrap.max_rows = rows;
        p.layout_job(job)
    });
    let height = heading.size().y + excerpt.as_ref().map_or(0., |g| gap + g.size().y);
    let panel = Rect::from_center_size(
        r.center(),
        vec2(r.width(), (height + 2. * pad.y).min(r.height())),
    );
    let cut = pad.x * 0.75;
    p.add(Shape::convex_polygon(
        cut_corners(panel, cut),
        Color32::from_rgba_unmultiplied(9, 20, 33, 208),
        Stroke::new(1.0_f32, AMBER.gamma_multiply(0.24)),
    ));
    let start = panel.min + vec2(0., cut);
    line(
        p,
        start,
        start + vec2(0., panel.height() - cut),
        AMBER,
        1.65,
    );
    let p = p.with_clip_rect(panel.shrink(1.));
    let title = panel.min + pad;
    if mark > 0. {
        let q = title + vec2(mark * 0.36, heading.size().y * 0.5);
        glyph(&p, Icon::Note, q, mark * 0.72, AMBER);
    }
    if let Some(text) = excerpt {
        p.galley(title + vec2(0., heading.size().y + gap), text, FG);
    }
    p.galley(title + vec2(mark, 0.), heading, AMBER);
}

/// Interpolate the light to zero at the rim. Stacking translucent discs
/// instead leaves visible bands against the very dark sky.
pub(super) fn bloom(p: &Painter, center: Pos2, radius: Vec2, tint: Color32) {
    const STEPS: u32 = 32;
    let mut mesh = Mesh::default();
    mesh.reserve_vertices(STEPS as usize + 1);
    mesh.reserve_triangles(STEPS as usize);
    mesh.colored_vertex(center, tint);
    for i in 0..STEPS {
        let direction = Vec2::angled(i as f32 * (TAU / STEPS as f32));
        mesh.colored_vertex(center + direction * radius, Color32::TRANSPARENT);
        mesh.add_triangle(0, i + 1, (i + 1) % STEPS + 1);
    }
    p.add(Shape::mesh(mesh));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decision_text_corners_clear_the_bevel_or_keep_the_external_tag() {
        let r = Rect::from_center_size(Pos2::ZERO, vec2(128., 94.));
        assert!(fits_decision(r, vec2(48., 22.)));
        assert!(fits_decision(r, vec2(64., 22.)));
        assert!(!fits_decision(r, vec2(96., 22.)));
        assert!(!fits_decision(r, vec2(48., 44.)));
        assert!(!fits_decision(Rect::NOTHING, vec2(28., 12.)));
    }
}
