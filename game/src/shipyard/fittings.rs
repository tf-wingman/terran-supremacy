//! Interchangeable equipment for all three families. Each assembly pivots
//! about the center of its roof adapter.
use super::*;
use station::Equipment;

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
        // Hinge at the attachment, with a separate yoke for each bank of cells.
        self.mount(Vec3::ZERO, Quat::from_rotation_z(FRAC_PI_2), |y| {
            y.drum(Vec3::ZERO, 0.097, 0.395, STEEL);
            y.drum(Vec3::ZERO, 0.079, 0.41, WARM);
        });
        for side in [-1., 1.] {
            let pivot = Vec3::new(side * 0.187, 0.304, 0.);
            self.beam(Vec3::X * (side * 0.14), pivot, 0.089, 0.1, BRASS);
            self.mount(pivot, Quat::from_rotation_z(-side * 0.43), |y| {
                y.panel(Vec3::ZERO, Vec3::new(0.096, 0.092, 1.35), STEEL);
                for k in [-1., 1.] {
                    y.panel(Vec3::Z * (0.67 * k), Vec3::new(0.109, 0.102, 0.074), BRASS);
                    y.panel(
                        Vec3::new(0., 0.579, k * 0.644),
                        Vec3::new(0.062, 1.18, 0.042),
                        SILVER,
                    );
                }
                for col in -1..=1 {
                    for row in 0..2 {
                        let center = Vec3::new(0., 0.335 + row as f32 * 0.552, col as f32 * 0.427);
                        y.panel(center, Vec3::new(0.035, 0.543, 0.415), BRASS);
                        // Draw in the plane of a wafer to keep its film grid local.
                        y.mount(center, Quat::from_rotation_z(FRAC_PI_2), |y| {
                            y.panel(Vec3::ZERO, Vec3::new(0.51, 0.047, 0.386), PHOTOVOLTAIC);
                        });
                    }
                }
                y.panel(
                    Vec3::new(0., 0.613, 0.),
                    Vec3::new(0.078, 0.033, 1.265),
                    CERAMIC,
                );
                y.panel(
                    Vec3::new(0., 1.191, 0.),
                    Vec3::new(0.062, 0.052, 1.334),
                    BRASS,
                );
                y.panel(Vec3::new(0., 1.202, 0.61), Vec3::splat(0.058), ICE);
            });
        }
    }

    fn radiator_banks(&mut self) {
        // Liquid manifolds feed two banks of splayed heat pipes. The hot
        // throats give way to cooler, wider fins near the tips.
        self.panel(Vec3::Y * 0.075, Vec3::new(0.59, 0.19, 0.604), GRAPHITE);
        for side in [-1., 1.] {
            self.mount(
                Vec3::new(side * 0.18, 0.095, 0.),
                Quat::from_rotation_z(-side * 0.307),
                |y| {
                    y.mount(Vec3::ZERO, Quat::from_rotation_x(FRAC_PI_2), |y| {
                        y.drum(Vec3::ZERO, 0.106, 1.225, STEEL);
                        y.drum(Vec3::ZERO, 0.073, 1.259, BRASS);
                    });
                    for k in [-1., 1.] {
                        let foot = Vec3::Z * k * 0.4;
                        let tip = foot + Vec3::Y * 1.312;
                        y.beam(foot, tip, 0.068, 0.068, BRASS);
                        y.beam(
                            foot + Vec3::X * side * 0.086,
                            tip + Vec3::X * side * 0.086,
                            0.049,
                            0.052,
                            SILVER,
                        );
                        y.panel(tip, Vec3::splat(0.085), WARM);
                    }
                    for row in 0..9 {
                        let t = row as f32 / 8.;
                        let p = Vec3::Y * (0.152 + 1.069 * t);
                        let length = 1.21 - 0.23 * t;
                        let thermal = [1., 0.12 + 0.20 * t, 0.014, -4.];
                        y.panel(
                            p,
                            Vec3::new(0.213, 0.097, length),
                            if row == 8 { CERAMIC } else { STEEL },
                        );
                        y.panel(
                            p - Vec3::Y * 0.048,
                            Vec3::new(0.156, 0.058, length - 0.065),
                            thermal,
                        );
                        for sign in [-1., 1.] {
                            y.panel(
                                p + Vec3::Z * sign * length * 0.5,
                                Vec3::new(0.198, 0.063, 0.022),
                                if row % 4 == 0 { BRASS } else { GRAPHITE },
                            );
                        }
                    }
                },
            );
        }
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
                    Equipment::Solar => Quat::from_rotation_x(0.13 * angle),
                    Equipment::Radiator => Quat::IDENTITY,
                };
                for &v in vertices {
                    let p = q * Vec3::from(v);
                    assert!(
                        p.x.abs() <= 0.9 && p.z.abs() < 0.9 && (-0.108..1.56).contains(&p.y),
                        "{gear:?} {p}"
                    );
                }
            }
        }
    }
}
