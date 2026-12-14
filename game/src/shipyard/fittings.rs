//! All three service families share this physical mount and equipment scale.
use super::*;
use station::Equipment;

pub fn fitting(kind: Equipment) -> Mesh {
    let mut y = Yard::default();
    for (h, r, d, paint) in [
        (0., 0.32, 0.11, GRAPHITE),
        (0.064, 0.3, 0.045, BRASS),
        (0.105, 0.245, 0.055, STEEL),
        (0.14, 0.215, 0.025, ICE),
        (0.175, 0.19, 0.055, CERAMIC),
    ] {
        y.drum(Vec3::Y * h, r, d, paint);
    }
    match kind {
        Equipment::Dish => y.dish(),
        Equipment::Solar => y.solar(),
        Equipment::Radiator => y.cooler(),
    }
    y.finish()
}

impl Yard {
    fn dish(&mut self) {
        for k in [-1., 1.] {
            self.beam(
                Vec3::new(k * 0.08, 0.16, 0.),
                Vec3::new(k * 0.28, 0.54, -0.08),
                0.095,
                0.09,
                BRASS,
            );
        }
        self.mount(
            Vec3::new(0., 0.58, -0.06),
            Quat::from_rotation_x(0.84),
            |y| {
                y.lathe(
                    Vec3::ZERO,
                    &[
                        (0.002, 0., STEEL),
                        (0.15, 0.01, CERAMIC),
                        (0.32, 0.037, CERAMIC),
                        (0.52, 0.099, CERAMIC),
                        (0.66, 0.164, SILVER),
                        (0.68, 0.178, CERAMIC),
                        (0.798, 0.25, BRASS),
                        (0.823, 0.25, BRASS),
                        (0.824, 0.206, STEEL),
                        (0.52, 0.043, GRAPHITE),
                        (0.28, -0.062, STEEL),
                        (0.002, -0.096, STEEL),
                    ],
                    36,
                );
                for j in 0..12 {
                    let a = j as f32 * TAU / 12.;
                    y.beam(
                        polar(0.17, -0.112, a),
                        polar(0.8, 0.18, a),
                        0.025,
                        0.032,
                        SILVER,
                    );
                    if j % 4 == 0 {
                        y.beam(polar(0.72, 0.19, a), Vec3::Y * 0.85, 0.023, 0.023, GRAPHITE);
                    }
                }
                y.drum(Vec3::Y * 0.84, 0.09, 0.16, BRASS);
                y.drum(Vec3::Y * 0.955, 0.045, 0.078, RED);
            },
        );
    }

    fn solar(&mut self) {
        self.drum(Vec3::Y * 0.55, 0.081, 0.76, BRASS);
        self.mount(Vec3::Y * 0.83, Quat::from_rotation_x(-0.63), |y| {
            y.panel(Vec3::ZERO, Vec3::new(1.74, 0.069, 0.086), CERAMIC);
            for k in [-1., 1.] {
                let arm = Vec3::X * (0.466 * k);
                for row in -1..=1 {
                    let p = arm + Vec3::Z * (row as f32 * 0.49);
                    y.panel(p, Vec3::new(0.76, 0.048, 0.48), BRASS);
                    y.panel(p, Vec3::new(0.717, 0.058, 0.439), [0., 0., 0., -2.]);
                }
                y.panel(arm + Vec3::Z * 0.74, Vec3::new(0.74, 0.034, 0.024), WARM);
            }
            y.panel(Vec3::ZERO, Vec3::new(0.083, 0.09, 1.57), SILVER);
            y.panel(Vec3::Z * 0.78, Vec3::splat(0.061), ICE);
        });
    }

    fn cooler(&mut self) {
        self.cabin(Vec3::Y * 0.28, Vec3::new(1.41, 0.2, 0.73), GRAPHITE);
        for side in [-1., 1.] {
            self.panel(
                Vec3::new(0., 0.27, side * 0.36),
                Vec3::new(1.38, 0.074, 0.063),
                BRASS,
            );
        }
        // The heat pipes support a swept fan of tall, hollow silver fins.
        for i in -4i32..=4 {
            let h = 1.51 - i.abs() as f32 * 0.125;
            let p = Vec3::new(i as f32 * 0.145, 0.32, 0.);
            let tilt = Quat::from_rotation_z(-0.067 * i as f32);
            self.mount(p, tilt, |y| {
                y.panel(
                    Vec3::Y * (h * 0.5 - 0.16),
                    Vec3::new(0.065, h - 0.32, 0.79),
                    SILVER,
                );
                y.panel(
                    Vec3::Y * (h * 0.5 - 0.16),
                    Vec3::new(0.072, h - 0.43, 0.68),
                    GRAPHITE,
                );
                for side in [-1., 1.] {
                    y.panel(
                        Vec3::new(0., h * 0.5 - 0.16, side * 0.4),
                        Vec3::new(0.034, h - 0.31, 0.019),
                        if i % 2 == 0 { WARM } else { BRASS },
                    );
                }
                y.panel(
                    Vec3::Y * (h - 0.32),
                    Vec3::new(0.074, 0.044, 0.815),
                    CERAMIC,
                );
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_fitting_stays_inside_its_slot() {
        for gear in Equipment::ALL {
            let mesh = fitting(gear);
            let vertices = mesh
                .attribute(Mesh::ATTRIBUTE_POSITION)
                .unwrap()
                .as_float3()
                .unwrap();
            assert!(vertices.len() > 1000);
            for &[x, y, z] in vertices {
                assert!(
                    x.abs() <= 0.89 && z.abs() < 0.89 && (-0.1..1.59).contains(&y),
                    "{gear:?} {x} {y} {z}"
                );
            }
        }
    }
}
