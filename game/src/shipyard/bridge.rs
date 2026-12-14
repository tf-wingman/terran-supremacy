//! Pressure tunnels run inside a structural box truss. Route markers follow
//! the conduits in local +Y from the caller to its dependency.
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
            (0.318, 0.154, GRAPHITE),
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
