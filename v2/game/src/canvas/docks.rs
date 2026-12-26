//! Physical contacts for the bridge housing. Ports stay on the logical
//! node boundary so docking never changes gestures or routing.
use crate::art::{Art, DEEP, FG, line};
use bevy_egui::egui::*;
use station::Kind;

pub(super) struct Socket {
    kind: Kind,
    frame: Rect,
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
            kind,
            frame,
            at,
            outward,
            scale,
            tint,
        })
    }

    pub(super) fn endpoint(&self) -> Pos2 {
        self.at - self.outward * (4. * self.scale)
    }

    fn visible(&self, p: &Painter) -> bool {
        self.scale >= 0.62 && p.clip_rect().expand(26.).contains(self.at)
    }

    /// Project the hull's own alpha onto a short strip of bridge deck.
    /// Fade the tip and clip to the sprite to avoid sampling a neighboring ship.
    fn shadow(&self, texture: TextureId, sprite: Rect, uv: Rect) -> (Rect, Mesh) {
        let along = self.outward * (16. * self.scale).clamp(12., 24.);
        let side = self.outward.rot90() * (6.35 * self.scale);
        let mask = sprite.translate(along * 0.92 + vec2(0.45, 1.) * self.scale);
        let mut mesh = Mesh::with_texture(texture);
        mesh.reserve_vertices(8);
        mesh.reserve_triangles(6);
        for (distance, alpha) in [(0., 146), (0.5, 126), (0.76, 92), (1., 0)] {
            for offset in [-side, side] {
                let pos = self.at + along * distance + offset;
                mesh.vertices.push(epaint::Vertex {
                    pos,
                    uv: uv.min + (pos - mask.min) / mask.size() * uv.size(),
                    color: Color32::from_black_alpha(alpha),
                });
            }
        }
        for i in [0, 2, 4] {
            mesh.add_triangle(i, i + 1, i + 2);
            mesh.add_triangle(i + 1, i + 3, i + 2);
        }
        (mask, mesh)
    }

    pub(super) fn cast_shadow(&self, p: &Painter, art: &Art) {
        if self.visible(p)
            && let Some((texture, sprite, uv)) = art.sprite(p, self.kind, self.frame)
        {
            let (mask, mesh) = self.shadow(texture, sprite, uv);
            // Most strips fit inside the sprite and can share one draw call.
            if mask.contains_rect(mesh.calc_bounds()) {
                p.add(Shape::mesh(mesh));
            } else {
                p.with_clip_rect(mask).add(Shape::mesh(mesh));
            }
        }
    }

    pub(super) fn paint(&self, p: &Painter) {
        if !self.visible(p) {
            return;
        }
        let s = self.scale;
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

#[test]
fn shadow_tracks_a_diagonal_bridge_and_fades_within_the_deck() {
    let frame = Rect::from_center_size(pos2(64., 64.), vec2(128., 110.));
    let uv = Rect::from_min_max(pos2(0.3, 0.35), pos2(0.6, 0.64));
    for (scale, length) in [(0.65, 12.), (1., 16.), (2., 24.)] {
        let socket = Socket {
            kind: Kind::Cloud,
            frame,
            at: pos2(104., 94.),
            outward: vec2(0.8, 0.6),
            scale,
            tint: FG,
        };
        let (mask, mesh) = socket.shadow(TextureId::default(), frame, uv);
        assert!(mesh.is_valid());
        assert_eq!(mesh.vertices.len(), 8);
        for v in mesh.vertices {
            let delta = v.pos - socket.at;
            let along = delta.dot(socket.outward);
            assert!((-0.001..=length + 0.001).contains(&along));
            assert!(delta.dot(socket.outward.rot90()).abs() < 6.45 * scale);
            assert_eq!(v.color.a() == 0, along > length - 0.001);
            let sample = mask.min + (v.uv - uv.min) / uv.size() * mask.size();
            assert!(sample.distance(v.pos) < 0.001);
        }
    }
}
