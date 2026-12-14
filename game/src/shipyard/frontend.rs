//! A frontend is an orbital passenger terminal. Two curved concourses
//! face the approach lane. Each software module adds a complete boarding pier.
use super::*;
use station::WING_PITCH;

const PIER: f32 = 1.72;
pub fn wing_socket(count: usize, index: usize) -> Transform {
    let x = (index as f32 + 0.5 - count as f32 * 0.5) * WING_PITCH;
    Transform::from_xyz(x, 0.60, PIER)
}

pub(super) fn terminal(y: &mut Yard, count: usize) {
    let half = count as f32 * WING_PITCH * 0.5;
    for side in [-1., 1.] {
        y.concourse(side, half);
        y.interchange(count, side);
        y.mount(
            Vec3::new(side * (half + 1.24), 0., 0.),
            Quat::IDENTITY,
            |y| {
                y.arrivals(side);
            },
        );
    }
    for i in 0..count {
        let x = wing_socket(count, i).translation.x;
        y.mount(Vec3::X * x, Quat::IDENTITY, Yard::pier);
    }
    // A fixed interchange remains at the midpoint as the terminal expands.
    y.mount(
        Vec3::new(0., -0.14, -0.44),
        Quat::from_rotation_x(-FRAC_PI_2),
        |y| {
            y.lathe(
                Vec3::ZERO,
                &[
                    (0.004, 1.26, GLASS),
                    (0.35, 1.26, ICE),
                    (0.387, 1.26, GRAPHITE),
                    (0.43, 1.26, SILVER),
                    (0.522, 1.12, BRASS),
                    (0.522, 1.014, STEEL),
                    (0.438, 0.95, GLASS),
                    (0.438, 0.75, STEEL),
                    (0.56, 0.61, GRAPHITE),
                    (0.56, 0., GRAPHITE),
                    (0.01, 0., STEEL),
                ],
                20,
            );
            for j in 0..8 {
                let a = j as f32 * TAU / 8.;
                y.block(
                    polar(0.496, 0.856, a),
                    Vec3::new(0.081, 0.63, 0.102),
                    a,
                    BRASS,
                );
            }
        },
    );
}

const DECK: &[(f32, f32, Paint)] = &[
    (-0.72, 0.427, STEEL),
    (-0.36, 0.427, GRAPHITE),
    (0.24, 0.427, CERAMIC),
    (0.77, 0.328, BRASS),
    (0.954, 0.228, GRAPHITE),
    (0.955, 0.176, GLASS),
    (0.912, -0.127, WARM),
    (0.904, -0.161, STEEL),
    (0.855, -0.269, GRAPHITE),
    (0.29, -0.58, STEEL),
    (-0.51, -0.58, SILVER),
    (-0.859, -0.301, GLASS),
    (-0.859, 0.219, BRASS),
];

impl Yard {
    fn concourse(&mut self, side: f32, half: f32) {
        // Swept tips rise out of the plane of the docking spine.
        let curve = |s: f32, z: f32, h: f32| {
            let t = s.abs();
            let taper = 1. - 0.82 * t * t;
            Vec3::new(
                side * (half + 5.48 * t),
                h * taper + 1.11 * t.powi(3),
                z * taper - 2.41 * t * t,
            )
        };
        // The path always runs towards +X, including on the port side.
        let at = |t: f32| if side > 0. { t } else { 1. - t };
        self.sweep(DECK, 26, Some(STEEL), |t, z, h| curve(at(t), z, h));
        for j in 0..8 {
            let strip =
                |t: f32, z: f32, h: f32| curve((j as f32 + 0.03 + at(t) * 0.939) / 8., z, h);
            self.sweep(
                &[
                    (-0.601, 0.5, if j % 4 < 2 { CERAMIC } else { BRASS }),
                    (0.025, 0.56, STEEL),
                    (0.17, 0.45, GRAPHITE),
                    (0.17, 0.399, STEEL),
                    (-0.601, 0.398, STEEL),
                ],
                4,
                Some(GRAPHITE),
                strip,
            );
            let belt = curve(j as f32 / 8., 0.961, 0.);
            self.beam(
                belt - Vec3::Y * 0.158,
                belt + Vec3::Y * 0.18,
                0.073,
                0.066,
                STEEL,
            );
        }
        for (s, e, z, h, paint) in [
            (0., 1., 0.986, 0.252, BRASS),
            (0., 1., -0.76, 0.388, BLUE),
            (0.3, 0.99, 0.475, 0.412, PEARL),
        ] {
            for i in 0..16 {
                let a = s + (e - s) * i as f32 / 16.;
                let b = s + (e - s) * (i + 1) as f32 / 16.;
                self.beam(curve(a, z, h), curve(b, z, h), 0.042, 0.045, paint);
            }
        }
        self.panel(curve(1., 0., 0.), Vec3::new(0.128, 0.18, 0.46), STEEL);
        self.panel(curve(1., 0., 0.) + Vec3::Y * 0.123, Vec3::splat(0.086), RED);

        // Five foil sections bridge to an independent lower arc. Keep the
        // opening between the decks visible from above and from the side.
        let lower = |t: f32| {
            Vec3::new(
                side * (half + 0.93 + 4.55 * t),
                -0.913 + 2.01 * t * t,
                -3.138 + 0.717 * t * t,
            )
        };
        for k in 0..14 {
            let a = lower(k as f32 / 14.);
            let b = lower((k + 1) as f32 / 14.);
            self.beam(a, b, 0.143, 0.139, STEEL);
            self.beam(
                a + Vec3::Y * 0.071,
                b + Vec3::Y * 0.071,
                0.088,
                0.041,
                BRASS,
            );
        }
        for j in 0..5 {
            let t = j as f32 / 5.;
            let a = curve(0.244 + 0.756 * t, -0.56, -0.166);
            let b = lower(t);
            self.beam(a, b, 0.16, 0.147, SILVER);
            self.beam(
                a + Vec3::Y * 0.083,
                b + Vec3::Y * 0.083,
                0.088,
                0.032,
                if j == 0 { ICE } else { BRASS },
            );
            let axis = (b - a).normalize();
            let x = Vec3::Y.cross(axis).normalize();
            let matrix = Quat::from_mat3(&Mat3::from_cols(x, axis.cross(x), axis));
            self.mount(a.lerp(b, 0.69), matrix, |y| {
                let span = a.distance(b) * 0.54;
                for sign in [-1., 1.] {
                    let p = Vec3::X * 0.235 * sign;
                    y.panel(p, Vec3::new(0.401, 0.061, span), BRASS);
                    y.panel(p, Vec3::new(0.368, 0.074, span - 0.07), PHOTOVOLTAIC);
                }
            });
        }
    }

    fn arrivals(&mut self, side: f32) {
        // A forward gallery, one shuttle slip and illuminated guide rails on each end.
        self.sweep(
            &[
                (-0.43, 0.94, STEEL),
                (-0.31, 1., GLASS),
                (0.31, 1., BRASS),
                (0.48, 0.87, CERAMIC),
                (0.72, 0.41, GRAPHITE),
                (0.733, 0.16, GLASS),
                (0.73, -0.15, BLUE),
                (0.725, -0.196, STEEL),
                (0.55, -0.59, GRAPHITE),
                (0., -0.87, STEEL),
                (-0.56, -0.59, SILVER),
                (-0.73, -0.18, GLASS),
                (-0.73, 0.23, CERAMIC),
            ],
            18,
            Some(STEEL),
            |t, x, h| {
                let s = 0.515 + 0.56 * (t * PI).sin();
                Vec3::new(-x * s, h * s - 0.063 * (t * PI * 2.).cos(), t * 3.36 - 1.19)
            },
        );
        for j in 0..9 {
            let t = (j as f32 + 1.) / 10.;
            let s = 0.515 + 0.56 * (t * PI).sin();
            let p = Vec3::new(0., s - 0.063 * (t * PI * 2.).cos(), t * 3.36 - 1.19);
            self.slab(
                p,
                Vec3::new(0.708 * s, 0.062, 0.055),
                Quat::from_rotation_x(-0.47 * (t * PI).cos()),
                if j % 3 == 1 { BRASS } else { SILVER },
            );
        }
        for sign in [-1., 1.] {
            let rail = Vec3::new(sign * 0.488, -0.216, 2.129);
            self.panel(rail, Vec3::new(0.225, 0.292, 2.221), GRAPHITE);
            self.panel(rail + Vec3::Y * 0.145, Vec3::new(0.19, 0.083, 2.192), BRASS);
            self.panel(rail + Vec3::Y * 0.19, Vec3::new(0.043, 0.02, 2.156), ICE);
            self.panel(rail + Vec3::Z * 1.131, Vec3::new(0.158, 0.201, 0.068), WARM);
            for i in 0..4 {
                self.panel(
                    rail + Vec3::new(0., 0.016, 0.105 + i as f32 * 0.271),
                    Vec3::new(0.248, 0.31, 0.071),
                    CERAMIC,
                );
            }
        }
        self.panel(
            Vec3::new(0., -0.188, 2.238),
            Vec3::new(1.032, 0.237, 0.241),
            STEEL,
        );
        self.panel(
            Vec3::new(0., 0.141, 2.176),
            Vec3::new(0.61, 0.271, 0.03),
            GLASS,
        );
        self.panel(
            Vec3::new(0., 0.312, 2.193),
            Vec3::new(0.553, 0.034, 0.03),
            WARM,
        );
        let antenna = Vec3::new(0.867 * side, 0.155, 0.263);
        self.beam(antenna, antenna + Vec3::Y * 1.147, 0.037, 0.037, CERAMIC);
        self.panel(antenna + Vec3::Y * 1.189, Vec3::splat(0.068), RED);
    }

    fn pier(&mut self) {
        self.sweep(DECK, 1, Some(STEEL), |t, z, h| {
            Vec3::new((t - 0.5) * WING_PITCH, h, z)
        });
        self.sweep(
            &[
                (-0.432, 0.473, STEEL),
                (0.432, 0.473, BRASS),
                (0.732, 0.239, GLASS),
                (0.749, -0.108, STEEL),
                (0.594, -0.36, GRAPHITE),
                (0., -0.552, STEEL),
                (-0.592, -0.36, BRASS),
                (-0.742, -0.119, GLASS),
                (-0.73, 0.227, BRASS),
            ],
            6,
            Some(GRAPHITE),
            |t, x, h| Vec3::new(-x * (1. - 0.25 * t.powi(4)), h, 0.26 + t * 2.464),
        );
        self.mount(Vec3::new(0., 0.03, PIER), Quat::IDENTITY, Yard::plinth);
        let tip = Vec3::Z * 2.731;
        self.panel(tip, Vec3::new(0.924, 0.24, 0.043), GLASS);
        self.panel(tip + Vec3::Y * 0.158, Vec3::new(0.81, 0.053, 0.072), ICE);
        for sign in [-1., 1.] {
            self.panel(
                tip + Vec3::X * (sign * 0.467),
                Vec3::new(0.088, 0.48, 0.142),
                CERAMIC,
            );
            self.panel(
                tip + Vec3::new(sign * 0.466, 0., 0.082),
                Vec3::new(0.064, 0.069, 0.06),
                WARM,
            );
            self.panel(
                Vec3::new(sign * 0.815, 0.408, -0.053),
                Vec3::new(0.102, 0.107, 1.349),
                STEEL,
            );
            self.panel(
                Vec3::new(sign * 0.815, 0.466, -0.053),
                Vec3::new(0.053, 0.036, 1.169),
                BRASS,
            );
        }
        // A service gallery runs along the opposite side of the spine.
        for i in -2..=2 {
            self.slab(
                Vec3::new(i as f32 * 0.224, 0.471, -0.193),
                Vec3::new(0.179, 0.084, 0.929),
                Quat::from_rotation_z(0.256),
                SILVER,
            );
        }
        self.panel(
            Vec3::new(0., -0.217, -0.962),
            Vec3::new(1.688, 0.105, 0.415),
            STEEL,
        );
        self.panel(
            Vec3::new(0., -0.237, -1.183),
            Vec3::new(1.621, 0.044, 0.039),
            WARM,
        );
    }
}

// This aperture is also the anchor for city links arriving from the side.
pub(super) fn side_port(count: usize, side: f32) -> Vec3 {
    Vec3::new(
        side * (count as f32 * WING_PITCH * 0.5 + 4.558),
        -0.861,
        -0.363,
    )
}

impl Yard {
    /// Suspended port with an unobstructed line of approach below the upper concourse.
    fn interchange(&mut self, count: usize, side: f32) {
        let port = side_port(count, side);
        let foot = |x: f32, y: f32, z: f32| port + Vec3::new(-x * side, y, z);
        let start = foot(2.92, 0., 0.);
        self.beam(start, port, 0.37, 0.37, GRAPHITE);
        for sign in [-1., 1.] {
            let a = start + Vec3::Z * 0.366 * sign;
            let b = foot(0.329, 0., 0.366 * sign);
            self.beam(a, b, 0.11, 0.14, STEEL);
            self.beam(
                a + Vec3::Y * 0.085,
                b + Vec3::Y * 0.085,
                0.058,
                0.057,
                BRASS,
            );
            for (x, h, z) in [
                (0.486, 1.078, -0.96),
                (1.48, 0.79, -0.454),
                (2.37, 0.74, -0.013),
            ] {
                let anchor = foot(x, 0., 0.364 * sign);
                let sill = foot(x + sign * 0.19, h, z + sign * 0.36);
                self.beam(anchor, sill, 0.15, 0.118, SILVER);
                self.beam(anchor - Vec3::X * side * 0.474, sill, 0.065, 0.063, BRASS);
                self.panel(
                    anchor + Vec3::Z * sign * 0.063,
                    Vec3::new(0.093, 0.082, 0.071),
                    ICE,
                );
            }
        }
        for i in 0..2 {
            let p = foot(1.232 + 1.078 * i as f32, 0., 0.);
            self.sweep(
                &[
                    (-0.382, 0.354, STEEL),
                    (0.315, 0.354, if i == 0 { BRASS } else { CERAMIC }),
                    (0.577, 0.178, GRAPHITE),
                    (0.577, 0.129, GLASS),
                    (0.577, -0.165, WARM),
                    (0.577, -0.197, STEEL),
                    (0.424, -0.374, GRAPHITE),
                    (-0.391, -0.374, BRASS),
                    (-0.537, -0.169, GLASS),
                    (-0.537, 0.169, STEEL),
                ],
                4,
                Some(STEEL),
                |t, z, h| p + Vec3::new((t - 0.5) * 0.931, h, z),
            );
            for j in [-1., 1.] {
                let x = p + Vec3::X * (j * 0.411);
                self.panel(x - Vec3::Y * 0.378, Vec3::new(0.061, 0.055, 0.871), BRASS);
                self.panel(x + Vec3::Z * 0.578, Vec3::new(0.045, 0.433, 0.038), SILVER);
            }
        }
        self.mount(port, Quat::from_rotation_z(-side * FRAC_PI_2), |y| {
            y.lathe(
                Vec3::ZERO,
                &[
                    (0.002, -0.077, GRAPHITE),
                    (0.216, -0.077, STEEL),
                    (0.249, 0., ICE),
                    (0.282, 0., GRAPHITE),
                    (0.337, 0., CERAMIC),
                    (0.453, -0.072, BRASS),
                    (0.456, -0.171, STEEL),
                    (0.422, -0.308, GRAPHITE),
                    (0.427, -0.584, SILVER),
                    (0.359, -0.779, GRAPHITE),
                    (0.005, -0.779, STEEL),
                ],
                16,
            );
            for i in 0..8 {
                let a = i as f32 * TAU / 8.;
                y.block(
                    polar(0.438, -0.389, a),
                    Vec3::new(0.102, 0.468, 0.083),
                    a,
                    if i % 2 == 0 { BRASS } else { STEEL },
                );
            }
        });
    }
}
