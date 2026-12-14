//! Interchangeable equipment for all three families. Each assembly pivots
//! about the center of its roof adapter.
use super::*;
use station::Equipment;

pub const PIVOT: f32 = 0.746;

pub fn mast() -> Mesh {
    let mut y = Yard::default();
    y.lathe(
        Vec3::ZERO,
        &[
            (0.001, PIVOT + 0.055, SILVER),
            (0.074, PIVOT + 0.02, GRAPHITE),
            (0.074, PIVOT - 0.068, BRASS),
            (0.048, PIVOT - 0.086, CERAMIC),
            (0.048, 0.152, GRAPHITE),
            (0.123, 0.091, BRASS),
            (0.154, 0.068, STEEL),
            (0.154, -0.037, GRAPHITE),
            (0.001, -0.037, GRAPHITE),
        ],
        16,
    );
    for i in 0..3 {
        let a = TAU * i as f32 / 3.;
        y.beam(
            polar(0.133, 0.058, a),
            polar(0.041, 0.49, a),
            0.019,
            0.019,
            SILVER,
        );
    }
    y.beam(
        Vec3::new(0., 0.09, 0.066),
        Vec3::new(0., PIVOT - 0.026, 0.066),
        0.026,
        0.018,
        BRASS,
    );
    y.finish()
}

pub fn fitting(kind: Equipment) -> Mesh {
    let mut y = Yard::default();
    match kind {
        Equipment::Dish => y.reflector(),
        Equipment::Solar => y.wafers(),
        Equipment::Radiator => y.radiator_banks(),
    }
    y.finish()
}

impl Yard {
    fn reflector(&mut self) {
        self.lathe(
            Vec3::ZERO,
            &[
                (0.001, 0.142, GRAPHITE),
                (0.219, 0.142, BRASS),
                (0.254, 0.108, STEEL),
                (0.254, 0.076, BLUE),
                (0.254, 0.052, GRAPHITE),
                (0.29, -0.025, GRAPHITE),
                (0.01, -0.025, STEEL),
            ],
            16,
        );
        for k in [-1., 1.] {
            let hinge = Vec3::new(k * 0.274, 0.588, -0.129);
            self.beam(
                Vec3::new(0.158 * k, 0.112, 0.084),
                hinge,
                0.092,
                0.081,
                BRASS,
            );
            self.beam(
                Vec3::new(0.158 * k, 0.112, -0.121),
                hinge,
                0.063,
                0.065,
                SILVER,
            );
            self.mount(hinge, Quat::from_rotation_z(FRAC_PI_2), |y| {
                y.drum(Vec3::ZERO, 0.097, 0.153, GRAPHITE);
                y.drum(Vec3::ZERO, 0.054, 0.161, CERAMIC);
            });
        }
        self.mount(
            Vec3::new(0., 0.671, -0.075),
            Quat::from_rotation_x(0.826),
            |y| {
                // The feed hangs at the focus of sixteen individually backed petals.
                let focus = 0.529;
                let dish = |r: f32| r * r / (4. * focus);
                for j in 0..16 {
                    let a = j as f32 * TAU / 16.;
                    let silver = [0.72, 0.735, 0.73, 0.];
                    let profile = [
                        (0.1, dish(0.1), GRAPHITE),
                        (0.246, dish(0.246), silver),
                        (0.435, dish(0.435), silver),
                        (0.615, dish(0.615), if j % 4 == 0 { BRASS } else { CERAMIC }),
                        (0.746, dish(0.746), GRAPHITE),
                        (0.804, dish(0.804), BRASS),
                        (0.804, dish(0.804) - 0.036, STEEL),
                        (0.61, dish(0.61) - 0.04, STEEL),
                        (0.429, dish(0.429) - 0.053, GRAPHITE),
                        (0.245, dish(0.245) - 0.062, STEEL),
                        (0.1, -0.07, STEEL),
                    ];
                    y.sweep(&profile, 3, None, |t, r, h| polar(r, h, a + t * TAU / 16.));
                    y.beam(
                        polar(0.243, dish(0.243), a),
                        polar(0.505, dish(0.505), a),
                        0.011,
                        0.011,
                        STEEL,
                    );
                    y.beam(
                        polar(0.505, dish(0.505), a),
                        polar(0.804, dish(0.804), a),
                        0.011,
                        0.011,
                        GRAPHITE,
                    );
                    y.beam(
                        polar(0.115, -0.12, a),
                        polar(0.801, dish(0.801) - 0.038, a),
                        0.036,
                        0.032,
                        if j % 2 == 0 { BRASS } else { SILVER },
                    );
                    if j % 4 == 0 {
                        y.beam(
                            polar(0.661, dish(0.661), a),
                            Vec3::Y * focus,
                            0.022,
                            0.019,
                            GRAPHITE,
                        );
                    }
                }
                y.drum(Vec3::Y * (-0.05), 0.133, 0.155, STEEL);
                y.drum(Vec3::Y * 0.026, 0.097, 0.044, ICE);
                y.drum(Vec3::Y * focus, 0.083, 0.167, BRASS);
                y.drum(Vec3::Y * (focus + 0.091), 0.052, 0.043, ICE);
            },
        );
    }

    fn wafers(&mut self) {
        // The rear bearing sits above the two-axis drive. The blanket clears
        // the incoming shaft even on an end-mounted data rack.
        self.mount(Vec3::ZERO, Quat::from_rotation_x(FRAC_PI_2), |y| {
            y.drum(Vec3::Y * 0.045, 0.078, 0.16, STEEL);
            y.drum(Vec3::Y * 0.069, 0.087, 0.038, BRASS);
        });
        self.mount(Vec3::new(0., -0.685, 0.134), Quat::IDENTITY, |y| {
            y.solar_wing(1.063, 1.37)
        });
    }

    fn radiator_banks(&mut self) {
        // Rotary fluid union. Feed and return follow opposite faces of the
        // spine. Each hinged panel has its own connection to both headers.
        self.drum(Vec3::Y * 0.041, 0.138, 0.152, STEEL);
        self.drum(Vec3::Y * 0.082, 0.141, 0.033, BRASS);
        self.panel(Vec3::Y * 0.77, Vec3::new(0.082, 1.365, 0.067), GRAPHITE);
        for side in [-1., 1.] {
            let riser = Vec3::new(0., 0.74, 0.048 * side);
            self.drum(riser, 0.018, 1.36, SILVER);
            self.drum(riser + Vec3::Y * 0.632, 0.024, 0.066, BRASS);
            for i in 0..4 {
                let p = Vec3::new(side * 0.409, 0.301 + i as f32 * 0.317, 0.);
                self.panel(p, Vec3::new(0.657, 0.303, 0.028), [0.82, 0.84, 0.86, -4.]);
                for edge in [-1., 1.] {
                    self.panel(
                        p + Vec3::Y * (edge * 0.147),
                        Vec3::new(0.674, 0.012, 0.038),
                        SILVER,
                    );
                    self.panel(
                        p + Vec3::X * (edge * 0.333),
                        Vec3::new(0.016, 0.297, 0.038),
                        STEEL,
                    );
                    let joint = Vec3::new(0., p.y + edge * 0.095, edge * 0.046);
                    self.beam(
                        joint,
                        joint + Vec3::new(0.137 * side, 0., -edge * 0.031),
                        0.018,
                        0.02,
                        BRASS,
                    );
                }
                self.panel(
                    p - Vec3::X * (side * 0.356),
                    Vec3::new(0.081, 0.082, 0.065),
                    STEEL,
                );
                self.panel(
                    p + Vec3::X * (side * 0.348),
                    Vec3::new(0.02, 0.071, 0.041),
                    BRASS,
                );
            }
        }
        self.panel(Vec3::Y * 1.441, Vec3::new(0.144, 0.042, 0.11), CERAMIC);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_motion_of_each_fitting_stays_in_one_bay() {
        for gear in Equipment::ALL {
            let mesh = fitting(gear);
            let vertices = mesh
                .attribute(Mesh::ATTRIBUTE_POSITION)
                .unwrap()
                .as_float3()
                .unwrap();
            assert!(vertices.len() > 1000);
            for step in -8..=8 {
                let angle = step as f32 / 8.;
                let q = match gear {
                    Equipment::Dish => Quat::from_rotation_y(0.78 * angle),
                    Equipment::Solar => Quat::from_rotation_x(-0.87 + 0.13 * angle),
                    Equipment::Radiator => Quat::from_rotation_y(PI * angle),
                };
                for &v in vertices {
                    let p = q * Vec3::from(v)
                        + if gear == Equipment::Solar {
                            Vec3::Y * PIVOT
                        } else {
                            Vec3::ZERO
                        };
                    assert!(
                        p.x.abs() <= 0.9 && p.z.abs() < 0.9 && (-0.108..1.56).contains(&p.y),
                        "{gear:?} {p}"
                    );
                }
            }
        }
    }
}
