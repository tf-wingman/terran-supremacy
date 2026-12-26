//! Reusable flight hardware. An assembly's local Y axis follows its length.
use super::*;

impl Yard {
    /// Turn a shell with smooth circumferential normals. Preserve hard
    /// shoulders between axial strips, including the edges of sealing rings.
    fn turn(&mut self, section: &[(f32, f32, Paint)], sides: usize) {
        for i in 0..sides {
            let a = TAU * i as f32 / sides as f32;
            let b = TAU * (i + 1) as f32 / sides as f32;
            for cut in section.windows(2) {
                let [(r, h, coat), (next, level, _)] = [cut[0], cut[1]];
                let normal = |u| (radial(u) * (h - level) + Vec3::Y * (next - r)).normalize();
                let first = self.pos.len();
                self.quad(
                    polar(r, h, a),
                    polar(next, level, a),
                    polar(next, level, b),
                    polar(r, h, b),
                    coat,
                );
                for (n, angle) in self.normals[first..].iter_mut().zip([a, a, b, b]) {
                    *n = normal(angle).into();
                }
            }
        }
    }

    /// Sealed cylindrical can with dished ends. The two barrel welds carry
    /// external restraint hoops, with handrails attached to the hoops.
    pub(super) fn vessel(&mut self, r: f32, half: f32, jacket: Paint) {
        let neck = half - 0.45 * r;
        let span = neck - 0.10 * r;
        self.turn(
            &[
                (0.001, half, STEEL),
                (0.47 * r, half, GRAPHITE),
                (0.56 * r, half - 0.032 * r, SILVER),
                (0.82 * r, half - 0.166 * r, SILVER),
                (0.965 * r, half - 0.305 * r, STEEL),
                (r, neck, STEEL),
                (1.042 * r, neck, SILVER),
                (1.042 * r, span, STEEL),
                (r, span, jacket),
                (r, -span, STEEL),
                (1.042 * r, -span, SILVER),
                (1.042 * r, -neck, GRAPHITE),
                (r, -neck, STEEL),
                (0.965 * r, -half + 0.305 * r, SILVER),
                (0.82 * r, -half + 0.166 * r, SILVER),
                (0.56 * r, -half + 0.032 * r, GRAPHITE),
                (0.47 * r, -half, STEEL),
                (0.001, -half, STEEL),
            ],
            if r < 0.25 { 12 } else { 24 },
        );
        if r >= 0.25 {
            for i in 0..6 {
                let a = TAU * (i as f32 + 0.5) / 6.;
                for end in [-span, span] {
                    self.block(
                        polar(r * 1.056, end, a),
                        Vec3::new(0.17, 0.16, 0.15) * r,
                        a,
                        STEEL,
                    );
                }
                self.block(
                    polar(1.105 * r, 0., a),
                    Vec3::new(0.043 * r, span * 2., 0.04 * r),
                    a,
                    BRASS,
                );
                self.block(
                    polar(1.002 * r, 0., a + 0.18),
                    Vec3::new(0.039 * r, span * 2., 0.016 * r),
                    a + 0.18,
                    STEEL,
                );
            }
        }
    }

    /// Axial hatch and capture ring. Y=0 is the pressure shell boundary.
    pub(super) fn hatch(&mut self, r: f32) {
        self.turn(
            &[
                (0.001, 0.153 * r, CERAMIC),
                (0.424 * r, 0.153 * r, SILVER),
                (0.479 * r, 0.219 * r, STEEL),
                (0.532 * r, 0.219 * r, GRAPHITE),
                (0.557 * r, 0.163 * r, GRAPHITE),
                (0.632 * r, 0.163 * r, STEEL),
                (0.638 * r, 0.334 * r, SILVER),
                (0.702 * r, 0.36 * r, GRAPHITE),
                (0.811 * r, 0.36 * r, SILVER),
                (0.846 * r, 0.36 * r, STEEL),
                (0.89 * r, 0.215 * r, BRASS),
                (r, 0.203 * r, GRAPHITE),
                (r, -0.115 * r, STEEL),
                (0.001, -0.115 * r, STEEL),
            ],
            16,
        );
        for i in 0..8 {
            let a = i as f32 * TAU / 8.;
            self.block(
                polar(0.943 * r, 0.152 * r, a),
                Vec3::new(0.214, 0.278, 0.2) * r,
                a,
                if i % 2 == 0 { SILVER } else { BRASS },
            );
        }
        // Short transfer pods use the flush seal to meet the rail buffer.
        if r < 0.2 {
            return;
        }
        // Recess the release handle below the mating face.
        for side in [-1., 1.] {
            self.panel(
                Vec3::new(0.243 * side, 0.199, 0.) * r,
                Vec3::new(0.092, 0.118, 0.163) * r,
                GRAPHITE,
            );
        }
        self.panel(
            Vec3::Y * (0.254 * r),
            Vec3::new(0.568, 0.061, 0.071) * r,
            BRASS,
        );
        // Three tapered guide petals, alternating with alignment marks.
        for i in 0..3 {
            let a = i as f32 * TAU / 3.;
            self.sweep(
                &[
                    (0.64, 0.325, STEEL),
                    (0.747, 0.489, SILVER),
                    (0.823, 0.489, BRASS),
                    (0.809, 0.325, GRAPHITE),
                ],
                4,
                Some(STEEL),
                |u, d, h| {
                    polar(
                        d * r,
                        h * r,
                        a + (u - 0.5) * if h < 0.4 { 0.91 } else { 0.53 },
                    )
                },
            );
            let b = a + PI / 3.;
            self.block(
                polar(0.752 * r, 0.368 * r, b),
                Vec3::new(0.153, 0.036, 0.116) * r,
                b,
                if i == 0 { ICE } else { CERAMIC },
            );
        }
    }

    /// A service band sits clear of the multilayer blanket. The exposed
    /// channels between shield tiles carry cabling and inspection lights.
    pub(super) fn shield(&mut self, r: f32, length: f32, color: Paint) {
        let radius = r + 0.077;
        for i in 0..8 {
            let a = i as f32 * TAU / 8.;
            self.mount(Vec3::ZERO, Quat::from_rotation_y(a), |y| {
                let p = Vec3::Z * radius;
                let w = radius * 0.73;
                y.panel(p - Vec3::Z * 0.045, Vec3::new(w, length, 0.111), GRAPHITE);
                y.panel(
                    p + Vec3::Z * 0.021,
                    Vec3::new(w - 0.031, length - 0.056, 0.023),
                    if i % 4 == 1 { STEEL } else { color },
                );
                for end in [-1., 1.] {
                    y.panel(
                        p + Vec3::new(w * 0.33, 0.34 * length * end, 0.04),
                        Vec3::new(0.018, 0.043, 0.021),
                        SILVER,
                    );
                }
                if i % 2 == 0 {
                    y.panel(
                        p + Vec3::new(-w * 0.1, 0.1 * length, 0.036),
                        Vec3::new(w * 0.39, 0.098, 0.013),
                        GRAPHITE,
                    );
                    for j in -1..=1 {
                        y.panel(
                            p + Vec3::new(-w * 0.1, 0.1 * length + j as f32 * 0.031, 0.046),
                            Vec3::new(w * 0.315, 0.012, 0.012),
                            SILVER,
                        );
                    }
                } else {
                    y.panel(
                        p + Vec3::new(0., -length * 0.28, 0.04),
                        Vec3::new(w * 0.49, 0.024, 0.022),
                        WARM,
                    );
                }
            });
        }
        for h in [-length * 0.5, length * 0.5] {
            self.lathe(
                Vec3::Y * h,
                &[
                    (r, 0.014, STEEL),
                    (radius + 0.01, 0.014, BRASS),
                    (radius + 0.01, -0.014, STEEL),
                    (r, -0.014, GRAPHITE),
                ],
                16,
            );
        }
    }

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
    fn domes_and_end_rings_have_unit_normals_and_clear_their_neighbors() {
        let mut yard = Yard::default();
        yard.vessel(0.4, 0.81, FOIL);
        for (p, n) in yard.pos.iter().zip(&yard.normals) {
            assert!((Vec3::from(*n).length() - 1.).abs() < 0.001);
            assert!(p[0].hypot(p[2]) < 0.46 && p[1].abs() <= 0.81);
        }
    }

    #[test]
    fn guide_petals_leave_the_hatch_and_the_capsule_buffer_clear() {
        for r in [0.134, 0.223, 0.352] {
            let mut y = Yard::default();
            y.hatch(r);
            let mut height = 0.0_f32;
            for [x, h, z] in y.pos {
                height = height.max(h / r);
                if h > 0.36 * r {
                    assert!(x.hypot(z) >= 0.63 * r);
                }
            }
            assert!((height - if r < 0.2 { 0.36 } else { 0.489 }).abs() < 0.001);
        }
    }

    #[test]
    fn truss_leaves_a_center_for_the_transfer_tube() {
        let mut yard = Yard::default();
        yard.truss(6.0, 0.36, 9);
        for v in yard.pos {
            assert!(v[0].abs().max(v[2].abs()) > 0.145);
        }
    }
}
