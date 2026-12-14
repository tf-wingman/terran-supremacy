//! Procedural hard-surface models. Each rigid assembly is a single indexed mesh,
//! shared by every instance of its class, including construction previews.
mod backend;
mod data;
mod fittings;
mod frontend;
mod routes;
pub use backend::{habitat, ring_socket};
use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
pub use data::vault_socket;
pub use fittings::fitting;
pub use frontend::wing_socket;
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
const PHOTOVOLTAIC: Paint = [0., 0., 0., -2.];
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
    /// Shared adapter for a module roof, with landing guides and a turntable.
    fn plinth(&mut self) {
        self.panel(Vec3::Y * 0.455, Vec3::new(1.21, 0.069, 0.87), GRAPHITE);
        for side in [-1., 1.] {
            self.panel(
                Vec3::new(side * 0.479, 0.5, 0.),
                Vec3::new(0.19, 0.087, 0.938),
                BRASS,
            );
            self.panel(
                Vec3::new(side * 0.485, 0.55, 0.),
                Vec3::new(0.14, 0.036, 0.38),
                STEEL,
            );
            self.panel(
                Vec3::new(side * 0.485, 0.58, 0.133),
                Vec3::new(0.075, 0.025, 0.064),
                ICE,
            );
        }
        self.lathe(
            Vec3::Y * 0.5,
            &[
                (0.005, 0.062, STEEL),
                (0.309, 0.062, CERAMIC),
                (0.369, 0.032, GRAPHITE),
                (0.391, -0.033, GRAPHITE),
                (0.005, -0.05, GRAPHITE),
            ],
            12,
        );
    }
}

pub fn structure(kind: Kind, count: usize) -> Mesh {
    let mut y = Yard::default();
    match kind {
        Kind::Frontend => frontend::terminal(&mut y, count),
        Kind::Backend => backend::track(&mut y, count),
        Kind::Database => data::archive(&mut y, count),
    };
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
        for n in 0..=station::MAX_MODULES {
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
        for n in 0..=station::MAX_MODULES {
            let mesh = structure(Kind::Frontend, n);
            let extent = Vec3::from(Kind::Frontend.clearance(n));
            for &p in mesh
                .attribute(Mesh::ATTRIBUTE_POSITION)
                .unwrap()
                .as_float3()
                .unwrap()
            {
                assert!(
                    Vec3::from(p).abs().cmple(extent).all(),
                    "{p:?} outside {extent:?}"
                );
            }
            if n == 0 {
                continue;
            }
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
            let r = station::ring_radius(n);
            assert!((outer - r).abs() < 1.);
            for (mesh, q) in [
                (
                    structure(Kind::Backend, n),
                    Quat::from_rotation_x(-station::RING_TILT),
                ),
                (mesh, Quat::IDENTITY),
            ] {
                for &v in mesh
                    .attribute(Mesh::ATTRIBUTE_POSITION)
                    .unwrap()
                    .as_float3()
                    .unwrap()
                {
                    let p = q * Vec3::from(v);
                    assert!(
                        p.x.hypot(p.z) > r - 1.,
                        "Part intrudes on the aperture at {p}"
                    );
                }
            }
        }
    }

    #[test]
    fn transit_lanes_reach_both_endpoints_even_when_vertical() {
        for end in [Vec3::X * 6., Vec3::Y * 10., Vec3::NEG_Z * 12.] {
            let lane = Lane(Vec3::ZERO, end, Relation::Uses);
            let mesh = lane.mesh();
            let points = mesh
                .attribute(Mesh::ATTRIBUTE_POSITION)
                .unwrap()
                .as_float3()
                .unwrap();
            for target in [Vec3::ZERO, end] {
                assert!(
                    points
                        .iter()
                        .any(|&p| Vec3::from(p).distance(target) < 0.01)
                );
            }
        }
    }
}
