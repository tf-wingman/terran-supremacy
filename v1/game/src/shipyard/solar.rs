//! Photovoltaic wings in deployment coordinates. +Y follows the extension
//! mast from its canister, +Z faces the Sun. Only the active surface has cells.
use super::*;

const HARNESS: Paint = [0.68, 0.24, 0.035, -6.];
const BACKSHEET: Paint = [0.27, 0.083, 0.014, -5.];

impl Yard {
    pub(super) fn solar_wing(&mut self, width: f32, length: f32) {
        let gap = width * 0.056;
        let edge = width * 0.497;
        let half = (edge - gap) * 0.5;
        let thick = 0.009;
        let end = Vec3::Y * length;
        // Open mast, with diagonal battens between its three longerons.
        let a = Vec3::X * (gap * 0.72);
        let b = -a;
        let c = Vec3::NEG_Z * gap;
        let bays = (length / (gap * 1.45)).round() as usize;
        for (u, v) in [(a, b), (b, c), (c, a)] {
            self.beam(u, end + u, 0.013, 0.013, SILVER);
            for i in 0..bays {
                let at = end * (i as f32 / bays as f32);
                self.beam(at + u, at + v, 0.008, 0.008, STEEL);
                self.beam(at + u, at + v + end / bays as f32, 0.008, 0.008, CERAMIC);
            }
        }
        for (p, h) in [(Vec3::ZERO, 0.046), (end, 0.028)] {
            self.panel(p, Vec3::new(width, h, 0.036), SILVER);
            self.panel(
                p - Vec3::Z * 0.034,
                Vec3::new(0.19, h * 1.4, 0.105),
                GRAPHITE,
            );
            for k in [-1., 1.] {
                self.panel(
                    p + Vec3::X * (k * width * 0.46),
                    Vec3::new(0.061, h * 1.25, 0.049),
                    BRASS,
                );
            }
        }
        let rows = (length / 0.31).round().max(2.) as usize;
        // Each fold carries an integer number of strings. Keep cells and
        // rear contacts in registration, including on the mirrored blanket.
        let columns = (2. * half / 0.123).round().max(1.) * 4.;
        let per_fold = (length / rows as f32 / 0.127).round().max(1.) * 6.;
        for side in [-1., 1.] {
            let center = Vec3::X * ((edge + gap) * 0.5 * side);
            for x in [gap, edge] {
                let p = Vec3::X * x * side;
                self.beam(p, p + end, 0.014, 0.012, BRASS);
                self.beam(
                    p - Vec3::Z * thick,
                    p + end - Vec3::Z * thick,
                    0.009,
                    0.011,
                    HARNESS,
                );
            }
            for i in 0..rows {
                let middle = center + end * ((i as f32 + 0.5) / rows as f32);
                let x = Vec3::X * half;
                let y = Vec3::Y * (length / rows as f32 * 0.5 - 0.003);
                let p = middle + Vec3::Z * thick * 0.5;
                let q = middle - Vec3::Z * thick * 0.5;
                let start = self.uv.len();
                self.quad(p - x - y, p + x - y, p + x + y, p - x + y, PHOTOVOLTAIC);
                self.quad(q + x - y, q - x - y, q - x + y, q + x + y, BACKSHEET);
                let [u, v] = if side > 0. {
                    [0., columns]
                } else {
                    [columns, 0.]
                };
                let t = per_fold * i as f32;
                let top = t + per_fold;
                self.uv[start..].copy_from_slice(&[
                    [u, t],
                    [v, t],
                    [v, top],
                    [u, top],
                    [v, t],
                    [u, t],
                    [u, top],
                    [v, top],
                ]);
                // Transverse hinges close the folds and carry the jumpers.
                self.panel(middle - y, Vec3::new(half * 2., 0.009, 0.013), HARNESS);
                for sign in [-1., 1.] {
                    self.panel(
                        middle - y + x * sign * 0.89,
                        Vec3::new(0.034, 0.018, 0.018),
                        SILVER,
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn photovoltaic_surface_and_insulation_are_on_opposite_sides_of_the_mast() {
        let mut y = Yard::default();
        y.solar_wing(1.2, 2.4);
        let mut cells = 0;
        for ((&p, &n), &material) in y.pos.iter().zip(&y.normals).zip(&y.colors) {
            if material == PHOTOVOLTAIC || material == BACKSHEET {
                let sign = if material == PHOTOVOLTAIC {
                    cells += 1;
                    1.
                } else {
                    -1.
                };
                assert!(p[2] * sign > 0. && n[2] * sign > 0.999);
                assert!(p[0].abs() > 0.06);
            }
        }
        assert_eq!(cells, 8 * 2 * 4);
        for (i, face) in y.colors.iter().enumerate() {
            if *face == PHOTOVOLTAIC {
                let [u, v] = y.uv[i];
                assert_eq!(u % 4., 0.);
                assert_eq!(v % 6., 0.);
                // The next quad is wound in reverse on the other side.
                let back = (i ^ 1) + 4;
                assert_eq!(y.colors[back], BACKSHEET);
                assert_eq!(y.uv[i], y.uv[back]);
                assert_eq!(y.pos[i][..2], y.pos[back][..2]);
            }
        }
    }
}
