//! Procedural hard-surface models. Each rigid assembly is a single indexed mesh,
//! shared by every instance of its class, including construction previews.
use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use station::Kind;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

type Paint = [f32; 4];
// RGB is linear albedo, W controls emission in hull.wgsl.
const CERAMIC: Paint = [0.73, 0.81, 0.90, 0.];
const SILVER: Paint = [0.32, 0.41, 0.52, 0.];
const STEEL: Paint = [0.11, 0.16, 0.24, 0.];
const GRAPHITE: Paint = [0.029, 0.047, 0.083, 0.];
const GLASS: Paint = [0.014, 0.065, 0.12, -1.];
const BRASS: Paint = [0.86, 0.373, 0.072, 0.];
const ICE: Paint = [0.16, 0.78, 1., 4.8];
const WARM: Paint = [1., 0.46, 0.12, 4.];
const BLUE: Paint = [0.015, 0.33, 0.96, 3.];
const RED: Paint = [1., 0.027, 0.012, 6.];
const PEARL: Paint = [0.9, 1., 1., 3.];

#[derive(Default)]
struct Yard {
    pos: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    colors: Vec<Paint>,
    uv: Vec<[f32; 2]>,
    indices: Vec<u32>,
}

fn radial(a: f32) -> Vec3 {
    Vec3::new(a.sin(), 0., a.cos())
}
fn polar(r: f32, y: f32, a: f32) -> Vec3 {
    Vec3::Y * y + radial(a) * r
}

impl Yard {
    fn finish(self) -> Mesh {
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colors)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uv)
        .with_inserted_indices(Indices::U32(self.indices))
    }
    fn quad(&mut self, a: Vec3, b: Vec3, c: Vec3, d: Vec3, paint: Paint) {
        let start = self.pos.len() as u32;
        let n = (b - a).cross(d - a).normalize_or_zero();
        if n == Vec3::ZERO {
            return;
        }
        let v = n.abs();
        let axis = if v.x > v.y && v.x > v.z {
            0
        } else if v.y > v.z {
            1
        } else {
            2
        };
        for p in [a, b, c, d] {
            self.uv.push(match axis {
                0 => [p.z, p.y],
                1 => [p.x, p.z],
                _ => [p.x, p.y],
            });
        }
        self.pos.extend([a, b, c, d].map(<[f32; 3]>::from));
        self.normals.extend([n.to_array(); 4]);
        self.colors.extend([paint; 4]);
        self.indices.extend([0, 1, 2, 0, 2, 3].map(|i| i + start));
    }
    fn slab(&mut self, center: Vec3, size: Vec3, rotation: Quat, paint: Paint) {
        let [x, y, z] = [Vec3::X, Vec3::Y, Vec3::Z].map(|v| rotation * (v * size * 0.5));
        for (u, v, n) in [(x, y, z), (y, z, x), (z, x, y)] {
            for side in [-1., 1.] {
                let p = center + n * side;
                let u = u * side;
                self.quad(p - u - v, p + u - v, p + u + v, p - u + v, paint);
            }
        }
    }
    fn block(&mut self, center: Vec3, size: Vec3, angle: f32, paint: Paint) {
        self.slab(center, size, Quat::from_rotation_y(angle), paint);
    }
    fn beam(&mut self, a: Vec3, b: Vec3, w: f32, h: f32, paint: Paint) {
        let delta = b - a;
        let rot = Quat::from_rotation_arc(Vec3::Z, delta.normalize_or_zero());
        self.slab((a + b) * 0.5, Vec3::new(w, h, delta.length()), rot, paint);
    }
    /// Lathe profile, clockwise viewed in the (radius, height) plane.
    fn lathe(&mut self, center: Vec3, profile: &[(f32, f32, Paint)], n: usize) {
        for i in 0..n {
            let a = i as f32 * TAU / n as f32;
            let b = (i + 1) as f32 * TAU / n as f32;
            for j in 0..profile.len() {
                let (r, y, paint) = profile[j];
                let (s, h, _) = profile[(j + 1) % profile.len()];
                self.quad(
                    center + polar(r, y, a),
                    center + polar(s, h, a),
                    center + polar(s, h, b),
                    center + polar(r, y, b),
                    paint,
                );
            }
        }
    }
    fn drum(&mut self, p: Vec3, r: f32, h: f32, c: Paint) {
        self.lathe(
            p,
            &[
                (0.001, h * 0.5, c),
                (r, h * 0.5, c),
                (r, -h * 0.5, c),
                (0.001, -h * 0.5, c),
            ],
            if r > 0.5 { 32 } else { 12 },
        );
    }
    fn ring(&mut self, r: f32, y: f32, w: f32, h: f32, c: Paint) {
        self.lathe(
            Vec3::Y * y,
            &[
                (r - w, h / 2., c),
                (r, h / 2., c),
                (r, -h / 2., c),
                (r - w, -h / 2., c),
            ],
            80,
        );
    }
    fn antenna(&mut self, p: Vec3, h: f32) {
        for (y, w, len, c) in [
            (0.12, 0.12, 0.24, SILVER),
            (h * 0.27, 0.055, h * 0.54, STEEL),
            (h * 0.72, 0.022, h * 0.56, CERAMIC),
            (h, 0.042, 0.067, RED),
        ] {
            self.block(p + Vec3::Y * y, Vec3::new(w, len, w), 0., c);
        }
    }
    fn crown(&mut self, r: f32, y: f32, n: usize, c: Paint) {
        for i in 0..n {
            let a = i as f32 * TAU / n as f32;
            let w = r * TAU / n as f32;
            self.block(
                polar(r, y, a),
                Vec3::new(w * 0.93, 0.16, 0.34),
                a,
                if i % 7 == 1 { BRASS } else { c },
            );
            self.block(
                polar(r + 0.18, y, a),
                Vec3::new(w * 0.60, 0.036, 0.025),
                a,
                if i % 4 == 0 { WARM } else { ICE },
            );
            self.block(
                polar(r - 0.025, y + 0.087, a),
                Vec3::new(w * 0.64, 0.02, 0.17),
                a,
                STEEL,
            );
        }
    }
    fn deck(&mut self, r: f32) {
        self.lathe(
            Vec3::ZERO,
            &[
                (0.001, 0.12, STEEL),
                (r * 0.66, 0.12, SILVER),
                (r * 0.74, 0.30, GRAPHITE),
                (r * 0.85, 0.30, CERAMIC),
                (r * 0.87, 0.24, CERAMIC),
                (r, 0.13, STEEL),
                (r, -0.16, GRAPHITE),
                (r * 0.96, -0.18, GRAPHITE),
                (r * 0.96, -0.50, SILVER),
                (r, -0.57, CERAMIC),
                (r * 0.86, -0.84, STEEL),
                (r * 0.48, -1.05, GRAPHITE),
                (r * 0.39, -1.38, STEEL),
                (0.001, -1.38, STEEL),
            ],
            48,
        );
        self.crown(r * 0.98, -0.06, 32, CERAMIC);
        self.ring(r * 0.97, -0.37, 0.06, 0.045, ICE);
        self.ring(r * 0.68, 0.17, 0.04, 0.03, WARM);
        self.ring(r * 0.46, -1.19, 0.12, 0.05, BLUE);
        for i in 0..12 {
            let a = i as f32 * PI / 6.;
            self.block(
                polar(r * 0.82, 0.29, a),
                Vec3::new(0.22, 0.09, r * 0.31),
                a,
                STEEL,
            );
            self.block(
                polar(r * 0.85, 0.35, a),
                Vec3::new(0.16, 0.04, r * 0.12),
                a,
                BRASS,
            );
            self.block(
                polar(r * 0.78, 0.35, a),
                Vec3::new(0.08, 0.04, 0.09),
                a,
                PEARL,
            );
            let p = polar(r * 0.47, -1.02, a);
            self.block(p, Vec3::new(0.17, 0.58, 0.22), a, SILVER);
            if i % 3 == 1 {
                self.block(p - Vec3::Y * 0.33, Vec3::new(0.11, 0.18, 0.11), a, ICE);
            }
        }
        self.drum(Vec3::NEG_Y * 1.55, r * 0.25, 0.53, GRAPHITE);
        self.drum(Vec3::NEG_Y * 1.76, r * 0.27, 0.09, ICE);
        self.drum(Vec3::NEG_Y * 1.88, r * 0.18, 0.24, SILVER);
    }
    fn highrise(&mut self, p: Vec3, w: f32, h: f32, a: f32) {
        let rot = Quat::from_rotation_y(a);
        self.block(p + Vec3::Y * h * 0.5, Vec3::new(w, h, w * 0.78), a, GLASS);
        for s in [-1., 1.] {
            self.block(
                p + rot * Vec3::new(w * s * 0.46, h * 0.49, 0.),
                Vec3::new(w * 0.17, h * 1.03, w * 0.88),
                a,
                CERAMIC,
            );
            self.block(
                p + rot * Vec3::new(w * s * 0.56, h * 0.25, 0.),
                Vec3::new(w * 0.11, h * 0.5, w),
                a,
                SILVER,
            );
            self.block(
                p + rot * Vec3::new(w * s * 0.47, h * 0.83, w * 0.447),
                Vec3::new(w * 0.12, h * 0.25, 0.016),
                a,
                BRASS,
            );
        }
        for i in 1..(h * 5.5) as u32 {
            let y = i as f32 / 5.5;
            self.block(
                p + Vec3::Y * y,
                Vec3::new(w * 0.99, 0.035, w * 0.81),
                a,
                match i % 9 {
                    1 | 5 => ICE,
                    4 => WARM,
                    _ => STEEL,
                },
            );
        }
        self.block(p + Vec3::Y * h, Vec3::new(w * 1.15, 0.09, w), a, CERAMIC);
        self.block(
            p + Vec3::Y * (h + 0.075),
            Vec3::new(w * 0.77, 0.12, w * 0.73),
            a,
            STEEL,
        );
    }
    fn core(&mut self) {
        self.deck(3.35);
        self.drum(Vec3::Y * 1.85, 1.06, 3.5, GRAPHITE);
        for i in 0..8 {
            let a = i as f32 * PI * 0.25;
            let h = [1.25, 2.3, 3.25, 1.8, 3.7, 2.3, 2.55, 1.45][i];
            let p = polar(1.68, 0.23, a);
            self.highrise(p, 0.63, h, a);
            if i % 2 == 0 {
                self.antenna(p + Vec3::Y * (h + 0.1), 0.9);
            }
            self.beam(
                polar(0.8, -0.75, a),
                polar(4.09, -1.36, a),
                0.23,
                0.17,
                SILVER,
            );
            self.beam(
                polar(2.6, -0.54, a),
                polar(3.87, -1.35, a),
                0.12,
                0.22,
                GRAPHITE,
            );
        }
        self.ring(4.16, -1.36, 0.48, 0.13, SILVER);
        self.ring(4.18, -1.42, 0.055, 0.045, ICE);
        self.ring(4.02, -1.286, 0.08, 0.02, GRAPHITE);
        self.ring(4.32, -1.6, 0.05, 0.04, BRASS);
        self.lathe(
            Vec3::ZERO,
            &[
                (0.001, 6.3, CERAMIC),
                (0.39, 6.3, SILVER),
                (0.67, 4.1, STEEL),
                (0.71, 3.97, GLASS),
                (0.88, 3.6, CERAMIC),
                (1.17, 3.5, STEEL),
                (1.17, 3.28, ICE),
                (1.14, 3.21, GRAPHITE),
                (0.001, 3.21, GRAPHITE),
            ],
            16,
        );
        for i in 0..8 {
            let a = i as f32 * PI / 4.;
            self.beam(polar(1.04, 1., a), polar(0.47, 6.4, a), 0.29, 0.25, CERAMIC);
            self.beam(polar(0.87, 3.8, a), polar(0.53, 6.15, a), 0.046, 0.08, ICE);
        }
        for (y, r, h, paint) in [
            (3.88, 0.84, 0.10, BRASS),
            (5.88, 0.74, 0.09, STEEL),
            (6.34, 0.56, 0.1, ICE),
            (6.52, 0.32, 0.28, GRAPHITE),
            (6.7, 0.24, 0.18, CERAMIC),
        ] {
            self.drum(Vec3::Y * y, r, h, paint);
        }
        self.antenna(Vec3::Y * 6.73, 1.5);
        self.antenna(Vec3::NEG_Y * 3.4, 1.5);
    }
    fn array(&mut self) {
        self.deck(2.25);
        self.highrise(Vec3::Y * 0.12, 1.2, 2.7, 0.);
        self.highrise(Vec3::new(-1., 0.23, -0.4), 0.63, 1.8, 0.);
        self.highrise(Vec3::new(1., 0.23, 0.2), 0.61, 1.25, 0.);
        self.antenna(Vec3::Y * 2.84, 1.3);
        for side in [-1., 1.] {
            let rot = Quat::from_rotation_z(-0.35 * side);
            let p = Vec3::new(2.9 * side, 0.38, 0.);
            self.beam(Vec3::Y * 0.6, p, 0.2, 0.22, BRASS);
            for j in -2..=2 {
                let q = p + Vec3::Z * (j as f32 * 1.01);
                self.slab(q, Vec3::new(1.75, 0.09, 0.96), rot, CERAMIC);
                self.slab(
                    q + rot * Vec3::Y * 0.051,
                    Vec3::new(1.67, 0.027, 0.88),
                    rot,
                    [0.028, 0.085, 0.38, -2.],
                );
                for k in -2..=2 {
                    self.slab(
                        q + rot * Vec3::new(k as f32 * 0.305, 0.069, 0.),
                        Vec3::new(0.02, 0.01, 0.92),
                        rot,
                        SILVER,
                    );
                }
                self.slab(
                    q + rot * Vec3::new(side * 0.88, 0., 0.),
                    Vec3::new(0.03, 0.05, 0.81),
                    rot,
                    BLUE,
                );
            }
        }
    }
    fn archive(&mut self) {
        self.deck(3.04);
        for i in 0..3 {
            let h = 0.59 + i as f32 * 0.76;
            let r = 2.51 - i as f32 * 0.27;
            self.drum(Vec3::Y * h, r, 0.58, GLASS);
            self.ring(r + 0.03, h, 0.11, 0.085, ICE);
            self.ring(r + 0.02, h - 0.17, 0.08, 0.03, BLUE);
            self.drum(Vec3::Y * (h + 0.35), r + 0.07, 0.18, CERAMIC);
            self.crown(r, h + 0.32, 24, SILVER);
            for j in 0..12 {
                let a = j as f32 * PI / 6. + 0.2 * i as f32;
                self.block(
                    polar(r + 0.05, h, a),
                    Vec3::new(0.31, 0.57, 0.21),
                    a,
                    if j % 3 == 0 { BRASS } else { CERAMIC },
                );
            }
        }
        self.drum(Vec3::Y * 2.60, 1.63, 0.16, GRAPHITE);
        self.ring(1.42, 2.7, 0.07, 0.06, WARM);
        self.drum(Vec3::Y * 2.76, 0.95, 0.24, SILVER);
        self.drum(Vec3::Y * 2.93, 0.73, 0.12, ICE);
        self.drum(Vec3::Y * 3.05, 0.56, 0.15, GRAPHITE);
        self.antenna(Vec3::Y * 3.08, 0.84);
    }
    fn relay(&mut self) {
        self.deck(1.57);
        for a in [0., FRAC_PI_2, PI, PI + FRAC_PI_2] {
            self.highrise(polar(0.72, 0.2, a), 0.43, 0.68, a);
        }
        self.drum(Vec3::Y, 0.43, 1.75, STEEL);
        self.drum(Vec3::Y * 1.7, 0.48, 0.16, WARM);
        self.ring(1.17, 1.43, 0.12, 0.11, CERAMIC);
        self.ring(1.13, 1.51, 0.04, 0.04, ICE);
        self.antenna(Vec3::Y * 1.86, 1.56);
    }
}

pub fn structure(kind: Kind) -> Mesh {
    let mut y = Yard::default();
    match kind {
        Kind::Frontend => y.array(),
        Kind::Backend => y.core(),
        Kind::Database => y.archive(),
        Kind::Module => y.relay(),
    };
    y.finish()
}

pub fn habitat() -> Mesh {
    let mut y = Yard::default();
    for i in 0..20 {
        let a = i as f32 * TAU / 20.;
        y.block(polar(3.93, 0., a), Vec3::new(0.94, 0.2, 0.49), a, CERAMIC);
        y.block(polar(3.93, 0.12, a), Vec3::new(0.55, 0.05, 0.29), a, STEEL);
        y.block(
            polar(4.18, 0., a),
            Vec3::new(0.72, 0.058, 0.025),
            a,
            if i % 5 == 0 { WARM } else { ICE },
        );
    }
    y.finish()
}

pub fn shuttle() -> Mesh {
    let mut y = Yard::default();
    y.block(Vec3::ZERO, Vec3::new(0.16, 0.1, 0.45), 0., CERAMIC);
    y.block(
        Vec3::new(0., 0.048, -0.08),
        Vec3::new(0.12, 0.06, 0.18),
        0.,
        GLASS,
    );
    for side in [-1., 1.] {
        y.block(
            Vec3::new(0.13 * side, 0., 0.085),
            Vec3::new(0.07, 0.055, 0.32),
            0.57 * side,
            SILVER,
        );
        y.block(
            Vec3::new(0.08 * side, 0., 0.24),
            Vec3::new(0.042, 0.043, 0.13),
            0.,
            ICE,
        );
    }
    y.finish()
}

/// A gently rising orbital transit lane. The same path positions passing craft.
#[derive(Clone, Copy, Component)]
pub struct Lane(pub Vec3, pub Vec3);

impl Lane {
    pub fn at(self, t: f32) -> Vec3 {
        let direction = self.1 - self.0;
        let arc = direction.cross(Vec3::Y).normalize_or_zero() * 0.8 + Vec3::Y * 1.1;
        self.0.lerp(self.1, t) + arc * (4. * t * (1. - t))
    }

    pub fn mesh(self) -> Mesh {
        let mut yard = Yard::default();
        for i in 0..32 {
            let a = self.at(i as f32 / 32.);
            let b = self.at((i + 1) as f32 / 32.);
            yard.beam(a, b, 0.066, 0.044, ICE);
            let base = Vec3::NEG_Y * 0.094;
            yard.beam(a + base, b + base, 0.15, 0.085, STEEL);
            if i % 2 == 0 {
                yard.beam(a + base, b.lerp(a, 0.65) + base, 0.19, 0.105, SILVER);
            }
        }
        yard.finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_classes_produce_bounded_models() {
        for kind in Kind::ALL {
            let mesh = structure(kind);
            assert!((1000..100_000).contains(&mesh.count_vertices()));
            assert_eq!(mesh.indices().unwrap().len() % 3, 0);
        }
    }
    #[test]
    fn transit_lanes_reach_both_endpoints_even_when_vertical() {
        for end in [Vec3::X * 6., Vec3::Y * 10., Vec3::NEG_Z * 12.] {
            let lane = Lane(Vec3::ZERO, end);
            assert_eq!(lane.at(0.), Vec3::ZERO);
            assert_eq!(lane.at(1.), end);
            assert!(lane.at(0.5).is_finite());
            assert!(lane.mesh().count_vertices() > 0);
        }
    }
}
