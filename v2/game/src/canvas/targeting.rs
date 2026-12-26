//! Orbit overlays in screen space. The ship and its editable bounds stay put.
use crate::art::{AMBER, FG, font, line};
use crate::icons::{Icon, glyph};
use bevy_egui::egui::*;
use station::Node;
use std::f32::consts::TAU;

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
