//! A two-link inspection boom. The shoulder carriage rides on the
//! rack guideway, and the wrist optics always look back at the rack.
use super::*;

const LINK: f32 = 0.579;
const CYCLE: f32 = 7.1;
const TRAVEL: f32 = 4.4;

fn ease(phase: f32, start: f32, end: f32) -> f32 {
    let t = ((phase - start) / (end - start)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

impl InspectionRail {
    /// The two sides inspect their own decks on staggered schedules.
    pub fn pose(self, t: f32, forearm: bool) -> Transform {
        let side = self.top.x.signum();
        let clock = if side < 0. { t + 3.1 } else { t };
        // Split the same quotient so a rounded stop cannot skip a deck.
        let progress = clock / CYCLE;
        let phase = progress.fract() * CYCLE;
        let next = |i: usize| {
            let n = self.stops - 1;
            let index = n.abs_diff(i % (2 * n).max(1));
            self.stop(index)
        };
        let leg = progress.floor() as usize;
        let travel = ease(phase, TRAVEL, CYCLE);
        let base = next(leg).lerp(next(leg + 1), travel) + Vec3::Z * 0.198;
        // Fold clear before moving the carriage. Equal link lengths with
        // opposite inclinations keep the camera level with the couplings.
        let extension = ease(phase, 0.22, 2.34) - ease(phase, 2.69, 4.24);
        let angle = 1.276 - 0.868 * extension;
        let outward = if side < 0. { PI } else { 0. };
        let shoulder = Quat::from_rotation_z(outward - side * angle);
        if forearm {
            let elbow = base + shoulder * Vec3::X * LINK + Vec3::Z * 0.113;
            Transform::from_translation(elbow)
                .with_rotation(Quat::from_rotation_z(outward + side * angle))
        } else {
            Transform::from_translation(base).with_rotation(shoulder)
        }
    }
}

pub fn inspection_boom(forearm: bool) -> Mesh {
    let mut y = Yard::default();
    let x = Vec3::X * LINK;
    // Insulated boom tube with clamp collars and an external data line.
    y.mount(x * 0.5, Quat::from_rotation_z(-FRAC_PI_2), |y| {
        y.drum(Vec3::ZERO, 0.066, LINK - 0.067, CERAMIC);
        for sign in [-1., 1.] {
            y.drum(Vec3::Y * sign * 0.154, 0.077, 0.038, BRASS);
        }
        y.panel(
            Vec3::Y * 0.031 + Vec3::Z * 0.067,
            Vec3::new(0.051, 0.092, 0.01),
            GRAPHITE,
        );
        y.panel(
            Vec3::Y * 0.037 + Vec3::Z * 0.073,
            Vec3::new(0.037, 0.016, 0.008),
            CERAMIC,
        );
        y.panel(Vec3::X * 0.071, Vec3::new(0.021, LINK, 0.031), STEEL);
    });
    y.mount(Vec3::ZERO, Quat::from_rotation_x(FRAC_PI_2), |y| {
        let r = if forearm { 0.102 } else { 0.134 };
        let depth = if forearm { 0.193 } else { 0.267 };
        y.drum(Vec3::Y * (0.087 - depth * 0.5), r, depth, GRAPHITE);
        y.drum(Vec3::Y * 0.031, r + 0.008, 0.071, FOIL);
        y.drum(Vec3::Y * 0.094, r * 0.79, 0.042, SILVER);
        y.drum(Vec3::Y * 0.117, r * 0.49, 0.014, STEEL);
        y.panel(Vec3::Y * 0.127, Vec3::new(0.069, 0.009, 0.017), WARM);
    });
    if forearm {
        y.mount(x, Quat::from_rotation_x(-FRAC_PI_2), |y| {
            y.drum(Vec3::Y * 0.059, 0.097, 0.277, STEEL);
            y.drum(Vec3::Y * 0.139, 0.108, 0.087, FOIL);
            y.drum(Vec3::Y * 0.257, 0.082, 0.142, GRAPHITE);
            y.drum(Vec3::Y * 0.321, 0.066, 0.042, GLASS);
            y.drum(Vec3::NEG_Y * 0.083, 0.054, 0.02, ICE);
        });
    } else {
        y.mount(x, Quat::from_rotation_x(FRAC_PI_2), |y| {
            y.drum(Vec3::ZERO, 0.096, 0.142, STEEL);
        });
    }
    y.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrist_clears_the_panels_and_folds_before_travel() {
        let boom = [false, true].map(inspection_boom);
        for count in 1..=station::MAX_MODULES {
            for rail in inspection_rails(count) {
                let mut prev = rail.pose(0., false);
                for step in 1..=360 {
                    let time = step as f32 * CYCLE / 90.;
                    let upper = rail.pose(time, false);
                    let lower = rail.pose(time, true);
                    let a = upper.translation;
                    let b = lower.translation;
                    let c = lower.transform_point(Vec3::X * LINK);
                    assert!(
                        (upper.transform_point(Vec3::X * LINK) + Vec3::Z * 0.113 - b).length()
                            < 0.0001
                    );
                    assert!((a.y - c.y).abs() < 0.0001);
                    let travel = a.distance(prev.translation);
                    assert!(travel < 0.12, "{rail:?} at {time} moved {travel}");
                    if travel > 0.0001 {
                        assert!((a.x - c.x).abs() < 0.34);
                    }
                    prev = upper;
                    if count == 4 && step % 4 == 0 {
                        for (mesh, pose) in boom.iter().zip([upper, lower]) {
                            for &p in mesh
                                .attribute(Mesh::ATTRIBUTE_POSITION)
                                .unwrap()
                                .as_float3()
                                .unwrap()
                            {
                                let v = pose.transform_point(Vec3::from(p));
                                assert!(
                                    v.abs().cmple(Kind::Database.clearance(count).into()).all()
                                );
                                assert!(v.x.abs() > 0.47 && v.x.abs() < RACK_END && v.z > 0.96);
                            }
                        }
                    }
                }
            }
        }
    }
}
