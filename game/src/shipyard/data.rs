//! Data stations grow along a shielded vertical backplane. Each new floor
//! bolts one removable rack to the spine, alternating sides for access.
mod inspection;
use super::*;
pub use inspection::inspection_boom;
use station::DECK_PITCH;

const RACK_END: f32 = 2.167;
const RACK_Z: f32 = 0.238;
pub(super) const DOCK_Z: f32 = 1.325;

fn half_height(count: usize) -> f32 {
    count as f32 * DECK_PITCH * 0.5
}

pub fn vault_socket(count: usize, index: usize) -> Transform {
    let side = if index.is_multiple_of(2) { 1. } else { -1. };
    let h = half_height(count) - (index as f32 + 0.5) * DECK_PITCH;
    Transform::from_xyz(side * RACK_END, h, RACK_Z)
        .with_rotation(Quat::from_rotation_z(-side * FRAC_PI_2))
}

pub fn vault_axis(count: usize, side: f32) -> Vec3 {
    Vec3::new(1.726 * side, half_height(count) + 0.871, 0.)
}

pub fn vault_wing() -> Mesh {
    let mut y = Yard::default();
    y.mount(Vec3::Z * 0.126 - Vec3::Y * 0.94, Quat::IDENTITY, |y| {
        y.solar_wing(1.47, 1.88)
    });
    y.mount(Vec3::ZERO, Quat::from_rotation_z(FRAC_PI_2), |y| {
        y.drum(Vec3::ZERO, 0.062, 1.54, STEEL);
        y.drum(Vec3::ZERO, 0.09, 0.319, FOIL);
        y.panel(Vec3::Z * 0.067, Vec3::new(0.077, 0.197, 0.111), SILVER);
    });
    y.finish()
}

pub(super) fn archive(y: &mut Yard, count: usize) {
    let half = half_height(count);
    // The hollow structural frame stays open between the pressure tunnel
    // and four independently supported feed and return manifolds.
    let radius = 0.461;
    let h = half + 0.79;
    y.mount(-Vec3::Y * h, Quat::IDENTITY, |y| {
        y.truss(h * 2., radius * 2., count * 2 + 2)
    });
    y.drum(Vec3::ZERO, 0.316, h * 2., GRAPHITE);
    for side in [-1., 1.] {
        for z in [-1., 1.] {
            let p = Vec3::new(side * 0.385, 0., z * 0.49);
            y.drum(p, 0.061, 2. * h, if z > 0. { BRASS } else { SILVER });
            y.drum(p + Vec3::X * side * 0.139, 0.026, 2. * h, STEEL);
            for i in 0..=count {
                y.panel(
                    p + Vec3::Y * (half - i as f32 * DECK_PITCH),
                    Vec3::new(0.363, 0.093, 0.166),
                    STEEL,
                );
            }
        }
        y.mount(Vec3::ZERO, Quat::from_rotation_x(side * FRAC_PI_2), |y| {
            y.drum(Vec3::Y * 0.561, 0.283, 1.122, STEEL);
            y.drum(Vec3::Y * 0.762, 0.317, 0.335, FOIL);
            y.drum(Vec3::Y * 1.105, 0.303, 0.219, SILVER);
            y.mount(Vec3::Y * (DOCK_Z - 0.102), Quat::IDENTITY, |y| {
                y.hatch(0.352)
            });
        });
    }
    for rail in inspection_rails(count) {
        rail.build(y);
    }
    y.mount(Vec3::Y * half, Quat::IDENTITY, Yard::power_header);
    y.mount(-Vec3::Y * half, Quat::IDENTITY, Yard::coolant_plant);
    for i in 0..count {
        let pose = vault_socket(count, i);
        let side = pose.translation.x.signum();
        y.mount(
            Vec3::new(0., pose.translation.y, RACK_Z),
            pose.rotation,
            |y| y.rack(i),
        );
        let header = Vec3::new(-side * 0.814, pose.translation.y, -0.872);
        y.mount(header, Quat::IDENTITY, Yard::radiator_leaf);
        for h in [-0.51, 0.51] {
            let p = header + Vec3::Y * h;
            y.beam(
                p,
                p + Vec3::new(side * 0.403, 0., 0.423),
                0.061,
                0.065,
                SILVER,
            );
        }
    }
}

/// One guideway per occupied side. Each runs only between its own decks.
#[derive(Clone, Copy, Debug)]
pub struct InspectionRail {
    top: Vec3,
    stops: usize,
}

pub fn inspection_rails(count: usize) -> impl Iterator<Item = InspectionRail> {
    (0..count.min(2)).map(move |first| {
        let rack = vault_socket(count, first).translation;
        InspectionRail {
            top: Vec3::new(0.666 * rack.x.signum(), rack.y + 0.16, 1.066),
            stops: (count - first).div_ceil(2),
        }
    })
}

impl InspectionRail {
    fn stop(self, index: usize) -> Vec3 {
        self.top - Vec3::Y * (index as f32 * 2. * DECK_PITCH)
    }

    fn build(self, yard: &mut Yard) {
        let end = self.stop(self.stops - 1);
        let side = self.top.x.signum();
        let center = (self.top + end) * 0.5;
        let length = self.top.y - end.y + 0.818;
        yard.panel(center, Vec3::new(0.115, length, 0.063), GRAPHITE);
        for sign in [-1., 1.] {
            yard.panel(
                center + Vec3::new(0.065 * sign, 0., 0.028),
                Vec3::new(0.037, length, 0.046),
                if side == sign { SILVER } else { BRASS },
            );
            let cap = center + Vec3::Y * sign * length * 0.5;
            yard.panel(cap, Vec3::new(0.189, 0.078, 0.139), STEEL);
            yard.panel(cap + Vec3::Z * 0.076, Vec3::new(0.067, 0.032, 0.019), WARM);
        }
        for i in 0..self.stops {
            let p = self.stop(i);
            // Bolt directly to the two silver rails on the rack face.
            for sign in [-1., 1.] {
                let bracket = Vec3::new(p.x, p.y - 0.16 + sign * 0.358, RACK_Z + 0.499);
                yard.beam(p + Vec3::Y * (sign * 0.314), bracket, 0.051, 0.059, STEEL);
            }
        }
    }
}

impl Yard {
    fn power_header(&mut self) {
        self.mount(Vec3::Y * 0.87, Quat::IDENTITY, |y| {
            y.vessel(0.517, 0.608, STEEL);
            y.shield(0.513, 0.373, FOIL);
            y.mount(Vec3::Y * 0.599, Quat::IDENTITY, |y| y.hatch(0.308));
            for side in [-1., 1.] {
                y.mount(
                    Vec3::X * side * 0.759,
                    Quat::from_rotation_z(-side * FRAC_PI_2),
                    |y| {
                        y.drum(Vec3::ZERO, 0.108, 0.588, STEEL);
                        y.drum(Vec3::Y * 0.066, 0.188, 0.296, FOIL);
                        y.drum(Vec3::Y * 0.225, 0.161, 0.037, SILVER);
                    },
                );
            }
        });
    }

    fn coolant_plant(&mut self) {
        self.mount(
            Vec3::new(0., -0.965, -0.053),
            Quat::from_rotation_z(PI),
            |y| {
                y.vessel(0.491, 0.617, FOIL);
                y.mount(Vec3::Y * 0.597, Quat::IDENTITY, |y| y.hatch(0.274));
            },
        );
        self.panel(-Vec3::Y * 0.419, Vec3::new(3.236, 0.198, 0.46), STEEL);
        for side in [-1., 1.] {
            let p = Vec3::new(side * 1.141, -0.84, 0.056);
            self.mount(p, Quat::IDENTITY, |y| {
                y.vessel(0.391, 0.685, CERAMIC);
                y.shield(0.39, 0.279, STEEL);
                for z in [-1., 1.] {
                    y.mount(
                        Vec3::new(side * 0.52, 0.027, 0.226 * z),
                        Quat::IDENTITY,
                        |y| {
                            y.vessel(0.183, 0.456, FOIL);
                            y.drum(Vec3::ZERO, 0.196, 0.108, GRAPHITE);
                        },
                    );
                }
            });
            self.beam(
                Vec3::new(side * 0.31, -0.292, -0.241),
                p + Vec3::new(0., -0.242, -0.29),
                0.083,
                0.096,
                BRASS,
            );
            self.beam(
                p + Vec3::new(0., 0.38, 0.),
                p + Vec3::new(0.755 * side, 0.38, 0.),
                0.092,
                0.082,
                SILVER,
            );
            self.mount(
                Vec3::new(side * 1.946, -0.749, 0.),
                Quat::IDENTITY,
                Yard::radiator_leaf,
            );
        }
    }

    fn radiator_leaf(&mut self) {
        // The light moves in the YZ plane, so the two emitting faces on
        // either side of the header stay edge-on throughout the attitude cycle.
        let coat = [0.74, 0.791, 0.86, -4.];
        self.panel(Vec3::ZERO, Vec3::new(0.093, 1.227, 0.121), STEEL);
        for edge in [-1., 1.] {
            let p = Vec3::Z * edge * 0.352;
            self.panel(p, Vec3::new(0.039, 1.134, 0.572), coat);
            self.panel(
                p + Vec3::Z * edge * 0.286,
                Vec3::new(0.053, 1.176, 0.027),
                SILVER,
            );
            for i in -2..=2 {
                self.panel(
                    p + Vec3::Y * (i as f32 * 0.282),
                    Vec3::new(0.055, 0.023, 0.645),
                    STEEL,
                );
            }
            self.panel(
                Vec3::Y * edge * 0.532,
                Vec3::new(0.119, 0.076, 0.143),
                BRASS,
            );
        }
    }

    fn rack(&mut self, index: usize) {
        let skin = [FOIL, GRAPHITE, CERAMIC][index % 3];
        self.mount(Vec3::Y * 1.227, Quat::IDENTITY, |y| {
            y.vessel(0.436, 0.806, skin);
            y.shield(
                0.428,
                0.475,
                if index.is_multiple_of(2) {
                    STEEL
                } else {
                    BRASS
                },
            );
        });
        self.drum(Vec3::Y * 1.981, 0.324, 0.212, STEEL);
        self.drum(Vec3::Y * 2.091, 0.269, 0.123, FOIL);
        self.drum(Vec3::Y * (RACK_END - 0.013), 0.214, 0.041, GRAPHITE);
        for x in [-1., 1.] {
            let rail = Vec3::new(0.358 * x, 1.206, 0.442);
            self.panel(rail, Vec3::new(0.087, 1.342, 0.138), SILVER);
            self.panel(
                rail + Vec3::Z * 0.087,
                Vec3::new(0.038, 1.062, 0.049),
                BRASS,
            );
            for i in 0..4 {
                let face = Vec3::new(0.171 * x, 0.803 + 0.259 * i as f32, 0.486);
                self.panel(face, Vec3::new(0.304, 0.241, 0.176), GRAPHITE);
                self.panel(
                    face + Vec3::Z * 0.099,
                    Vec3::new(0.237, 0.199, 0.038),
                    if i % 2 == 0 { STEEL } else { FOIL },
                );
                self.panel(
                    face + Vec3::new(-0.054 * x, 0., 0.124),
                    Vec3::new(0.021, 0.094, 0.018),
                    if i == 2 { ICE } else { WARM },
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_storage_rack_has_one_stop_on_its_own_side() {
        for n in 0..=station::MAX_MODULES {
            let mut covered = vec![];
            for rail in inspection_rails(n) {
                for i in 0..rail.stops {
                    let p = rail.stop(i);
                    let index = 2 * i + usize::from(p.x < 0.);
                    let rack = vault_socket(n, index).translation;
                    assert!(rack.x * p.x > 0. && (rack.y + 0.16 - p.y).abs() < 0.001);
                    assert!(p.z > RACK_Z + 0.62 && p.x.abs() > 0.5);
                    covered.push(index);
                }
            }
            covered.sort_unstable();
            assert_eq!(covered, (0..n).collect::<Vec<_>>());
        }
    }

    #[test]
    fn panel_tips_clear_the_first_rack_and_stay_in_the_site() {
        let mesh = vault_wing();
        for n in [0, 1, station::MAX_MODULES] {
            let extent = Vec3::from(Kind::Database.clearance(n));
            for a in [-0.74, -0.87, -1.] {
                for &p in mesh
                    .attribute(Mesh::ATTRIBUTE_POSITION)
                    .unwrap()
                    .as_float3()
                    .unwrap()
                {
                    let v = vault_axis(n, 1.) + Quat::from_rotation_x(a) * Vec3::from(p);
                    assert!(
                        v.abs().cmple(extent).all() && v.y > half_height(n),
                        "{v} vs {extent}"
                    );
                }
            }
        }
    }
}
