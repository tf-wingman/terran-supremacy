//! The backend's transfer level is assembled from straight truss sections.
//! Each one ends at a pressure node and carries a radial docking port.
use super::*;

const PLANT: usize = 8;
pub(super) const DOCK_RADIUS: f32 = 0.82;
pub(super) const DOCK_HEIGHT: f32 = -0.84;

fn address(count: usize, index: usize) -> usize {
    index * (PLANT + count) / count
}

pub fn ring_socket(count: usize, index: usize) -> Transform {
    let a = address(count, index) as f32 * TAU / (PLANT + count) as f32;
    Transform::from_translation(polar(station::ring_radius(count), 0.57, a))
        .with_rotation(Quat::from_rotation_y(a))
}

fn pitch(count: usize) -> f32 {
    TAU / (PLANT + count) as f32
}

/// Quantize in wheel coordinates so a route lands on an actual port.
pub(super) fn dock_direction(count: usize, dir: Vec3) -> Vec3 {
    let tilt = Quat::from_rotation_x(station::RING_TILT);
    let local = tilt.inverse() * dir;
    let angle = local.x.atan2(local.z);
    tilt * radial((angle / pitch(count)).round() * pitch(count))
}

pub(super) fn track(y: &mut Yard, count: usize) {
    let r = station::ring_radius(count);
    let pitch = pitch(count);
    let rail = r + 0.148;
    let half = rail * (pitch * 0.5).tan();
    y.mount(Vec3::ZERO, Quat::from_rotation_x(station::RING_TILT), |y| {
        for i in 0..PLANT + count {
            let a = i as f32 * pitch;
            y.mount(polar(rail, DOCK_HEIGHT, a), Quat::from_rotation_y(a), |y| {
                y.mount(-Vec3::X * half, Quat::from_rotation_z(-FRAC_PI_2), |y| {
                    y.truss(half * 2., 0.334, 4);
                    y.drum(Vec3::Y * half, 0.118, 2. * half, STEEL);
                });
                y.mount(Vec3::ZERO, Quat::from_rotation_x(FRAC_PI_2), |y| {
                    y.drum(Vec3::Y * 0.206, 0.221, 0.624, STEEL);
                    y.drum(Vec3::Y * 0.336, 0.246, 0.176, FOIL);
                    y.drum(Vec3::Y * 0.493, 0.217, 0.179, GRAPHITE);
                    let end = DOCK_RADIUS - 0.148 - 0.071;
                    y.mount(Vec3::Y * end, Quat::IDENTITY, |y| y.hatch(0.243));
                });
                // Transfer shaft links the transverse tunnel to the pressure node.
                y.drum(Vec3::new(half, 0.211, 0.), 0.194, 0.604, GRAPHITE);
                y.drum(Vec3::new(half, 0.238, 0.), 0.217, 0.091, BRASS);
                for side in [-1., 1.] {
                    y.beam(
                        Vec3::new(half * side, 0.108, 0.),
                        Vec3::new(half * side * 0.427, 0.405, -0.282),
                        0.058,
                        0.061,
                        SILVER,
                    );
                    y.beam(
                        Vec3::new(half * side, 0.108, 0.),
                        Vec3::new(half * side * 0.577, 0.413, 0.231),
                        0.048,
                        0.055,
                        BRASS,
                    );
                    y.panel(
                        Vec3::new(side * 0.183, 0.143, 0.486),
                        Vec3::new(0.061, 0.036, 0.092),
                        WARM,
                    );
                }
            });
        }
    });
}

pub fn habitat(count: usize) -> Mesh {
    let r = station::ring_radius(count);
    let total = PLANT + count;
    let pitch = TAU / total as f32;
    let mut y = Yard::default();
    let mut permanent = 0;
    for slot in 0..total {
        let a = slot as f32 * pitch;
        let module = (0..count).any(|i| address(count, i) == slot);
        y.mount(Vec3::ZERO, Quat::from_rotation_y(a), |y| {
            y.carriage(r, pitch, module);
            y.mount(Vec3::Z * r, Quat::IDENTITY, |y| {
                if module {
                    y.plinth();
                } else {
                    match permanent % 3 {
                        0 => y.observatory(),
                        1 => y.heat_exchanger(),
                        _ => y.dockyard(),
                    }
                    permanent += 1;
                }
            });
        });
        let mid = a + pitch * 0.5;
        y.mount(polar(r, 0., mid), Quat::from_rotation_y(mid), |y| {
            // The bellows span the clear gaps between pressure doors.
            let span = r * pitch * 0.39;
            y.mount(Vec3::ZERO, Quat::from_rotation_z(FRAC_PI_2), |y| {
                y.lathe(
                    Vec3::ZERO,
                    &[
                        (0.01, span * 0.5, STEEL),
                        (0.32, span * 0.5, GRAPHITE),
                        (0.32, -span * 0.5, STEEL),
                        (0.01, -span * 0.5, GRAPHITE),
                    ],
                    10,
                );
                for i in -2..=2 {
                    y.drum(
                        Vec3::Y * (span * i as f32 * 0.14),
                        0.365,
                        0.054,
                        if i == 0 { BRASS } else { SILVER },
                    );
                }
            });
            for k in [-1., 1.] {
                let p = Vec3::new(0., -0.13, 0.58 * k);
                y.panel(p, Vec3::new(span * 1.24, 0.16, 0.13), STEEL);
                y.panel(
                    p + Vec3::Y * 0.08,
                    Vec3::new(span * 1.2, 0.033, 0.059),
                    BRASS,
                );
                y.panel(
                    p + Vec3::Y * 0.13,
                    Vec3::new(0.06, 0.08, 0.092),
                    if k > 0. { RED } else { ICE },
                );
            }
        });
    }
    y.finish()
}

impl Yard {
    fn carriage(&mut self, r: f32, pitch: f32, module: bool) {
        let shell = if module { BRASS } else { CERAMIC };
        // Two continuous decks separated by a recessed glazed gallery.
        let arc = |t: f32, z: f32, h: f32| polar(r + z, h, (t - 0.5) * pitch * 0.743);
        self.sweep(
            &[
                (-0.55, 0.44, STEEL),
                (0.55, 0.44, GRAPHITE),
                (0.814, 0.235, BRASS),
                (0.814, 0.147, GLASS),
                (0.814, -0.15, WARM),
                (0.814, -0.177, GRAPHITE),
                (0.814, -0.27, STEEL),
                (0.49, -0.55, GRAPHITE),
                (-0.51, -0.55, SILVER),
                (-0.807, -0.27, GRAPHITE),
                (-0.807, -0.166, BLUE),
                (-0.807, -0.13, GLASS),
                (-0.807, 0.136, STEEL),
                (-0.807, 0.22, shell),
            ],
            8,
            Some(GRAPHITE),
            arc,
        );
        // Individual segmented armour shields leave channels for service access.
        for side in [-1., 1.] {
            let skin = if side > 0. { shell } else { SILVER };
            let p = [
                (0.39, 0.501, skin),
                (0.602, 0.501, skin),
                (0.872, 0.259, STEEL),
                (0.872, 0.17, GRAPHITE),
                (0.77, 0.17, STEEL),
                (0.39, 0.412, STEEL),
            ];
            let mut profile = p.map(|(z, h, c)| (z * side, h, c));
            if side < 0. {
                profile.reverse();
            }
            self.sweep(&profile, 6, Some(STEEL), |t, z, h| {
                polar(r + z, h, (t - 0.5) * pitch * 0.57)
            });
            for j in [-1., 1.] {
                let a = 0.343 * pitch * j;
                self.mount(polar(r, 0., a), Quat::from_rotation_y(a), |y| {
                    let q = Vec3::Z * side;
                    y.panel(q * 0.819, Vec3::new(0.108, 0.55, 0.084), CERAMIC);
                    y.beam(
                        q * 0.83 + Vec3::Y * 0.235,
                        q * 0.53 + Vec3::Y * 0.48,
                        0.107,
                        0.076,
                        shell,
                    );
                    y.beam(
                        q * 0.83 - Vec3::Y * 0.236,
                        q * 0.48 - Vec3::Y * 0.53,
                        0.103,
                        0.07,
                        STEEL,
                    );
                    y.panel(
                        q * 0.865,
                        Vec3::new(0.07, 0.092, 0.029),
                        if module { ICE } else { WARM },
                    );
                });
            }
            for j in -2..=2 {
                let a = j as f32 * pitch * 0.114;
                self.block(
                    polar(r + side * 0.82, -0.01, a),
                    Vec3::new(0.027, 0.36, 0.039),
                    a,
                    GRAPHITE,
                );
            }
        }
        // Bearing straddles the rail, leaving the rest of the underside open.
        self.sweep(
            &[
                (0.076, -0.42, STEEL),
                (0.64, -0.42, BRASS),
                (0.69, -0.612, ICE),
                (0.69, -0.645, GRAPHITE),
                (0.23, -0.69, STEEL),
            ],
            4,
            Some(GRAPHITE),
            |t, z, h| polar(r + z, h, (t - 0.5) * pitch * 0.48),
        );
        for side in [-1., 1.] {
            let a = side * pitch * 0.315;
            self.block(polar(r, 0.455, a), Vec3::new(0.089, 0.064, 1.1), a, STEEL);
            self.block(polar(r, 0.495, a), Vec3::new(0.063, 0.026, 0.58), a, WARM);
            self.block(
                polar(r - 0.39, -0.534, 0.22 * pitch * side),
                Vec3::new(0.22, 0.155, 0.31),
                0.22 * pitch * side,
                BRASS,
            );
        }
    }

    fn observatory(&mut self) {
        self.lathe(
            Vec3::Y * 0.412,
            &[
                (0.006, 0.42, STEEL),
                (0.21, 0.42, CERAMIC),
                (0.33, 0.382, GLASS),
                (0.45, 0.279, GLASS),
                (0.53, 0.153, BRASS),
                (0.543, 0.125, SILVER),
                (0.60, 0.097, GRAPHITE),
                (0.61, 0., STEEL),
                (0.008, 0., STEEL),
            ],
            28,
        );
        for j in 0..10 {
            let a = TAU * j as f32 / 10.;
            self.beam(
                polar(0.29, 0.798, a),
                polar(0.54, 0.56, a),
                0.025,
                0.023,
                SILVER,
            );
        }
        self.drum(Vec3::Y * 0.84, 0.145, 0.038, PEARL);
        for sign in [-1., 1.] {
            let x = sign * 0.617;
            self.panel(Vec3::new(x, 0.52, 0.), Vec3::new(0.136, 0.2, 0.76), STEEL);
            self.panel(Vec3::new(x, 0.63, 0.), Vec3::new(0.093, 0.04, 0.46), BRASS);
        }
    }

    fn heat_exchanger(&mut self) {
        for i in -1..=1 {
            self.mount(
                Vec3::new(i as f32 * 0.395, 0.5, 0.),
                Quat::from_rotation_x(FRAC_PI_2),
                |y| {
                    y.lathe(
                        Vec3::ZERO,
                        &[
                            (0.004, 0.54, ICE),
                            (0.108, 0.54, GRAPHITE),
                            (0.183, 0.437, BRASS),
                            (0.183, 0.349, STEEL),
                            (0.172, 0.306, SILVER),
                            (0.172, -0.34, STEEL),
                            (0.195, -0.354, GRAPHITE),
                            (0.195, -0.43, BRASS),
                            (0.088, -0.55, BLUE),
                            (0.005, -0.55, STEEL),
                        ],
                        12,
                    );
                },
            );
        }
        for side in [-1., 1.] {
            self.panel(
                Vec3::new(0., 0.665, side * 0.263),
                Vec3::new(1.19, 0.071, 0.094),
                STEEL,
            );
        }
    }

    fn dockyard(&mut self) {
        for side in [-1., 1.] {
            self.panel(
                Vec3::new(side * 0.36, 0.513, 0.),
                Vec3::new(0.64, 0.147, 0.91),
                GRAPHITE,
            );
            for j in -2..=2 {
                self.slab(
                    Vec3::new(side * 0.365, 0.604, j as f32 * 0.16),
                    Vec3::new(0.515, 0.073, 0.133),
                    Quat::from_rotation_x(-0.33),
                    if j == 0 { BRASS } else { STEEL },
                );
            }
            self.panel(
                Vec3::new(side * 0.69, 0.555, 0.),
                Vec3::new(0.063, 0.17, 0.86),
                CERAMIC,
            );
        }
        for (z, len) in [(-0.295, 0.48), (0.19, 0.81)] {
            self.drum(Vec3::new(0., 0.62 + len * 0.5, z), 0.02, len, SILVER);
            self.drum(Vec3::new(0., 0.62 + len, z), 0.034, 0.061, RED);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corridors_end_on_the_nearest_discrete_capture_ring() {
        let tilt = Quat::from_rotation_x(station::RING_TILT);
        for n in 0..=station::MAX_MODULES {
            for slot in 0..PLANT + n {
                let a = slot as f32 * pitch(n);
                for offset in [-0.49, 0., 0.49] {
                    let target = tilt * radial(a + offset * pitch(n));
                    assert!((dock_direction(n, target) - tilt * radial(a)).length() < 0.0001);
                }
            }
        }
    }
}
