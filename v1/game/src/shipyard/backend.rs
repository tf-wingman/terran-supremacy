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
    socket(count, address(count, index))
}

fn socket(count: usize, slot: usize) -> Transform {
    let a = slot as f32 * pitch(count);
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

// Reserve eight service bays for station utilities. Software sectors are
// distributed around the polygon, each in a straight pressure vessel.
fn sectors(count: usize) -> impl Iterator<Item = (usize, Option<usize>)> {
    let mut utility = 0;
    (0..PLANT + count).map(move |slot| {
        let fixed = if (0..count).any(|i| address(count, i) == slot) {
            None
        } else {
            let n = utility;
            utility += 1;
            Some(n)
        };
        (slot, fixed)
    })
}

pub fn power_ports(count: usize) -> impl Iterator<Item = Transform> {
    sectors(count)
        .filter(|(_, fixed)| matches!(fixed, Some(2 | 6)))
        .map(move |(slot, _)| socket(count, slot))
}

pub fn habitat(count: usize) -> Mesh {
    let r = station::ring_radius(count);
    let pitch = pitch(count);
    let half = r * (pitch * 0.5).tan();
    let mut yard = Yard::default();
    for (slot, fixed) in sectors(count) {
        let a = slot as f32 * pitch;
        yard.mount(polar(r, 0., a), Quat::from_rotation_y(a), |y| {
            y.mount(Vec3::ZERO, Quat::from_rotation_z(-FRAC_PI_2), |y| {
                let skin = match fixed {
                    None => {
                        if slot.is_multiple_of(2) {
                            STEEL
                        } else {
                            FOIL
                        }
                    }
                    Some(2 | 6) => CERAMIC,
                    Some(0 | 4) => GRAPHITE,
                    _ => FOIL,
                };
                y.vessel(0.471, half - 0.197, skin);
                for side in [-1., 1.] {
                    let p = Vec3::Y * side * (half - 0.533);
                    y.mount(p, Quat::IDENTITY, |y| {
                        y.shield(0.471, 0.222, if fixed.is_some() { STEEL } else { BRASS })
                    });
                    y.drum(Vec3::Y * side * (half - 0.265), 0.378, 0.102, SILVER);
                    y.drum(Vec3::Y * side * (half - 0.211), 0.361, 0.056, GRAPHITE);
                }
            });
            // Two service lines on the back of the barrel continue through
            // expansion couplings at the elbow. Stay clear of the center.
            for h in [-0.143, 0.143] {
                let z = -0.628;
                let x = half * (1. + z / r);
                y.beam(
                    Vec3::new(-x, h, z),
                    Vec3::new(x, h, z),
                    0.057,
                    0.056,
                    if h > 0. { BRASS } else { SILVER },
                );
                for sign in [-1., 1.] {
                    y.beam(
                        Vec3::new(x * sign * 0.77, h, z),
                        Vec3::new(x * sign * 0.57, h, -0.454),
                        0.051,
                        0.064,
                        STEEL,
                    );
                }
            }
            match fixed {
                None | Some(2 | 6) => y.mount_pad(),
                Some(0 | 4) => y.lookout(),
                Some(_) => y.pump_skid(),
            }
        });
        let corner = a + pitch * 0.5;
        yard.mount(
            polar(r / (pitch * 0.5).cos(), 0., corner),
            Quat::from_rotation_y(corner),
            |y| {
                y.vessel(0.369, 0.461, STEEL);
                y.drum(Vec3::Y * 0.264, 0.381, 0.063, BRASS);
                y.mount(Vec3::Y * 0.417, Quat::IDENTITY, |y| y.hatch(0.223));
                // Outboard capture target for the manipulator.
                y.mount(Vec3::Z * 0.32, Quat::from_rotation_x(FRAC_PI_2), |y| {
                    y.drum(Vec3::ZERO, 0.219, 0.161, GRAPHITE);
                    y.drum(Vec3::Y * 0.091, 0.173, 0.073, FOIL);
                    y.drum(Vec3::Y * 0.141, 0.107, 0.045, STEEL);
                    y.panel(
                        Vec3::Y * 0.166,
                        Vec3::new(0.112, 0.013, 0.033),
                        if slot % 3 == 0 { ICE } else { WARM },
                    );
                });
            },
        );
    }
    yard.finish()
}

impl Yard {
    fn mount_pad(&mut self) {
        self.drum(Vec3::Y * 0.448, 0.263, 0.211, GRAPHITE);
        self.drum(Vec3::Y * 0.528, 0.292, 0.063, BRASS);
        self.drum(Vec3::Y * 0.562, 0.246, 0.039, SILVER);
        for side in [-1., 1.] {
            self.panel(
                Vec3::new(0., 0., side * 0.457),
                Vec3::new(0.409, 0.292, 0.081),
                STEEL,
            );
            for j in -2..=2 {
                self.panel(
                    Vec3::new(j as f32 * 0.069, 0., side * 0.508),
                    Vec3::new(0.034, 0.201, 0.027),
                    if j == 0 { WARM } else { GRAPHITE },
                );
            }
        }
    }

    fn lookout(&mut self) {
        self.mount(Vec3::Y * 0.41, Quat::IDENTITY, |y| {
            y.lathe(
                Vec3::ZERO,
                &[
                    (0.001, 0.585, GLASS),
                    (0.22, 0.585, SILVER),
                    (0.295, 0.574, STEEL),
                    (0.342, 0.512, GLASS),
                    (0.496, 0.29, BRASS),
                    (0.534, 0.28, GRAPHITE),
                    (0.546, 0.208, FOIL),
                    (0.519, 0.124, SILVER),
                    (0.343, -0.121, STEEL),
                    (0.001, -0.121, GRAPHITE),
                ],
                12,
            );
            for i in 0..12 {
                let a = TAU * i as f32 / 12.;
                y.beam(
                    polar(0.333, 0.547, a),
                    polar(0.513, 0.268, a),
                    0.035,
                    0.035,
                    SILVER,
                );
                y.block(
                    polar(0.537, 0.201, a),
                    Vec3::new(0.139, 0.047, 0.026),
                    a,
                    if i % 2 == 0 { WARM } else { STEEL },
                );
            }
        });
    }

    fn pump_skid(&mut self) {
        self.panel(Vec3::Y * 0.433, Vec3::new(0.628, 0.109, 0.623), STEEL);
        for k in [-1., 1.] {
            self.mount(
                Vec3::new(0., 0.644, 0.208 * k),
                Quat::from_rotation_z(FRAC_PI_2),
                |y| {
                    y.vessel(0.173, 0.57, if k > 0. { FOIL } else { CERAMIC });
                    for s in [-1., 1.] {
                        y.drum(Vec3::Y * 0.314 * s, 0.188, 0.071, GRAPHITE);
                    }
                },
            );
        }
        self.beam(Vec3::Y * 0.487, Vec3::Y * 1.048, 0.055, 0.055, BRASS);
        self.panel(Vec3::Y * 1.058, Vec3::splat(0.081), RED);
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
