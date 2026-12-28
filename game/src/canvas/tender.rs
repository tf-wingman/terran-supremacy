//! A small launch inspects a selected hull. Coordinates are local to the
//! launch, then banked and projected onto the same tilted plane as its orbit.
use super::targeting;
use bevy::math::{Vec3, vec3};
use bevy_egui::egui::{Color32 as C, Mesh, Painter, Pos2, Rect, Shape, Vec2, vec2};
use std::f32::consts::TAU;

struct Pass {
    center: Pos2,
    forward: Vec3,
    starboard: Vec3,
    up: Vec3,
    scale: f32,
    near: bool,
}

fn project(world: Vec3) -> Vec2 {
    // Tilt the orbit from top-down, then turn it around the screen normal.
    let y = world.y * 0.439 - world.z * 0.898;
    vec2(world.x * 0.954 + y * 0.300, y * 0.954 - world.x * 0.300)
}

impl Pass {
    fn new(frame: Rect, t: f32) -> Self {
        let (s, c) = (t * TAU / 15.8).sin_cos();
        let radial = vec3(c, s, 0.);
        let radius = (frame.width().min(frame.height() * 1.48) * 0.51).min(342.);
        let bank = 0.24 + 0.08 * (t * 0.98).sin();
        let (sb, cb) = bank.sin_cos();
        Self {
            center: frame.center() + project(radial * radius),
            forward: vec3(-s, c, 0.),
            starboard: radial * cb + Vec3::Z * sb,
            up: Vec3::Z * cb - radial * sb,
            scale: (radius * 0.083).clamp(5., 18.) * (1. + s * 0.19),
            near: s > 0.,
        }
    }

    fn at(&self, x: f32, y: f32, z: f32) -> Pos2 {
        self.center + project(self.starboard * x + self.forward * y + self.up * z) * self.scale
    }

    fn paint(&self, p: &Painter, t: f32) {
        let s = self.scale;
        // The exhaust cones are behind the engine bells. The near pass
        // throws a soft moving blue pool of light onto the deck.
        if self.near {
            targeting::bloom(
                p,
                self.at(0., -0.28, -0.6),
                Vec2::splat(s * 1.58),
                C::from_rgba_unmultiplied(25, 154, 255, 54),
            );
        }
        let mut mesh = Mesh::default();
        let mut triangle = |a: Pos2, b: Pos2, c: Pos2, base: C, end: C| {
            let i = mesh.vertices.len() as u32;
            mesh.colored_vertex(a, base);
            mesh.colored_vertex(b, base);
            mesh.colored_vertex(c, end);
            mesh.add_triangle(i, i + 1, i + 2);
        };
        for side in [-1.0_f32, 1.] {
            let x = 0.37 * side;
            let a = self.at(x - 0.14, -0.65, 0.);
            let b = self.at(x + 0.14, -0.65, 0.);
            let tail = -1.55 - 0.08 * (t * 20. + side).sin();
            triangle(
                a,
                b,
                self.at(x, tail, 0.),
                C::from_rgb(69, 205, 255),
                C::TRANSPARENT,
            );
            triangle(
                a,
                b,
                self.at(x, -1.10, 0.),
                C::WHITE,
                C::from_rgb(64, 199, 255),
            );
        }
        // Closed convex hull sections are triangulated with face lighting.
        // Every vector below follows the same rigid orbit and roll.
        let mut faces = Vec::with_capacity(28);
        let axis = vec3(0., 0.898, 0.439);
        let mut face = |vertices: &[Vec3], color: C| {
            let normal = (vertices[1] - vertices[0])
                .cross(vertices[2] - vertices[0])
                .normalize_or_zero();
            let mid = vertices.iter().copied().sum::<Vec3>() / vertices.len() as f32;
            let depth = axis.dot(self.starboard * mid.x + self.forward * mid.y + self.up * mid.z);
            let mut world =
                self.starboard * normal.x + self.forward * normal.y + self.up * normal.z;
            if world.dot(axis) < 0. {
                world = -world;
            }
            let light = 0.5 + 0.5 * world.dot(vec3(-0.54, -0.18, 0.82)).max(0.);
            let [r, g, b, _] = color.to_array();
            let tint = C::from_rgb(
                (r as f32 * light) as u8,
                (g as f32 * light) as u8,
                (b as f32 * light) as u8,
            );
            let corners = vertices
                .iter()
                .map(|v| self.at(v.x, v.y, v.z))
                .collect::<Vec<_>>();
            faces.push((depth, corners, tint));
        };
        let steel = C::from_rgb(103, 141, 166);
        let white = C::from_rgb(246, 244, 229);
        let bronze = C::from_rgb(255, 163, 54);
        for side in [-1.0_f32, 1.] {
            let v = |x: f32, y: f32, z: f32| vec3(x * side, y, z);
            face(
                &[
                    v(0.10, 0.43, 0.),
                    v(0.88, -0.30, -0.12),
                    v(0.87, -0.52, -0.10),
                    v(0.11, -0.43, 0.),
                ],
                white,
            );
            face(
                &[
                    v(0.26, 0.31, 0.08),
                    v(0.5, 0.01, 0.04),
                    v(0.52, -0.68, 0.03),
                    v(0.24, -0.64, 0.12),
                ],
                steel,
            );
            face(
                &[
                    v(0.24, -0.63, 0.12),
                    v(0.52, -0.68, 0.03),
                    v(0.46, -0.70, -0.17),
                    v(0.22, -0.63, -0.17),
                ],
                C::from_rgb(29, 47, 59),
            );
            face(
                &[
                    v(0.27, 0.16, 0.12),
                    v(0.47, -0.02, 0.06),
                    v(0.48, -0.4, 0.07),
                    v(0.27, -0.39, 0.13),
                ],
                bronze,
            );
            face(
                &[
                    v(0., 1.08, 0.),
                    v(0.26, 0.19, 0.),
                    v(0.22, -0.68, 0.),
                    v(0., -0.63, 0.29),
                ],
                white,
            );
            face(
                &[v(0., 0.81, 0.12), v(0.16, 0.22, 0.11), v(0., 0.01, 0.29)],
                C::from_rgb(38, 161, 203),
            );
        }
        faces.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        for (_, vertices, color) in faces {
            for pair in vertices[1..].windows(2) {
                triangle(vertices[0], pair[0], pair[1], color, color);
            }
        }
        p.add(Shape::mesh(mesh));
        for side in [-1.0_f32, 1.] {
            let q = self.at(side * 0.38, -0.69, -0.04);
            targeting::bloom(
                p,
                q,
                Vec2::splat(s * 0.42),
                C::from_rgb(43, 175, 239).gamma_multiply(0.46),
            );
            p.circle_filled(q, (s * 0.066).max(0.65), C::from_rgb(191, 246, 255));
        }
        if t.rem_euclid(1.9) < 0.14 {
            let q = self.at(0., -0.27, 0.36);
            targeting::bloom(p, q, Vec2::splat(s * 0.38), bronze.gamma_multiply(0.77));
            p.circle_filled(q, (s * 0.055).max(0.55), C::WHITE);
        }
    }
}

pub(super) fn inspect(p: &Painter, frame: Rect, t: f32, zoom: f32, hull: impl FnOnce()) {
    let pass = Pass::new(frame, t);
    let mut painter = p.clone();
    painter.set_opacity(((zoom - 1.85) / 0.62).clamp(0., 1.));
    if !pass.near {
        pass.paint(&painter, t);
    }
    hull();
    if pass.near {
        pass.paint(&painter, t);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn inspection_orbit_has_continuous_depth_and_banked_wings() {
        let frame = Rect::from_center_size(Pos2::ZERO, vec2(380., 290.));
        let back = Pass::new(frame, 15.8 * 0.75);
        let front = Pass::new(frame, 15.8 * 0.25);
        assert!(!back.near && front.near);
        assert!(front.scale > back.scale && front.center.y > 0. && back.center.y < 0.);
        for i in 0..60 {
            let t = i as f32 * 0.5;
            let v = Pass::new(frame, t);
            let next = Pass::new(frame, t + 0.02);
            let travel = next.center - v.center;
            assert!(travel.dot(project(v.forward)) > 0.);
            assert!(v.starboard.dot(v.up).abs() < 0.0001);
            assert!((v.forward.length() - 1.).abs() < 0.0001);
            assert!(travel.length() < 2.);
        }
    }
}
