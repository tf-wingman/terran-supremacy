//! Reusable flight hardware. An assembly's local Y axis follows its length.
use super::*;

impl Yard {
    /// Box truss from one bulkhead to the next. Cross frames and diagonals
    /// share the four load-bearing chords, leaving a clear bore for utilities.
    pub(super) fn truss(&mut self, length: f32, width: f32, bays: usize) {
        let radius = width * 0.5;
        let gauge = width * 0.072;
        let step = Vec3::Y * (length / bays as f32);
        for face in 0..4 {
            let angle = FRAC_PI_2 * face as f32;
            let rotation = Quat::from_rotation_y(angle);
            let l = rotation * Vec3::new(-radius, 0., radius);
            let r = rotation * Vec3::new(radius, 0., radius);
            let color = if face % 2 == 0 { SILVER } else { STEEL };
            self.beam(l, l + Vec3::Y * length, gauge, gauge, color);
            for i in 0..=bays {
                let p = step * i as f32;
                let w = gauge * 0.69;
                self.beam(l + p, r + p, w, w, STEEL);
                if i == bays {
                    break;
                }
                let (a, b) = if (i + face) % 2 == 0 { (l, r) } else { (r, l) };
                self.beam(
                    a + p,
                    b + p + step,
                    w,
                    w,
                    if i % 3 == 0 { SILVER } else { CERAMIC },
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truss_leaves_a_center_for_the_transfer_tube() {
        let mut yard = Yard::default();
        yard.truss(6.0, 0.36, 9);
        for v in yard.pos {
            assert!(v[0].abs().max(v[2].abs()) > 0.145);
        }
    }
}
