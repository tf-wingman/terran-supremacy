//! Orbit overlays in screen space. The ship and its editable bounds stay put.
use bevy_egui::egui::*;
use std::f32::consts::TAU;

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
