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
        // Paraboloid of revolution. The phase center of the feed horn sits
        // at the focus, suspended from three reinforced rim segments.
        const FOCUS: f32 = 0.553;
        const R: f32 = 0.732;
        const VERTEX: f32 = 0.113;
        let depth = |r: f32| VERTEX + r * r / (4. * FOCUS);
        let at = |r: f32, angle: f32| polar(r, depth(r), angle);
        self.mount(Vec3::ZERO, Quat::from_rotation_z(FRAC_PI_2), |y| {
            y.drum(Vec3::ZERO, 0.062, 0.322, STEEL);
            y.drum(Vec3::ZERO, 0.046, 0.359, BRASS);
        });
        self.drum(Vec3::Y * 0.068, 0.121, 0.099, GRAPHITE);
        self.drum(Vec3::Y * 0.104, 0.136, 0.032, BRASS);
        self.drum(Vec3::Y * 0.122, 0.077, 0.026, STEEL);
        for k in 0..12 {
            let a = k as f32 * TAU / 12.;
            let sheet = if k % 2 == 0 {
                [0.57, 0.566, 0.526, 0.]
            } else {
                [0.496, 0.505, 0.501, 0.]
            };
            let step = TAU / 12.;
            for i in 0..5 {
                let r = 0.101 + (R - 0.101) * i as f32 / 5.;
                let next = 0.101 + (R - 0.101) * (i + 1) as f32 / 5.;
                // Independent face sheets on each rib with a dark composite back.
                for j in 0..4 {
                    let u = a + step * j as f32 / 4.;
                    let v = u + step / 4.;
                    let [p, q, s, t] = [at(r, u), at(next, u), at(next, v), at(r, v)];
                    self.quad(p, q, s, t, sheet);
                    let d = Vec3::Y * 0.014;
                    self.quad(p - d, t - d, s - d, q - d, STEEL);
                }
                self.beam(at(r, a), at(next, a), 0.007, 0.007, SILVER);
            }
            self.beam(
                polar(0.093, 0.035, a),
                at(0.457, a) - Vec3::Y * 0.091,
                0.021,
                0.018,
                BRASS,
            );
            self.beam(
                at(0.457, a) - Vec3::Y * 0.091,
                at(R, a) - Vec3::Y * 0.014,
                0.019,
                0.019,
                BRASS,
            );
            self.beam(
                at(0.457, a) - Vec3::Y * 0.091,
                at(0.457, a),
                0.018,
                0.016,
                SILVER,
            );
            self.beam(
                at(0.457, a) - Vec3::Y * 0.091,
                at(0.457, a + step) - Vec3::Y * 0.091,
                0.012,
                0.016,
                STEEL,
            );
            if k % 4 == 0 {
                self.beam(
                    at(R, a),
                    polar(0.039, VERTEX + FOCUS + 0.047, a),
                    0.014,
                    0.014,
                    GRAPHITE,
                );
                self.panel(at(R, a), Vec3::splat(0.043), BRASS);
            }
        }
        let h = depth(R);
        self.lathe(
            Vec3::Y * h,
            &[
                (R - 0.012, 0.008, BRASS),
                (R + 0.008, 0.008, STEEL),
                (R + 0.008, -0.028, SILVER),
                (R - 0.012, -0.028, GRAPHITE),
            ],
            48,
        );
        self.lathe(
            Vec3::Y * (VERTEX + FOCUS),
            &[
                (0.001, 0.083, STEEL),
                (0.042, 0.083, BRASS),
                (0.036, 0.042, GRAPHITE),
                (0.034, 0.032, BRASS),
                (0.064, -0.022, SILVER),
                (0.051, -0.022, GRAPHITE),
                (0.001, 0.019, GRAPHITE),
            ],
            16,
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
                    Equipment::Dish => {
                        Quat::from_rotation_y(0.74 * angle)
                            * Quat::from_rotation_x(0.56 + 0.18 * angle)
                    }
                    Equipment::Solar => Quat::from_rotation_x(-0.87 + 0.13 * angle),
                    Equipment::Radiator => Quat::from_rotation_y(PI * angle),
                };
                for &v in vertices {
                    let p = q * Vec3::from(v)
                        + if gear != Equipment::Radiator {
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
