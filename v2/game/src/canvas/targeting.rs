//! Orbit overlays in screen space. The ship and its editable bounds stay put.
use bevy_egui::egui::*;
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
