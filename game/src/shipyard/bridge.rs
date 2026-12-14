//! City-scale infrastructure. X spans the bridge, Y measures the distance
//! traveled from the caller, and Z is the local up direction.
use super::*;

#[derive(Clone, Copy)]
pub struct Lane(pub Vec3, pub Vec3, pub Relation);

impl Lane {
    pub fn orientation(axis: Vec3) -> Quat {
        let forward = axis.normalize();
        let x = forward.cross(Vec3::Y).normalize_or(Vec3::X);
        Quat::from_mat3(&Mat3::from_cols(x, forward, x.cross(forward)))
    }

    pub fn mesh(self) -> Mesh {
        let mut y = Yard::default();
        let delta = self.1 - self.0;
        let len = delta.length();
        let mut flow = match self.2 {
            Relation::Uses => ICE,
            Relation::Reads => [0.10, 0.4, 1., 0.],
            Relation::Writes => WARM,
            Relation::Publishes => [0.83, 0.21, 1., 0.],
        };
        flow[3] = -3.;
        let middle = Vec3::Y * len * 0.5;
        let sections = (len / 1.09).round().clamp(1., 64.) as usize;
        let step = len / sections as f32;
        // Pressurized backbone with a separate pair of exposed induction rails.
        y.drum(middle, 0.123, len, GRAPHITE);
        for side in [-1., 1.] {
            let out = Vec3::X * side;
            y.panel(middle + out * 0.32, Vec3::new(0.085, len, 0.119), STEEL);
            y.panel(middle + out * 0.365, Vec3::new(0.045, len, 0.079), flow);
            for sign in [-1., 1.] {
                let flange = Vec3::Z * sign;
                y.panel(
                    middle + out * 0.302 + flange * 0.093,
                    Vec3::new(0.089, len, 0.047),
                    BRASS,
                );
                y.panel(
                    middle + out * 0.282 + flange * 0.124,
                    Vec3::new(0.036, len, 0.029),
                    flow,
                );
                y.panel(
                    middle + out * 0.063 + flange * 0.149,
                    Vec3::new(0.069, len, 0.045),
                    SILVER,
                );
            }
            for i in 0..sections {
                let a = Vec3::Y * step * i as f32;
                let b = a + Vec3::Y * step;
                let c = a.lerp(b, 0.5) + out * 0.289;
                let z = Vec3::Z * 0.127;
                y.beam(a + z, c, 0.046, 0.055, CERAMIC);
                y.beam(b + z, c, 0.046, 0.055, SILVER);
                y.beam(a - z, c, 0.037, 0.046, STEEL);
                y.beam(b - z, c, 0.037, 0.046, BRASS);
            }
        }
        for i in 1..sections {
            let p = Vec3::Y * step * i as f32;
            y.panel(p, Vec3::new(0.794, 0.097, 0.242), STEEL);
            y.panel(p, Vec3::new(0.801, 0.061, 0.26), BRASS);
            if i % 4 == 2 {
                y.sweep(
                    &[
                        (-0.265, 0.205, STEEL),
                        (0.265, 0.205, BRASS),
                        (0.438, 0.124, GRAPHITE),
                        (0.438, -0.124, STEEL),
                        (0.265, -0.205, STEEL),
                        (-0.265, -0.205, CERAMIC),
                        (-0.438, -0.124, GRAPHITE),
                        (-0.438, 0.124, BRASS),
                    ],
                    1,
                    Some(GRAPHITE),
                    |t, x, z| p + Vec3::new(x, (t - 0.5) * 0.428, z),
                );
                for side in [-1., 1.] {
                    let u = p + Vec3::X * side * 0.461;
                    y.panel(u, Vec3::new(0.116, 0.51, 0.26), SILVER);
                    y.panel(
                        u + Vec3::X * side * 0.064,
                        Vec3::new(0.034, 0.286, 0.088),
                        flow,
                    );
                    y.panel(
                        p + Vec3::Z * side * 0.213,
                        Vec3::new(0.26, 0.15, 0.026),
                        CERAMIC,
                    );
                }
            }
        }
        y.finish()
            .rotated_by(Self::orientation(delta))
            .translated_by(self.0)
    }
}

/// The flexible bearing stays enclosed at any angle of arrival. Four
/// maintenance platforms, a traffic control room and two approach lights.
pub fn joint() -> Mesh {
    let mut y = Yard::default();
    y.lathe(
        Vec3::ZERO,
        &[
            (0.005, 0.337, STEEL),
            (0.291, 0.337, BRASS),
            (0.456, 0.242, GRAPHITE),
            (0.498, 0.152, GLASS),
            (0.498, -0.166, STEEL),
            (0.429, -0.274, BRASS),
            (0.298, -0.364, STEEL),
            (0.005, -0.364, GRAPHITE),
        ],
        8,
    );
    for j in 0..4 {
        let a = j as f32 * FRAC_PI_2 + PI * 0.25;
        y.mount(Vec3::ZERO, Quat::from_rotation_y(a), |y| {
            let p = Vec3::Z * 0.432;
            y.panel(p, Vec3::new(0.202, 0.657, 0.174), STEEL);
            y.panel(p + Vec3::Z * 0.093, Vec3::new(0.103, 0.613, 0.049), BRASS);
            y.panel(p + Vec3::Y * 0.336, Vec3::new(0.211, 0.049, 0.23), CERAMIC);
            y.panel(p - Vec3::Y * 0.338, Vec3::new(0.172, 0.046, 0.159), BLUE);
            if j % 2 == 0 {
                y.panel(p + Vec3::Y * 0.478, Vec3::new(0.039, 0.246, 0.039), SILVER);
                y.panel(p + Vec3::Y * 0.605, Vec3::splat(0.073), RED);
            }
        });
    }
    y.sweep(
        &[
            (-0.168, 0.521, CERAMIC),
            (0.173, 0.521, GLASS),
            (0.236, 0.404, WARM),
            (0.236, 0.383, STEEL),
            (0.175, 0.327, STEEL),
            (-0.154, 0.327, STEEL),
            (-0.237, 0.411, GLASS),
        ],
        1,
        Some(STEEL),
        |t, z, h| Vec3::new((t - 0.5) * 0.52, h, z),
    );
    for i in -1..=1 {
        y.panel(
            Vec3::new(0.137 * i as f32, 0.53, 0.),
            Vec3::new(0.085, 0.037, 0.254),
            if i == 0 { WARM } else { STEEL },
        );
    }
    y.finish()
}
