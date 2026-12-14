//! Procedural hard-surface models. Each rigid assembly is a single indexed mesh,
//! shared by every instance of its class, including construction previews.
mod fittings;
mod routes;
use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
pub use fittings::fitting;
pub use routes::{Dock, Route, joint};
use station::{Kind, Relation};
use std::f32::consts::{FRAC_PI_2, PI, TAU};

type Paint = [f32; 4];
// RGB is linear albedo, W controls emission in hull.wgsl.
const CERAMIC: Paint = [0.57, 0.50, 0.39, 0.];
const SILVER: Paint = [0.26, 0.25, 0.24, 0.];
const STEEL: Paint = [0.11, 0.16, 0.24, 0.];
const GRAPHITE: Paint = [0.029, 0.047, 0.083, 0.];
const GLASS: Paint = [0.014, 0.065, 0.12, -1.];
const BRASS: Paint = [1.0, 0.63, 0.058, 0.];
const ICE: Paint = [0.055, 0.91, 0.95, 3.4];
const WARM: Paint = [1., 0.62, 0.084, 4.];
const BLUE: Paint = [0.02, 0.46, 0.62, 2.6];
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
        self.face(&[a, b, c, d], paint)
    }
    // Convex polygon, wound counterclockwise from outside the hull.
    fn face(&mut self, points: &[Vec3], paint: Paint) {
        let start = self.pos.len() as u32;
        let a = points[0];
        let n = (points[1] - a)
            .cross(points[points.len() - 1] - a)
            .normalize_or_zero();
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
        for p in points {
            self.uv.push(match axis {
                0 => [p.z, p.y],
                1 => [p.x, p.z],
                _ => [p.x, p.y],
            });
            self.pos.push(p.to_array());
            self.normals.push(n.to_array());
            self.colors.push(paint);
        }
        for i in 1..points.len() as u32 - 1 {
            self.indices.extend([start, start + i, start + i + 1]);
        }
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
    /// Carry a clockwise cross section along a path. The paint at each
    /// vertex coats the edge to its successor. Optional caps require a convex section.
    fn sweep(
        &mut self,
        section: &[(f32, f32, Paint)],
        steps: usize,
        caps: Option<Paint>,
        point: impl Fn(f32, f32, f32) -> Vec3,
    ) {
        let mut row = section
            .iter()
            .map(|&(r, h, _)| point(0., r, h))
            .collect::<Vec<_>>();
        if let Some(color) = caps {
            row.reverse();
            self.face(&row, color);
            row.reverse();
        }
        let mut next = Vec::with_capacity(row.len());
        for i in 1..=steps {
            let t = i as f32 / steps as f32;
            next.extend(section.iter().map(|&(r, h, _)| point(t, r, h)));
            for (a, &(_, _, paint)) in section.iter().enumerate() {
                let b = (a + 1) % section.len();
                self.quad(row[a], row[b], next[b], next[a], paint);
            }
            std::mem::swap(&mut next, &mut row);
            next.clear();
        }
        if let Some(color) = caps {
            self.face(&row, color);
        }
    }
    fn lathe(&mut self, center: Vec3, profile: &[(f32, f32, Paint)], n: usize) {
        self.sweep(profile, n, None, |t, r, h| center + polar(r, h, t * TAU));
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
            192,
        );
    }
    /// Build an assembly in local space and orient its complete skin together.
    fn mount(&mut self, p: Vec3, q: Quat, detail: impl FnOnce(&mut Self)) {
        let first = self.pos.len();
        detail(self);
        for v in &mut self.pos[first..] {
            *v = (p + q * Vec3::from(*v)).into()
        }
        for v in &mut self.normals[first..] {
            *v = (q * Vec3::from(*v)).into()
        }
    }
    fn panel(&mut self, p: Vec3, size: Vec3, c: Paint) {
        self.block(p, size, 0., c)
    }
    fn rib(&mut self, p: Vec3, r: f32, h: f32, c: Paint) {
        self.lathe(
            p,
            &[
                (0.01, h * 0.5, c),
                (r * 0.87, h * 0.5, c),
                (r, h * 0.23, c),
                (r, -h * 0.23, c),
                (r * 0.87, -h * 0.5, c),
                (0.01, -h * 0.5, c),
            ],
            16,
        );
    }
    /// Pressure shell with a chamfered octagonal cross section along X.
    fn cabin(&mut self, p: Vec3, size: Vec3, skin: Paint) {
        let path = [
            (0.51, 1.),
            (1., 0.48),
            (1., -0.55),
            (0.55, -1.),
            (-0.55, -1.),
            (-1., -0.55),
            (-1., 0.48),
            (-0.51, 1.),
        ];
        let point = |x: f32, i: usize| {
            let (z, y) = path[i % 8];
            p + Vec3::new(x, y, z) * size * 0.5
        };
        for i in 0..8 {
            self.quad(
                point(-1., i),
                point(-1., i + 1),
                point(1., i + 1),
                point(1., i),
                skin,
            );
        }
        for end in [-1., 1.] {
            let x = end * size.x * 0.5;
            self.panel(
                p + Vec3::X * x,
                Vec3::new(0.014, size.y * 0.95, size.z * 0.50),
                STEEL,
            );
            self.panel(
                p + Vec3::X * x,
                Vec3::new(0.015, size.y * 0.50, size.z * 0.97),
                GRAPHITE,
            );
        }
    }
    fn lock(&mut self, p: Vec3, r: f32) {
        for (h, radius, depth, c) in [
            (0., 1., 0.36, STEEL),
            (0.22, 0.94, 0.11, CERAMIC),
            (0.31, 0.83, 0.13, GRAPHITE),
            (0.38, 0.82, 0.035, BRASS),
            (0.42, 0.77, 0.07, SILVER),
            (0.46, 0.60, 0.037, GRAPHITE),
            (0.49, 0.46, 0.04, GLASS),
            (0.52, 0.23, 0.04, STEEL),
        ] {
            self.drum(p + Vec3::Y * (h * r), radius * r, depth * r, c);
        }
        for i in 0..8 {
            let a = i as f32 * PI / 4.;
            self.block(
                p + polar(0.75 * r, 0.47 * r, a),
                Vec3::new(0.18, 0.08, 0.21) * r,
                a,
                if i % 2 == 0 { WARM } else { STEEL },
            );
        }
    }
    fn girder(&mut self, start: Vec3, end: Vec3, r: f32, bays: usize) {
        let d = end - start;
        let side = d.normalize().cross(Vec3::Y) * r;
        let up = Vec3::Y * r * 0.86;
        let t = r * 0.18;
        for sign in [-1., 1.] {
            for h in [-1., 1.] {
                let off = side * sign + up * h;
                self.beam(start + off, end + off, t, t, SILVER);
            }
            for j in 0..bays {
                let a = start + d * (j as f32 / bays as f32);
                let b = a + d / bays as f32;
                let v = if j % 2 == 0 { 1. } else { -1. };
                self.beam(
                    a + side * sign + up * v,
                    b + side * sign - up * v,
                    t * 0.6,
                    t * 0.6,
                    STEEL,
                );
                self.beam(
                    a + up * sign + side * v,
                    b + up * sign - side * v,
                    t * 0.55,
                    t * 0.55,
                    SILVER,
                );
            }
        }
    }
    fn radiators(&mut self, p: Vec3, count: i32, width: f32) {
        let step = width / count as f32;
        self.panel(p, Vec3::new(width, 0.11, 0.54), GRAPHITE);
        for i in 0..count {
            let pos = p + Vec3::X * ((i as f32 + 0.5) * step - width * 0.5);
            self.slab(
                pos + Vec3::Y * 0.105,
                Vec3::new(0.024, 0.24, 0.5),
                Quat::from_rotation_z(-0.49),
                SILVER,
            );
        }
    }
    /// A pressurized sector of the centrifuge with utility runs and a docking collar.
    fn coupling(&mut self) {
        self.cabin(Vec3::ZERO, Vec3::new(4.40, 1.38, 2.07), STEEL);
        self.cabin(Vec3::NEG_Y * 0.10, Vec3::new(2.78, 1.41, 2.31), GRAPHITE);
        for side in [-1., 1.] {
            self.mount(Vec3::new(1.53 * side, 0., 0.), Quat::IDENTITY, |y| {
                y.cabin(Vec3::ZERO, Vec3::new(0.72, 1.59, 2.36), CERAMIC);
                y.cabin(Vec3::X * (0.26 * side), Vec3::new(0.13, 1.62, 2.39), BRASS);
                y.panel(Vec3::Y * 0.80, Vec3::new(0.27, 0.025, 0.72), STEEL);
            });
            self.panel(
                Vec3::new(0., 0.01, side * 1.16),
                Vec3::new(2.21, 0.52, 0.04),
                GLASS,
            );
            for i in [-1., 0., 1.] {
                self.panel(
                    Vec3::new(i * 0.74, 0.02, side * 1.19),
                    Vec3::new(0.06, 0.67, 0.12),
                    SILVER,
                );
            }
            self.panel(
                Vec3::new(0., 0.315, side * 1.164),
                Vec3::new(1.98, 0.032, 0.048),
                WARM,
            );
        }
        self.lock(Vec3::Y * 0.66, 0.68);
        self.radiators(Vec3::new(0.76, 0.72, 0.), 9, 0.68);
        self.mount(Vec3::Y * -0.8, Quat::from_rotation_x(PI), |y| {
            y.lock(Vec3::ZERO, 0.55)
        });
    }

    fn service_module(&mut self) {
        self.cabin(Vec3::ZERO, Vec3::new(4.24, 1.84, 2.77), GRAPHITE);
        self.cabin(Vec3::ZERO, Vec3::new(2.46, 1.95, 2.85), STEEL);
        for side in [-1., 1.] {
            for x in [0.62, 1.65] {
                self.cabin(
                    Vec3::X * (x * side),
                    Vec3::new(if x < 1. { 0.45 } else { 0.67 }, 2., 2.96),
                    CERAMIC,
                );
            }
            self.panel(
                Vec3::new(0., 0., side * 1.49),
                Vec3::new(3.2, 0.64, 0.08),
                GLASS,
            );
            self.panel(
                Vec3::new(0., 0.39, side * 1.52),
                Vec3::new(3.55, 0.13, 0.13),
                SILVER,
            );
            self.panel(
                Vec3::new(0., -0.39, side * 1.52),
                Vec3::new(3.4, 0.075, 0.09),
                BRASS,
            );
            for x in -3..=3 {
                self.panel(
                    Vec3::new(x as f32 * 0.52, 0., side * 1.553),
                    Vec3::new(0.051, 0.76, 0.07),
                    STEEL,
                );
            }
            self.panel(
                Vec3::new(1.86 * side, 0.9, 0.),
                Vec3::new(0.07, 0.28, 0.83),
                BRASS,
            );
            self.panel(
                Vec3::new(1.84 * side, 1.10, 0.),
                Vec3::new(0.08, 0.09, 0.15),
                RED,
            );
            self.mount(
                Vec3::new(side * 1.8, 0., 0.),
                Quat::from_rotation_z(-side * FRAC_PI_2),
                |y| y.lock(Vec3::ZERO, 0.81),
            );
        }
        self.lock(Vec3::Y * 0.98, 0.72);
        self.mount(Vec3::new(0., -0.93, 0.), Quat::from_rotation_x(PI), |y| {
            y.lock(Vec3::ZERO, 0.58)
        });
    }

    /// Magnetically confined axial engine with nested hot throats and coolant manifolds.
    fn core(&mut self) {
        for (h, r, d, c) in [
            (0., 1.85, 1.23, GRAPHITE),
            (0., 1.93, 0.64, GLASS),
            (0.67, 1.96, 0.21, CERAMIC),
            (0.84, 1.84, 0.2, STEEL),
            (1.02, 1.36, 0.18, BRASS),
            (1.12, 1.25, 0.23, GRAPHITE),
            (1.27, 1.08, 0.14, SILVER),
            (1.36, 0.88, 0.13, STEEL),
            (1.44, 0.76, 0.04, ICE),
            (1.48, 0.69, 0.09, GRAPHITE),
            (1.55, 0.5, 0.16, BLUE),
            (1.67, 0.28, 0.045, PEARL),
            (-0.73, 1.95, 0.2, CERAMIC),
            (-1.08, 1.52, 0.57, STEEL),
            (-1.54, 1.23, 0.42, GRAPHITE),
            (-1.8, 1.32, 0.12, WARM),
            (-1.92, 1.42, 0.16, STEEL),
            (-2.05, 1.17, 0.12, BLUE),
            (-2.14, 0.88, 0.08, ICE),
        ] {
            self.drum(Vec3::Y * h, r, d, c)
        }
        for i in 0..16 {
            let a = i as f32 * TAU / 16.;
            let armor = if i % 4 == 1 { BRASS } else { CERAMIC };
            self.mount(Vec3::ZERO, Quat::from_rotation_y(a), |y| {
                y.panel(Vec3::new(0., 0., 1.96), Vec3::new(0.17, 1.52, 0.19), armor);
                y.panel(
                    Vec3::new(0., 0.91, 1.59),
                    Vec3::new(0.29, 0.21, 0.49),
                    armor,
                );
                y.beam(
                    Vec3::new(0., 0.85, 1.9),
                    Vec3::new(0., 1.33, 1.03),
                    0.084,
                    0.10,
                    SILVER,
                );
                y.panel(
                    Vec3::new(0., 1.12, 1.57),
                    Vec3::new(0.15, 0.095, 0.21),
                    if i % 4 == 0 { WARM } else { STEEL },
                );
                y.beam(
                    Vec3::new(0., -0.82, 1.78),
                    Vec3::new(0., -1.89, 1.26),
                    0.09,
                    0.11,
                    BRASS,
                );
                if i % 2 == 0 {
                    y.rib(Vec3::new(0., -1.32, 1.53), 0.22, 0.89, SILVER);
                    y.drum(Vec3::new(0., -1.8, 1.53), 0.11, 0.06, ICE);
                    y.panel(Vec3::new(0., 0., 2.12), Vec3::new(0.11, 0.08, 0.07), WARM);
                }
            });
        }
        self.ring(1.89, 0.45, 0.12, 0.03, ICE);
        self.ring(1.92, -0.45, 0.16, 0.03, WARM);
        for i in 0..4 {
            let a = i as f32 * FRAC_PI_2;
            self.mount(
                radial(a) * 1.97,
                Quat::from_rotation_y(a) * Quat::from_rotation_x(FRAC_PI_2),
                |y| y.lock(Vec3::ZERO, 0.65),
            );
        }
    }

    /// A common glazed cabin and gold docking bands join each module to its service.
    fn section(&mut self) {
        self.cabin(Vec3::ZERO, Vec3::new(1.76, 0.58, 0.91), STEEL);
        self.cabin(Vec3::ZERO, Vec3::new(1.32, 0.66, 1.04), GRAPHITE);
        for side in [-1., 1.] {
            self.cabin(
                Vec3::X * (side * 0.65),
                Vec3::new(0.23, 0.71, 1.07),
                CERAMIC,
            );
            self.cabin(
                Vec3::X * (side * 0.736),
                Vec3::new(0.054, 0.75, 1.09),
                BRASS,
            );
            let window = Vec3::Z * (side * 0.525);
            self.panel(window, Vec3::new(1.05, 0.24, 0.022), GLASS);
            self.panel(window + Vec3::Y * 0.135, Vec3::new(1.03, 0.021, 0.04), WARM);
            self.panel(
                window + Vec3::X * (side * 0.15),
                Vec3::new(0.047, 0.32, 0.051),
                SILVER,
            );
        }
        self.drum(Vec3::Y * 0.335, 0.37, 0.075, BRASS);
    }

    fn array(&mut self, count: usize) {
        self.service_module();
        let step = station::WING_PITCH / 2.;
        let tip = 5.62 + count as f32 * step;
        for side in [-1., 1.] {
            self.mount(Vec3::ZERO, Quat::from_rotation_y(side * FRAC_PI_2), |y| {
                y.girder(Vec3::Z * 2.1, Vec3::Z * tip, 0.14, 8 + 2 * count);
                for sign in [-1., 1.] {
                    for j in 0..(4 + count) {
                        let inner = j < count;
                        let length = if inner { 1.45 } else { 2.08 };
                        let z = if inner {
                            2.10 + (j as f32 + 0.5) * step
                        } else {
                            tip - 0.88 * ((j - count) as f32 + 0.5)
                        };
                        let center = Vec3::new(sign * (0.26 + 0.5 * length), 0., z);
                        y.mount(center, Quat::from_rotation_z(0.31 * sign), |y| {
                            y.panel(Vec3::ZERO, Vec3::new(length, 0.08, 0.854), BRASS);
                            y.panel(
                                Vec3::ZERO,
                                Vec3::new(length - 0.07, 0.095, 0.79),
                                [0., 0., 0., -2.],
                            );
                        });
                    }
                }
                y.panel(Vec3::Z * tip, Vec3::splat(0.115), ICE);
            });
            self.mount(
                Vec3::new(1.14 * side, 0.88, 0.15),
                Quat::from_rotation_x(FRAC_PI_2),
                |y| {
                    y.drum(Vec3::ZERO, 0.32, 2.8, STEEL);
                    for z in [-1.26, -0.6, 0.62, 1.24] {
                        y.drum(Vec3::Y * z, 0.36, 0.12, CERAMIC)
                    }
                    y.drum(Vec3::Y * 1.44, 0.24, 0.09, ICE);
                },
            );
            let p = Vec3::new(side * 0.83, 0.14, 1.44);
            self.girder(p, p + Vec3::Z * 1.77, 0.09, 6);
            self.panel(p + Vec3::Z * 1.77, Vec3::new(0.19, 0.22, 0.16), WARM);
        }
        if count > 0 {
            let half = step * count as f32;
            let p = Vec3::new(0., 0.14, 2.45);
            self.girder(p - Vec3::X * half, p + Vec3::X * half, 0.16, 4 * count);
            for i in 0..count {
                let socket = wing_socket(count, i).translation;
                self.mount(socket - Vec3::Y * 0.37, Quat::IDENTITY, Yard::section);
                self.beam(
                    socket - Vec3::Y * 0.6,
                    Vec3::new(socket.x, 0., 0.),
                    0.11,
                    0.12,
                    STEEL,
                );
            }
        }
        self.radiators(Vec3::new(0., 0.99, -0.83), 17, 1.46);
    }

    /// Each storage deck hangs below the pressurized archive. Alternate the
    /// service bays to keep the equipment clear of the neighboring deck.
    fn vault(&mut self, count: usize) {
        let top = station::DECK_PITCH * count as f32 * 0.5;
        self.mount(Vec3::Y * top, Quat::IDENTITY, Yard::archive);
        for i in 0..count {
            let socket = vault_socket(count, i);
            let outward = socket.rotation * Vec3::Y;
            let center = Vec3::Y * socket.translation.y;
            self.mount(center, Quat::IDENTITY, |y| {
                y.lathe(
                    Vec3::ZERO,
                    &[
                        (0.005, 0.65, STEEL),
                        (1.13, 0.65, STEEL),
                        (1.54, 0.51, CERAMIC),
                        (1.54, 0.37, BRASS),
                        (1.41, 0.29, GLASS),
                        (1.41, -0.17, ICE),
                        (1.44, -0.21, GRAPHITE),
                        (1.52, -0.34, STEEL),
                        (1.56, -0.42, BRASS),
                        (1.56, -0.49, STEEL),
                        (1.14, -0.64, GRAPHITE),
                        (0.005, -0.64, GRAPHITE),
                    ],
                    24,
                );
                for j in 0..12 {
                    let angle = j as f32 * TAU / 12.;
                    y.mount(polar(1.47, 0., angle), Quat::from_rotation_y(angle), |y| {
                        y.panel(Vec3::ZERO, Vec3::new(0.16, 0.92, 0.24), STEEL);
                        y.panel(
                            Vec3::Z * 0.13,
                            Vec3::new(0.081, 0.72, 0.073),
                            if j % 3 == 0 { BRASS } else { SILVER },
                        );
                        y.panel(
                            Vec3::new(0., 0.23, 0.177),
                            Vec3::new(0.078, 0.09, 0.027),
                            WARM,
                        );
                    });
                }
                for j in -1..=1 {
                    let tank =
                        -outward * (if j == 0 { 1.8 } else { 1.64 }) + Vec3::Z * (j as f32 * 0.63);
                    y.rib(tank, 0.292, 1.12, if j == 0 { BRASS } else { CERAMIC });
                    for h in [-0.34, 0.34] {
                        y.drum(tank + Vec3::Y * h, 0.309, 0.1, GRAPHITE);
                    }
                    y.drum(tank, 0.302, 0.034, BLUE);
                }
                y.panel(-outward * 1.4, Vec3::new(0.54, 0.53, 1.87), GRAPHITE);
            });
            self.mount(
                socket.translation - outward * 0.37,
                socket.rotation,
                Yard::section,
            );
        }
    }

    fn archive(&mut self) {
        self.service_module();
        for row in 0..6 {
            let x = (row as f32 - 2.5) * 0.61;
            self.mount(
                Vec3::new(x, 1.29, 0.),
                Quat::from_rotation_x(FRAC_PI_2),
                |y| {
                    y.rib(
                        Vec3::ZERO,
                        0.287,
                        2.27,
                        if row % 3 == 0 { BRASS } else { CERAMIC },
                    );
                    for z in [-0.94, -0.51, 0.51, 0.94] {
                        y.drum(Vec3::Y * z, 0.311, 0.09, GRAPHITE)
                    }
                    for side in [-1., 1.] {
                        y.drum(Vec3::Y * (1.15 * side), 0.23, 0.12, STEEL);
                        y.drum(
                            Vec3::Y * (1.21 * side),
                            0.12,
                            0.044,
                            if row % 2 == 0 { WARM } else { ICE },
                        );
                    }
                },
            )
        }
        for z in [-0.53, 0.53] {
            self.panel(Vec3::new(0., 1.61, z), Vec3::new(3.94, 0.08, 0.18), STEEL);
        }
        for x in [-1.18, 1.18] {
            self.radiators(Vec3::new(x, -1.1, 0.), 10, 1.25)
        }
    }
}
pub fn vault_socket(count: usize, index: usize) -> Transform {
    let h = (count as f32 * 0.5 - index as f32 - 0.5) * station::DECK_PITCH - 1.35;
    let side = if index.is_multiple_of(2) { 1. } else { -1. };
    Transform::from_xyz(side * 2.05, h, 0.)
        .with_rotation(Quat::from_rotation_z(-side * FRAC_PI_2) * Quat::from_rotation_y(FRAC_PI_2))
}

pub fn wing_socket(count: usize, index: usize) -> Transform {
    let x = (index as f32 + 0.5 - count as f32 * 0.5) * station::WING_PITCH;
    Transform::from_xyz(x, 0.86, 2.45)
}

pub fn structure(kind: Kind, count: usize) -> Mesh {
    let mut y = Yard::default();
    match kind {
        Kind::Frontend => y.array(count),
        Kind::Backend => y.core(),
        Kind::Database => y.vault(count),
    };
    y.finish()
}

// Nine structural sections and one additional sector per software module.
// The rail radius changes, while pressure shells, windows and fittings keep
// their dimensions. This assembly uses the smaller centrifuge drawing units.
const RING_SCALE: f32 = 0.32;
const FIXED_SECTORS: usize = 9;

pub fn ring_socket(count: usize, index: usize) -> Transform {
    let total = FIXED_SECTORS + count;
    let sector = index * total / count;
    let a = sector as f32 * TAU / total as f32;
    Transform::from_translation(polar(station::ring_radius(count), 0.32, a))
        .with_rotation(Quat::from_rotation_y(a))
}

pub fn habitat(count: usize) -> Mesh {
    let r = station::ring_radius(count) / RING_SCALE;
    let sectors = FIXED_SECTORS + count;
    let pitch = TAU / sectors as f32;
    let mut y = Yard::default();
    for (offset, h, w, d, c) in [
        (-1.32, -0.27, 0.69, 0.39, GRAPHITE),
        (-1.83, -0.02, 0.18, 0.15, STEEL),
        (-1.98, 0.01, 0.063, 0.037, ICE),
        (-1.79, 0.014, 0.046, 0.027, ICE),
        (-1.54, 0.01, 0.108, 0.08, BRASS),
        (-1.97, -0.21, 0.09, 0.06, WARM),
        (1.42, -0.58, 0.17, 0.13, STEEL),
        (1.39, -0.49, 0.081, 0.033, WARM),
        (-0.06, -0.91, 0.37, 0.38, STEEL),
        (0., -1.11, 0.08, 0.08, BRASS),
    ] {
        y.ring(r + offset, h, w, d, c);
    }
    for i in 0..5 {
        y.mount(
            Vec3::ZERO,
            Quat::from_rotation_y(i as f32 * TAU / 5.),
            |y| {
                let end = r - 1.74;
                y.girder(
                    Vec3::new(0., -0.45, 1.42),
                    Vec3::new(0., -0.45, end),
                    0.27,
                    (end * 1.5) as usize,
                );
                y.beam(
                    Vec3::new(0., -0.23, 1.4),
                    Vec3::new(0., -0.23, end),
                    0.36,
                    0.32,
                    GRAPHITE,
                );
                for k in [-1., 1.] {
                    y.beam(
                        Vec3::new(k * 0.21, -0.073, 1.5),
                        Vec3::new(k * 0.21, -0.073, end),
                        0.036,
                        0.045,
                        ICE,
                    );
                    y.beam(
                        Vec3::new(k * 0.32, -0.62, end * 0.45),
                        Vec3::new(k * 1.75, -0.62, end + 0.2),
                        0.13,
                        0.13,
                        STEEL,
                    );
                }
                for j in 2..end as usize {
                    y.panel(
                        Vec3::new(0., -0.14, j as f32 + 0.5),
                        Vec3::new(0.35, 0.16, 0.79),
                        CERAMIC,
                    );
                }
            },
        );
    }
    for i in 0..sectors {
        let a = i as f32 * pitch;
        // A chord keeps the end of each tunnel attached to both neighbors.
        let chord = r * (pitch * 0.5).cos();
        y.mount(
            polar(chord, 0., a + pitch * 0.5),
            Quat::from_rotation_y(a + pitch * 0.5),
            |y| {
                y.mount(Vec3::ZERO, Quat::from_rotation_z(FRAC_PI_2), |y| {
                    y.drum(Vec3::ZERO, 0.62, 2.55, GRAPHITE);
                    for j in -3..=3 {
                        y.drum(
                            Vec3::Y * (j as f32 * 0.18),
                            0.672,
                            0.087,
                            if j == 0 { WARM } else { SILVER },
                        );
                    }
                });
                for k in [-1., 1.] {
                    let p = Vec3::Z * k * 0.89;
                    y.girder(p - Vec3::X * 1.45, p + Vec3::X * 1.45, 0.21, 6);
                    y.panel(p + Vec3::Y * 0.23, Vec3::new(2.15, 0.062, 0.064), BRASS);
                }
                y.panel(
                    Vec3::new(0., -0.36, -0.68),
                    Vec3::new(0.42, 0.32, 2.5),
                    STEEL,
                );
                y.panel(
                    Vec3::new(0., -0.31, 1.35),
                    Vec3::new(0.31, 0.43, 1.12),
                    SILVER,
                );
                y.panel(Vec3::new(0., -0.06, 1.82), Vec3::splat(0.083), RED);
            },
        );
        y.mount(polar(r, 0., a), Quat::from_rotation_y(a), |y| {
            for k in [-1., 1.] {
                y.girder(
                    Vec3::new(k * 0.86, -0.36, -1.93),
                    Vec3::new(k * 0.86, -0.36, 1.25),
                    0.13,
                    5,
                );
                y.panel(
                    Vec3::new(k * 1.03, -0.47, 1.35),
                    Vec3::new(0.23, 0.34, 0.55),
                    BRASS,
                );
                y.panel(
                    Vec3::new(k * 1.03, -0.45, 1.68),
                    Vec3::new(0.16, 0.15, 0.11),
                    WARM,
                );
            }
            y.coupling();
        });
    }
    y.finish().scaled_by(Vec3::splat(RING_SCALE))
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

/// The pressure corridor follows the declared dependency, including vertical spans.
/// Its local Y coordinate measures distance from the source for the running lights.
#[derive(Clone, Copy)]
pub struct Lane(pub Vec3, pub Vec3, pub Relation);

impl Lane {
    pub fn mesh(self) -> Mesh {
        let mut y = Yard::default();
        let delta = self.1 - self.0;
        let len = delta.length();
        let mut strip = match self.2 {
            Relation::Uses => ICE,
            Relation::Reads => [0.1, 0.4, 1., 0.],
            Relation::Writes => WARM,
            Relation::Publishes => [0.83, 0.21, 1., 0.],
        };
        strip[3] = -3.;
        {
            let mid = Vec3::Y * len * 0.5;
            y.drum(mid, 0.365, len, GRAPHITE);
            let count = (len / 1.36).round().clamp(1., 32.) as i32;
            let step = len / count as f32;
            for i in 1..count {
                let p = Vec3::Y * (i as f32 * step);
                y.rib(p, 0.565, 0.34, STEEL);
                y.drum(p, 0.57, 0.105, if i % 3 == 0 { BRASS } else { CERAMIC });
                y.drum(p + Vec3::Y * 0.23, 0.407, 0.049, WARM);
            }
            for j in 0..4 {
                y.mount(
                    Vec3::ZERO,
                    Quat::from_rotation_y(j as f32 * FRAC_PI_2),
                    |y| {
                        y.panel(mid + Vec3::Z * 0.56, Vec3::new(0.24, len, 0.13), STEEL);
                        y.panel(mid + Vec3::Z * 0.636, Vec3::new(0.135, len, 0.055), strip);
                        y.panel(
                            mid + Vec3::new(0.43, 0., 0.43),
                            Vec3::new(0.092, len, 0.092),
                            SILVER,
                        );
                        for i in 0..count {
                            let p = Vec3::Y * (i as f32 * step);
                            let a = p + Vec3::Z * 0.535;
                            let b = p + Vec3::new(0.43, step * 0.5, 0.43);
                            let c = a + Vec3::Y * step;
                            y.beam(a, b, 0.066, 0.071, CERAMIC);
                            y.beam(b, c, 0.066, 0.071, BRASS);
                            y.beam(b, p + Vec3::X * 0.535, 0.061, 0.061, SILVER);
                            y.beam(b, p + Vec3::X * 0.535 + Vec3::Y * step, 0.061, 0.061, STEEL);
                        }
                    },
                )
            }
        }
        y.finish()
            .scaled_by(Vec3::new(0.49, 1., 0.49))
            .rotated_by(Quat::from_rotation_arc(Vec3::Y, delta / len))
            .translated_by(self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn swept_section_closes_both_ends_with_outward_normals() {
        let mut yard = Yard::default();
        yard.sweep(
            &[
                (-1., 1., GLASS),
                (1., 1., STEEL),
                (1., -1., STEEL),
                (-1., -1., STEEL),
            ],
            3,
            Some(CERAMIC),
            |t, z, y| Vec3::new(t * 2. - 1., y, z),
        );
        assert_eq!(yard.indices.len(), 14 * 6);
        for (&p, &n) in yard.pos.iter().zip(&yard.normals) {
            assert!(Vec3::from(p).dot(Vec3::from(n)) > 0.99);
        }
    }

    #[test]
    fn all_classes_produce_bounded_models() {
        for kind in Kind::ALL {
            let mesh = structure(kind, 0);
            assert!((1000..100_000).contains(&mesh.count_vertices()));
            assert_eq!(mesh.indices().unwrap().len() % 3, 0);
        }
    }
    #[test]
    fn data_decks_alternate_sides_and_stay_within_the_hull() {
        for n in [1, 2, 5, station::MAX_MODULES] {
            let mesh = structure(Kind::Database, n);
            let extent = Vec3::from(Kind::Database.clearance(n));
            for p in mesh
                .attribute(Mesh::ATTRIBUTE_POSITION)
                .unwrap()
                .as_float3()
                .unwrap()
            {
                assert!(
                    Vec3::from(*p).abs().cmple(extent).all(),
                    "{p:?} outside {extent}"
                );
            }
            for i in 1..n {
                let current = vault_socket(n, i);
                let last = vault_socket(n, i - 1);
                assert!(current.translation.x * last.translation.x < 0.);
                assert!(
                    (last.translation.y - current.translation.y - station::DECK_PITCH).abs()
                        < 0.001
                );
            }
        }
    }

    #[test]
    fn wing_extensions_add_balanced_module_docks() {
        for n in 1..=station::MAX_MODULES {
            let first = wing_socket(n, 0);
            let last = wing_socket(n, n - 1);
            assert!((first.translation.x + last.translation.x).abs() < 0.001);
            assert!(
                (last.translation.x - first.translation.x - station::WING_PITCH * (n - 1) as f32)
                    .abs()
                    < 0.001
            );
        }
    }

    #[test]
    fn centrifuge_adds_real_sectors_with_each_expansion() {
        let mut vertices = 0;
        for n in [0, 1, 2, 6, station::MAX_MODULES] {
            let mesh = habitat(n);
            assert!(mesh.count_vertices() > vertices);
            vertices = mesh.count_vertices();
            let outer = mesh
                .attribute(Mesh::ATTRIBUTE_POSITION)
                .unwrap()
                .as_float3()
                .unwrap()
                .iter()
                .map(|v| v[0].hypot(v[2]))
                .fold(0.0f32, f32::max);
            assert!((outer - station::ring_radius(n)).abs() < 0.8);
        }
    }

    #[test]
    fn transit_lanes_reach_both_endpoints_even_when_vertical() {
        for end in [Vec3::X * 6., Vec3::Y * 10., Vec3::NEG_Z * 12.] {
            let lane = Lane(Vec3::ZERO, end, Relation::Uses);
            let route = Route::new(
                Dock::new(Vec3::ZERO, Kind::Frontend, 0),
                Dock::new(end, Kind::Database, 0),
            );
            assert_eq!(route.spans().next(), Some((Vec3::ZERO, end)));
            assert!(route.fly(1.).translation.is_finite());
            assert!(lane.mesh().count_vertices() > 0);
        }
    }
}
