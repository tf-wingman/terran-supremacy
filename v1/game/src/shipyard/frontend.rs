//! Frontend orbital laboratory. Two permanent pressure nodes flank a growing
//! central backbone, with a pair of articulated photovoltaic wings at each end.
use super::*;
use station::WING_PITCH;

const TRUNK_Z: f32 = -0.32;
const LAB_Z: f32 = 1.23;
const PORT: f32 = 2.22;

fn half_span(count: usize) -> f32 {
    WING_PITCH * count as f32 * 0.5
}
pub fn wing_socket(count: usize, index: usize) -> Transform {
    let x = (index as f32 + 0.5) * WING_PITCH - half_span(count);
    Transform::from_xyz(x, 0.592, LAB_Z)
}
pub(super) fn port(count: usize, side: f32, direction: f32) -> Vec3 {
    Vec3::new(side * (half_span(count) + 0.951), 0., PORT * direction)
}

pub fn power_axis(count: usize, side: f32) -> Vec3 {
    Vec3::new(side * (half_span(count) + 3.855), 0., TRUNK_Z)
}
pub fn power_length(compact: bool) -> f32 {
    if compact { 1.899 } else { 3.021 }
}

/// Two independent canisters on the same roll shaft. Their opposite
/// blankets deploy in pairs so the center of mass stays near the shaft.
pub fn power_wings(compact: bool) -> Mesh {
    let mut y = Yard::default();
    y.mount(Vec3::ZERO, Quat::from_rotation_z(FRAC_PI_2), |y| {
        y.drum(Vec3::ZERO, 0.071, 3.496, STEEL);
        y.drum(Vec3::ZERO, 0.059, 3.537, BRASS);
    });
    for side in [-1., 1.] {
        let axis = Vec3::X * (side * 0.907);
        y.mount(axis, Quat::from_rotation_z(FRAC_PI_2), |y| {
            y.drum(Vec3::ZERO, 0.158, 0.314, GRAPHITE);
            y.drum(Vec3::ZERO, 0.164, 0.198, FOIL);
            for sign in [-1., 1.] {
                y.drum(Vec3::Y * sign * 0.171, 0.136, 0.036, SILVER);
            }
        });
        for sign in [-1., 1.] {
            y.mount(
                axis,
                Quat::from_rotation_z(if sign < 0. { PI } else { 0. }),
                |y| {
                    y.panel(Vec3::Y * 0.151, Vec3::new(1.598, 0.09, 0.113), STEEL);
                    y.panel(Vec3::Y * 0.178, Vec3::new(1.653, 0.062, 0.082), SILVER);
                    for x in [-0.69, 0.69] {
                        y.beam(
                            Vec3::X * x,
                            Vec3::new(x * 0.66, 0.135, 0.),
                            0.044,
                            0.042,
                            BRASS,
                        );
                    }
                    y.mount(Vec3::Y * 0.206, Quat::IDENTITY, |y| {
                        y.solar_wing(1.587, power_length(compact) - 0.206)
                    });
                },
            );
        }
    }
    y.finish()
}

pub(super) fn terminal(y: &mut Yard, count: usize) {
    let half = half_span(count);
    let end = half + 1.787;
    y.mount(
        Vec3::new(-end, 0., TRUNK_Z),
        Quat::from_rotation_z(-FRAC_PI_2),
        |y| {
            y.truss(end * 2., 0.612, count * 2 + 4);
            y.drum(Vec3::Y * end, 0.211, end * 2., STEEL);
            for sign in [-1., 1.] {
                y.panel(
                    Vec3::new(-0.31, end, sign * 0.29),
                    Vec3::new(0.049, end * 2., 0.07),
                    BRASS,
                );
            }
        },
    );
    for side in [-1., 1.] {
        let pivot = Vec3::new(side * end, 0., TRUNK_Z);
        y.mount(pivot, Quat::from_rotation_z(-side * FRAC_PI_2), |y| {
            y.drum(Vec3::Y * 0.127, 0.199, 0.496, STEEL);
            y.drum(Vec3::Y * 0.039, 0.291, 0.16, FOIL);
            y.drum(Vec3::Y * 0.175, 0.202, 0.059, SILVER);
            y.drum(Vec3::Y * 0.268, 0.123, 0.064, GRAPHITE);
        });
        let x = side * (half + 0.951);
        y.mount(Vec3::X * x, Quat::IDENTITY, |y| y.laboratory_node(side));
    }
    for i in 0..count {
        let x = wing_socket(count, i).translation.x;
        y.mount(Vec3::X * x, Quat::IDENTITY, |y| y.research_bay(i));
    }
}

impl Yard {
    fn laboratory_node(&mut self, side: f32) {
        self.mount(Vec3::Z * TRUNK_Z, Quat::from_rotation_x(FRAC_PI_2), |y| {
            y.vessel(0.597, 0.641, GRAPHITE);
            y.drum(Vec3::ZERO, 0.609, 0.238, BRASS);
        });
        for sign in [-1., 1.] {
            let q = Quat::from_rotation_x(sign * FRAC_PI_2);
            let start = 0.439 + sign * TRUNK_Z;
            self.mount(Vec3::Z * ((PORT + start) * 0.5 * sign), q, |y| {
                y.vessel(
                    if sign > 0. { 0.491 } else { 0.368 },
                    (PORT - start) * 0.5 - 0.045,
                    if side == sign { CERAMIC } else { FOIL },
                );
                let r = if sign > 0. { 0.491 } else { 0.368 };
                y.shield(
                    r,
                    if sign > 0. { 0.634 } else { 0.417 },
                    if sign > 0. { FOIL } else { CERAMIC },
                );
                for theta in [-0.77, 0.77, PI - 0.77, PI + 0.77] {
                    let extent = (PORT - start) * 0.5 - 0.209;
                    y.beam(
                        polar(r - 0.021, extent, theta),
                        polar(r + 0.088, 0.15, theta),
                        0.06,
                        0.06,
                        STEEL,
                    );
                    y.beam(
                        polar(r - 0.021, -extent, theta),
                        polar(r + 0.088, -0.15, theta),
                        0.054,
                        0.061,
                        SILVER,
                    );
                }
            });
            self.mount(Vec3::Z * sign * (PORT - 0.067), q, |y| y.hatch(0.336));
        }
        self.mount(Vec3::new(0., 0.433, TRUNK_Z), Quat::IDENTITY, Yard::cupola);
        self.mount(
            Vec3::new(0., -0.755, TRUNK_Z),
            Quat::from_rotation_z(PI),
            |y| {
                y.vessel(0.342, 0.336, SILVER);
                y.mount(Vec3::Y * 0.348, Quat::IDENTITY, |y| y.hatch(0.225));
            },
        );
    }

    fn cupola(&mut self) {
        self.lathe(
            Vec3::ZERO,
            &[
                (0.001, 0.643, GLASS),
                (0.306, 0.643, SILVER),
                (0.359, 0.639, BRASS),
                (0.387, 0.608, GRAPHITE),
                (0.612, 0.352, SILVER),
                (0.671, 0.302, GRAPHITE),
                (0.709, 0.293, BRASS),
                (0.716, 0.219, STEEL),
                (0.684, 0.136, FOIL),
                (0.521, 0.051, GRAPHITE),
                (0.401, -0.088, STEEL),
                (0.001, -0.088, GRAPHITE),
            ],
            12,
        );
        for i in 0..12 {
            let a = TAU * i as f32 / 12.;
            let at = |u, r, h| polar(r, h, a + u * TAU / 12.);
            self.quad(
                at(0.062, 0.394, 0.61),
                at(0.062, 0.616, 0.359),
                at(0.938, 0.616, 0.359),
                at(0.938, 0.394, 0.61),
                GLASS,
            );
            self.beam(
                at(0., 0.392, 0.623),
                at(0., 0.666, 0.306),
                0.038,
                0.033,
                SILVER,
            );
            self.block(
                at(0., 0.706, 0.244),
                Vec3::new(0.117, 0.123, 0.068),
                a,
                STEEL,
            );
            if i % 3 == 0 {
                self.block(
                    at(0., 0.745, 0.259),
                    Vec3::new(0.087, 0.026, 0.016),
                    a,
                    WARM,
                );
            }
        }
    }

    fn research_bay(&mut self, index: usize) {
        // Three pressure-module configurations use the same trunk adapters.
        let variant = index % 3;
        let half = [1.44, 0.96, 1.204][variant];
        self.mount(Vec3::Z * half, Quat::from_rotation_x(FRAC_PI_2), |y| {
            y.vessel(0.471, half, if variant == 1 { FOIL } else { CERAMIC });
            y.drum(Vec3::Y * (LAB_Z - half), 0.486, 0.255, GRAPHITE);
            y.mount(Vec3::Y * (half - 0.487), Quat::IDENTITY, |y| {
                y.shield(0.47, 0.358, [BRASS, SILVER, STEEL][variant])
            });
            y.mount(Vec3::Y * (half - 0.011), Quat::IDENTITY, |y| y.hatch(0.298));
            if variant == 0 {
                // Airlock tunnel, navigation reflectors and a second seal.
                let end = Vec3::Y * (half + 0.228);
                y.drum(end, 0.249, 0.25, FOIL);
                y.mount(end + Vec3::Y * 0.088, Quat::IDENTITY, |y| y.hatch(0.333));
                for j in 0..4 {
                    let a = j as f32 * FRAC_PI_2;
                    y.block(
                        polar(0.336, half + 0.314, a),
                        Vec3::new(0.065, 0.092, 0.063),
                        a,
                        if j == 0 { RED } else { ICE },
                    );
                }
            }
        });
        for side in [-1., 1.] {
            let offset = if variant == 1 { 0.648 } else { 0.53 };
            let pos = Vec3::new(side * offset, -0.223, half * 0.93);
            self.mount(pos, Quat::from_rotation_x(FRAC_PI_2), |y| {
                if variant == 1 {
                    y.vessel(0.196, 0.831, STEEL);
                    for s in [-1., 1.] {
                        y.drum(Vec3::Y * s * 0.526, 0.21, 0.091, BRASS);
                    }
                } else {
                    y.panel(Vec3::ZERO, Vec3::new(0.227, 1.08, 0.311), GRAPHITE);
                    y.panel(Vec3::X * side * 0.121, Vec3::new(0.03, 0.892, 0.246), FOIL);
                    y.panel(
                        Vec3::new(0., 0.527, -0.033),
                        Vec3::new(0.18, 0.107, 0.142),
                        SILVER,
                    );
                    y.panel(
                        Vec3::new(0., 0.59, -0.033),
                        Vec3::new(0.115, 0.024, 0.065),
                        WARM,
                    );
                }
                for s in [-1., 1.] {
                    let a = Vec3::Y * s * 0.443;
                    y.beam(a, a - Vec3::X * (side * 0.352), 0.075, 0.09, SILVER);
                }
            });
        }
        // Lower transfer rack with a removable instrument carrier.
        self.panel(
            Vec3::new(0., -0.455, LAB_Z),
            Vec3::new(1.17, 0.141, 0.19),
            STEEL,
        );
        if variant == 2 {
            self.mount(
                Vec3::new(0., -0.775, LAB_Z),
                Quat::from_rotation_z(FRAC_PI_2),
                |y| {
                    y.vessel(0.301, 0.809, FOIL);
                    y.drum(Vec3::ZERO, 0.32, 0.195, STEEL);
                },
            );
        }
        self.mount(
            Vec3::new(0., 0., -1.53),
            Quat::from_rotation_x(-FRAC_PI_2),
            |y| {
                y.vessel(0.34, 0.916, GRAPHITE);
                y.drum(Vec3::ZERO, 0.359, 0.697, FOIL);
                y.mount(Vec3::Y * 0.917, Quat::IDENTITY, |y| y.hatch(0.221));
            },
        );
        self.mount(Vec3::Z * LAB_Z, Quat::IDENTITY, |y| {
            y.drum(Vec3::Y * 0.481, 0.268, 0.183, STEEL);
            y.drum(Vec3::Y * 0.554, 0.246, 0.055, BRASS);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tracking_wings_clear_the_docking_lane_and_site() {
        for count in [0, 1, 4, station::MAX_MODULES] {
            let envelope = Vec3::from(Kind::Frontend.clearance(count));
            let mesh = power_wings(count == 0);
            for angle in [-0.74, -0.87, -1.] {
                let q = Quat::from_rotation_x(angle);
                for &p in mesh
                    .attribute(Mesh::ATTRIBUTE_POSITION)
                    .unwrap()
                    .as_float3()
                    .unwrap()
                {
                    let p = power_axis(count, 1.) + q * Vec3::from(p);
                    assert!(p.abs().cmple(envelope).all(), "{p:?} vs {envelope:?}");
                    assert!(p.x > port(count, 1., 1.).x + 1.);
                }
            }
        }
    }
}
