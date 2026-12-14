//! Data stations are bundles of pressure vessels around a vertical optical
//! bus. Each module adds a pair of storage cassettes and an exterior work bay.
use super::*;
use station::DECK_PITCH;

const COLUMN: Vec3 = Vec3::new(1.108, 0., -0.358);
const COOLANT: Vec3 = Vec3::new(0.674, 0., 1.26);

pub fn vault_socket(count: usize, index: usize) -> Transform {
    let side = if index.is_multiple_of(2) { 1. } else { -1. };
    let height = (count as f32 * 0.5 - index as f32 - 0.5) * DECK_PITCH;
    let rot = Quat::from_rotation_y(-0.22 * side)
        * Quat::from_rotation_z(-side * FRAC_PI_2)
        * Quat::from_rotation_y(FRAC_PI_2);
    Transform::from_xyz(2.107 * side, height, 0.111).with_rotation(rot)
}

pub(super) fn archive(y: &mut Yard, count: usize) {
    let half = count as f32 * DECK_PITCH * 0.5;
    let core = half + 0.835;
    let light = [0.024, 0.62, 0.929, -3.];
    // Six independent light pipes inside an open frame.
    y.lathe(
        Vec3::ZERO,
        &[
            (0.01, core, STEEL),
            (0.298, core, GRAPHITE),
            (0.298, -core, STEEL),
            (0.01, -core, STEEL),
        ],
        12,
    );
    for j in 0..6 {
        let a = j as f32 * TAU / 6.;
        y.block(
            radial(a) * 0.331,
            Vec3::new(0.124, 2. * core, 0.087),
            a,
            light,
        );
        y.block(
            radial(a + PI / 6.) * 0.451,
            Vec3::new(0.062, 2. * core, 0.066),
            a + PI / 6.,
            SILVER,
        );
    }
    for side in [-1., 1.] {
        let pos = COLUMN * side;
        y.mount(pos, Quat::IDENTITY, |y| y.memory_column(half, count));
        y.mount(COOLANT * side, Quat::IDENTITY, |y| {
            y.cooling_line(half, count)
        });
        y.mount(Vec3::Y * side * half, Quat::IDENTITY, |y| y.end_frame(side));
    }
    // A detachable spine for the city's through traffic.
    y.mount(Vec3::ZERO, Quat::from_rotation_x(FRAC_PI_2), |y| {
        y.lathe(
            Vec3::ZERO,
            &[
                (0.001, 1.261, GRAPHITE),
                (0.267, 1.261, BLUE),
                (0.302, 1.261, BRASS),
                (0.326, 1.185, STEEL),
                (0.24, 0.739, GLASS),
                (0.24, -0.739, STEEL),
                (0.326, -1.185, BRASS),
                (0.302, -1.261, BLUE),
                (0.268, -1.261, GRAPHITE),
                (0.001, -1.261, STEEL),
            ],
            12,
        );
    });
    for i in 0..count {
        let socket = vault_socket(count, i);
        let side = socket.translation.x.signum();
        let up = socket.rotation * Vec3::Y;
        let p = socket.translation - up * 0.57;
        y.mount(p, socket.rotation, Yard::cassette);
        for k in [-1., 1.] {
            let h = Vec3::Y * (socket.translation.y + k * DECK_PITCH * 0.411);
            y.beam(
                h + COLUMN * side,
                h + side * COOLANT * 0.916,
                0.127,
                0.118,
                STEEL,
            );
            y.beam(h + COLUMN * side, h, 0.163, 0.132, BRASS);
        }
    }
}

impl Yard {
    fn memory_column(&mut self, half: f32, count: usize) {
        let h = half + 0.902;
        self.lathe(
            Vec3::ZERO,
            &[
                (0.01, h, STEEL),
                (0.463, h, GRAPHITE),
                (0.463, -h, STEEL),
                (0.01, -h, GRAPHITE),
            ],
            16,
        );
        for j in 0..count {
            let level = half - (j as f32 + 0.5) * DECK_PITCH;
            self.lathe(
                Vec3::Y * level,
                &[
                    (0.441, 0.599, STEEL),
                    (0.507, 0.586, BRASS),
                    (0.541, 0.526, STEEL),
                    (0.554, 0.437, CERAMIC),
                    (0.554, 0.217, STEEL),
                    (0.524, 0.16, GLASS),
                    (0.524, -0.13, ICE),
                    (0.524, -0.162, GRAPHITE),
                    (0.531, -0.214, SILVER),
                    (0.552, -0.418, BRASS),
                    (0.544, -0.508, STEEL),
                    (0.48, -0.561, GRAPHITE),
                    (0.436, -0.561, GRAPHITE),
                ],
                16,
            );
        }
        // Continuous rails bind the stack, including when there are no cassettes.
        for j in 0..6 {
            let a = j as f32 * TAU / 6. + 0.23;
            self.block(
                radial(a) * 0.552,
                Vec3::new(0.131, h * 2., 0.118),
                a,
                GRAPHITE,
            );
            self.block(
                radial(a) * 0.614,
                Vec3::new(0.066, h * 2., 0.032),
                a,
                if j % 3 == 1 { BRASS } else { SILVER },
            );
        }
        for side in [-1., 1.] {
            self.mount(
                Vec3::Y * (half * side),
                if side > 0. {
                    Quat::IDENTITY
                } else {
                    Quat::from_rotation_z(PI)
                },
                |y| {
                    y.lathe(
                        Vec3::ZERO,
                        &[
                            (0.003, 1.344, STEEL),
                            (0.148, 1.344, ICE),
                            (0.177, 1.344, GRAPHITE),
                            (0.264, 1.342, BRASS),
                            (0.374, 1.284, STEEL),
                            (0.452, 1.161, CERAMIC),
                            (0.493, 1.016, GRAPHITE),
                            (0.513, 0.943, BRASS),
                            (0.529, 0.838, STEEL),
                            (0.583, 0.763, GRAPHITE),
                            (0.592, 0.485, WARM),
                            (0.592, 0.448, GLASS),
                            (0.571, 0.187, CERAMIC),
                            (0.563, 0.072, STEEL),
                            (0.442, 0., STEEL),
                        ],
                        24,
                    );
                    for j in 0..8 {
                        let a = j as f32 * PI / 4.;
                        y.block(
                            polar(0.486, 0.863, a),
                            Vec3::new(0.168, 0.32, 0.138),
                            a,
                            if j % 2 == 0 { BRASS } else { SILVER },
                        );
                        y.block(
                            polar(0.561, 0.911, a),
                            Vec3::new(0.089, 0.067, 0.038),
                            a,
                            BLUE,
                        );
                    }
                },
            );
        }
    }

    fn cooling_line(&mut self, half: f32, count: usize) {
        let h = half + 0.764;
        self.lathe(
            Vec3::ZERO,
            &[
                (0.007, h, ICE),
                (0.148, h, STEEL),
                (0.221, h - 0.126, BRASS),
                (0.23, h - 0.261, STEEL),
                (0.23, -h + 0.261, BRASS),
                (0.221, -h + 0.126, STEEL),
                (0.148, -h, ICE),
                (0.007, -h, STEEL),
            ],
            14,
        );
        for i in 0..=count {
            let p = Vec3::Y * (half - i as f32 * DECK_PITCH);
            self.drum(p, 0.295, 0.219, GRAPHITE);
            self.drum(p, 0.301, 0.094, BRASS);
            self.drum(p - Vec3::Y * 0.19, 0.243, 0.041, BLUE);
        }
        for j in 0..3 {
            let a = j as f32 * TAU / 3.;
            self.block(
                radial(a) * 0.224,
                Vec3::new(0.069, h * 1.81, 0.067),
                a,
                CERAMIC,
            );
        }
    }

    fn end_frame(&mut self, side: f32) {
        for k in [-1., 1.] {
            for anchor in [COLUMN * k, COOLANT * k] {
                let a = Vec3::Y * (0.727 * side);
                let b = anchor + Vec3::Y * (0.409 * side);
                self.beam(a, b, 0.265, 0.226, STEEL);
                self.beam(a * 1.18, b + a * 0.24, 0.097, 0.139, BRASS);
                self.beam(a * 0.27, b, 0.087, 0.089, SILVER);
            }
        }
        self.mount(
            Vec3::ZERO,
            if side > 0. {
                Quat::IDENTITY
            } else {
                Quat::from_rotation_x(PI)
            },
            |y| {
                y.lathe(
                    Vec3::ZERO,
                    &[
                        (0.008, 1.092, ICE),
                        (0.23, 1.092, STEEL),
                        (0.272, 1.092, GRAPHITE),
                        (0.473, 0.935, CERAMIC),
                        (0.518, 0.782, STEEL),
                        (0.519, 0.632, BLUE),
                        (0.515, 0.573, STEEL),
                        (0.452, 0.423, GRAPHITE),
                        (0.005, 0.422, STEEL),
                    ],
                    12,
                );
                for k in [-1., 1.] {
                    let p = Vec3::new(0., 0.761, k * 0.41);
                    y.drum(p + Vec3::Y * 0.361, 0.024, 0.793, CERAMIC);
                    y.drum(p + Vec3::Y * 0.775, 0.039, 0.07, RED);
                }
            },
        );
    }
    fn cassette(&mut self) {
        self.sweep(
            &[
                (-0.377, 0.451, STEEL),
                (0.377, 0.451, CERAMIC),
                (0.547, 0.252, BRASS),
                (0.547, 0.117, GLASS),
                (0.547, -0.109, STEEL),
                (0.468, -0.222, GRAPHITE),
                (-0.464, -0.222, STEEL),
                (-0.544, -0.105, GLASS),
                (-0.544, 0.117, BRASS),
                (-0.544, 0.25, CERAMIC),
            ],
            1,
            Some(STEEL),
            |t, z, h| Vec3::new((t - 0.5) * 1.77, h, z),
        );
        self.plinth();
        for sign in [-1., 1.] {
            self.panel(
                Vec3::new(sign * 0.724, 0.466, 0.),
                Vec3::new(0.15, 0.082, 0.815),
                BRASS,
            );
            self.panel(
                Vec3::new(sign * 0.887, 0.074, 0.),
                Vec3::new(0.063, 0.321, 0.815),
                GRAPHITE,
            );
            for i in -1..=1 {
                self.panel(
                    Vec3::new(sign * 0.926, 0.076, i as f32 * 0.21),
                    Vec3::new(0.043, 0.201, 0.077),
                    if i == 0 { ICE } else { CERAMIC },
                );
            }
        }
    }
}
