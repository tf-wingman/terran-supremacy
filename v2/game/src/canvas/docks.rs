//! Physical contacts for the bridge housing. Ports stay on the logical
//! node boundary so docking never changes gestures or routing.
use crate::art::{Art, DEEP, FG, line};
use bevy_egui::egui::*;
use station::Kind;

pub(super) struct Socket {
    at: Pos2,
    outward: Vec2,
    scale: f32,
    tint: Color32,
}

impl Socket {
    pub(super) fn new(
        art: &Art,
        kind: Kind,
        frame: Rect,
        port: Pos2,
        tube: f32,
        tint: Color32,
    ) -> Option<Self> {
        let outward = (port - frame.center()).normalized();
        if outward == Vec2::ZERO {
            return None;
        }
        let at = art.hull_edge(kind, frame, outward)?;
        let scale = tube * (0.65 + 0.35 * tube);
        Some(Self {
            at,
            outward,
            scale,
            tint,
        })
    }

    pub(super) fn endpoint(&self) -> Pos2 {
        self.at - self.outward * (4. * self.scale)
    }

    pub(super) fn paint(&self, p: &Painter) {
        let s = self.scale;
        if s < 0.62 || !p.clip_rect().expand(20. * s).contains(self.at) {
            return;
        }
        let axis = self.outward * s;
        let mut up = axis.rot90();
        if up.dot(vec2(-0.54, -0.84)) < 0. {
            up = -up;
        }
        let q = |x: f32, y: f32| self.at + axis * x + up * y;
        let metal = Color32::from_rgb(62, 82, 102);
        let sleeve = vec![
            q(-5., -8.),
            q(3., -8.),
            q(7., -5.5),
            q(7., 5.5),
            q(3., 8.),
            q(-5., 8.),
        ];
        p.add(Shape::convex_polygon(sleeve, metal, Stroke::new(s, DEEP)));
        line(p, q(-5., 6.7), q(2.7, 6.7), FG, 1.1 * s);
        line(p, q(-5., -6.7), q(2.7, -6.7), DEEP, 1.3 * s);
        line(p, q(1., -5.), q(1., 5.), DEEP, 5. * s);
        line(p, q(1., -3.6), q(1., 3.6), self.tint, 1.75 * s);
        if s > 0.95 {
            for sign in [-1., 1.] {
                line(p, q(3., sign * 6.5), q(6., sign * 4.5), self.tint, 1.1 * s);
                p.circle_filled(q(4.7, sign * 2.8), 0.8 * s, FG);
            }
        }
    }
}
