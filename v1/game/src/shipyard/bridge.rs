//! Pressure tunnels run inside a structural box truss. Route markers follow
//! the conduits in local +Y from the caller to its dependency.
use super::*;

const STOP: f32 = 1.12;
const CENTER: f32 = 0.516;
const MIN_RUN: f32 = 3.12;

#[derive(Clone, Copy)]
pub struct ShuttleRun {
    start: Vec3,
    direction: Vec3,
    attitude: Quat,
    distance: f32,
}

impl ShuttleRun {
    /// Trapezoidal velocity with a dwell at each end. Travel is reversible,
    /// while the signals below the rail always follow the software edge.
    pub fn pose(self, t: f32) -> Transform {
        let ramp = 0.86;
        let leg = (self.distance / 1.52 + ramp).max(2. * ramp);
        let dwell = 0.73;
        let period = leg + dwell;
        let phase = (t + self.start.dot(Vec3::new(0.721, 0.326, 0.133))).rem_euclid(2. * period);
        let u = (period - (phase - period).abs() - dwell * 0.5).clamp(0., leg);
        let speed = self.distance / (leg - ramp);
        let offset = if u < ramp {
            speed * u * u / (2. * ramp)
        } else if u > leg - ramp {
            self.distance - speed * (leg - u).powi(2) / (2. * ramp)
        } else {
            speed * (u - 0.5 * ramp)
        };
        Transform::from_translation(self.start + self.direction * offset)
            .with_rotation(self.attitude)
    }
}

#[derive(Clone, Copy)]
pub struct Lane(pub Vec3, pub Vec3, pub Relation);

impl Lane {
    pub fn orientation(axis: Vec3) -> Quat {
        let forward = axis.normalize();
        let x = forward.cross(Vec3::Y).normalize_or(Vec3::X);
        Quat::from_mat3(&Mat3::from_cols(x, forward, x.cross(forward)))
    }

    pub fn carriage(self) -> Option<ShuttleRun> {
        let delta = self.1 - self.0;
        let len = delta.length();
        if len < MIN_RUN {
            return None;
        }
        let q = Self::orientation(delta);
        Some(ShuttleRun {
            start: self.0 + q * Vec3::new(0., STOP, CENTER),
            direction: q * Vec3::Y,
            attitude: q * Quat::from_rotation_x(FRAC_PI_2),
            distance: len - 2. * STOP,
        })
    }

    pub fn mesh(self) -> Mesh {
        let mut y = Yard::default();
        let delta = self.1 - self.0;
        let len = delta.length();
        let mut markers = match self.2 {
            Relation::Uses => ICE,
            Relation::Reads => [0.15, 0.42, 1., 0.],
            Relation::Writes => WARM,
            Relation::Publishes => [0.83, 0.21, 1., 0.],
        };
        markers[3] = -3.;
        let center = Vec3::Y * (len * 0.5);
        let bays = (len / 0.641).round().clamp(1., 96.) as usize;
        y.drum(center, 0.126, len, STEEL);
        y.truss(len, 0.36, bays);
        for side in [-1., 1.] {
            // Insulated power lines below, inset signalling on the upper rail.
            let line = center + Vec3::new(side * 0.181, 0., 0.181);
            y.panel(line, Vec3::new(0.034, len, 0.038), BRASS);
            y.panel(
                line + Vec3::Z * 0.023,
                Vec3::new(0.027, len, 0.014),
                markers,
            );
            y.panel(
                line + Vec3::new(side * 0.022, 0., 0.),
                Vec3::new(0.012, len, 0.031),
                markers,
            );
            y.panel(
                center + Vec3::new(side * 0.081, 0., -0.135),
                Vec3::new(0.044, len, 0.047),
                CERAMIC,
            );
        }
        for i in (1..bays).step_by(3) {
            let p = Vec3::Y * (len * i as f32 / bays as f32);
            y.drum(p, 0.15, 0.105, FOIL);
            y.drum(p + Vec3::Y * 0.064, 0.16, 0.024, SILVER);
            for side in [-1., 1.] {
                let p = p + Vec3::X * side * 0.181;
                y.panel(p, Vec3::new(0.081, 0.125, 0.37), STEEL);
                y.panel(
                    p + Vec3::X * side * 0.045,
                    Vec3::new(0.025, 0.084, 0.269),
                    BRASS,
                );
            }
        }
        if len >= MIN_RUN {
            y.panel(
                center + Vec3::Z * 0.226,
                Vec3::new(0.084, len - 1., 0.048),
                SILVER,
            );
            for i in 1..bays {
                let p = Vec3::Y * (len * i as f32 / bays as f32);
                y.panel(p + Vec3::Z * 0.186, Vec3::new(0.314, 0.047, 0.052), STEEL);
            }
            for side in [-1., 1.] {
                let stop = center + Vec3::Y * side * (len * 0.5 - STOP + 0.482);
                y.panel(
                    stop + Vec3::Z * 0.349,
                    Vec3::new(0.163, 0.103, 0.356),
                    GRAPHITE,
                );
                y.drum(stop + Vec3::Z * CENTER, 0.147, 0.085, STEEL);
                y.drum(stop + Vec3::Z * CENTER, 0.128, 0.121, BRASS);
                y.panel(stop + Vec3::Z * 0.676, Vec3::splat(0.06), WARM);
            }
        }
        y.finish()
            .rotated_by(Self::orientation(delta))
            .translated_by(self.0)
    }
}

/// An insulated elbow with a removable inspection cover and lifting lugs.
pub fn joint() -> Mesh {
    let mut y = Yard::default();
    y.lathe(
        Vec3::ZERO,
        &[
            (0.004, 0.349, STEEL),
            (0.151, 0.349, BRASS),
            (0.179, 0.31, SILVER),
            (0.256, 0.246, FOIL),
            (0.316, 0.154, GRAPHITE),
            (0.343, 0.071, STEEL),
            (0.343, -0.073, GRAPHITE),
            (0.316, -0.154, FOIL),
            (0.251, -0.247, SILVER),
            (0.148, -0.319, STEEL),
            (0.003, -0.319, GRAPHITE),
        ],
        16,
    );
    y.drum(Vec3::Y * 0.351, 0.134, 0.032, SILVER);
    y.drum(Vec3::Y * 0.37, 0.074, 0.015, GRAPHITE);
    for i in 0..6 {
        let a = i as f32 * TAU / 6.;
        y.block(
            polar(0.221, 0.267, a),
            Vec3::new(0.054, 0.111, 0.067),
            a,
            BRASS,
        );
        y.block(
            polar(0.221, 0.327, a),
            Vec3::new(0.037, 0.02, 0.037),
            a,
            if i == 0 { RED } else { STEEL },
        );
        y.block(
            polar(0.204, -0.249, a),
            Vec3::new(0.035, 0.09, 0.071),
            a,
            GRAPHITE,
        );
    }
    y.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capsules_follow_the_support_rail_and_stop_before_the_buffer() {
        assert!(
            Lane(Vec3::ZERO, Vec3::Y * 2., Relation::Uses)
                .carriage()
                .is_none()
        );
        for end in [Vec3::Y * 10., Vec3::new(-1., -3.1, 5.), Vec3::NEG_Z * 18.] {
            let run = Lane(Vec3::ZERO, end, Relation::Reads).carriage().unwrap();
            let local = Lane::orientation(end).inverse();
            let mut previous = run.pose(0.).translation;
            let mut stopped = [0, 0];
            for i in 1..=2000 {
                let pose = run.pose(i as f32 / 60.);
                let p = local * pose.translation;
                assert!(p.x.abs() < 0.001 && (p.z - CENTER).abs() < 0.001);
                assert!(p.y >= STOP - 0.001 && p.y <= end.length() - STOP + 0.001);
                assert!(pose.translation.distance(previous) < 1.53 / 60.);
                if pose.translation.distance(previous) < 0.00001 {
                    stopped[usize::from(p.y > end.length() / 2.)] += 1;
                }
                previous = pose.translation;
            }
            assert!(stopped.into_iter().all(|frames| frames >= 40));
        }
    }
}
