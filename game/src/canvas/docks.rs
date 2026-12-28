//! Physical contacts for the bridge housing. Ports stay on the logical
//! node boundary so docking never changes gestures or routing.
use crate::art::{Art, DEEP, FG, line};
use bevy_egui::egui::*;
use station::Kind;

/// The visible hull can be much narrower than its logical footprint.
/// Continue the final rail on its heading, then turn once if needed.
#[derive(Clone, Copy)]
pub(super) struct Lead {
    at: Pos2,
    turn: Option<Pos2>,
}

impl Lead {
    pub(super) fn trace(
        center: Pos2,
        port: Pos2,
        next: Pos2,
        edge: impl Fn(Vec2) -> Option<Pos2>,
    ) -> Option<Self> {
        let offset = port - center;
        if offset == Vec2::ZERO {
            return None;
        }
        let at = edge(offset.normalized())?;
        let radius = at.distance(center);
        if radius >= offset.length() {
            return None;
        }
        // Keep side approaches square until the last possible turn. This
        // keeps neighboring bottom and side entries in separate lanes.
        let diag = vec2(offset.x.signum(), offset.y.signum()) * offset.abs().min_elem();
        let axial = offset - diag;
        let dir = next - port;
        let diagonal =
            dir.abs().min_elem() > 0. && dir.dot(diag.normalized()) > dir.dot(axial.normalized());
        let inner = if diagonal {
            axial
        } else if dir.dot(axial) < 0. {
            // A moved port may run back along the hull toward a fixed
            // waypoint. Meet it squarely instead of retracing that leg.
            if axial.x != 0. {
                vec2(offset.x, 0.)
            } else {
                vec2(0., offset.y)
            }
        } else {
            diag
        };
        let pivot = center + inner;
        let can_turn = inner != Vec2::ZERO && inner != offset;
        // Find where the outer leg meets the silhouette. Search from the
        // port so the first solid surface wins, even on a ring or a wing.
        if can_turn {
            let inside = |q: Pos2| {
                let boundary = edge((q - center).normalized())?;
                Some(q.distance_sq(center) <= boundary.distance_sq(center))
            };
            let mut outside = port;
            for i in 1..=8 {
                let mut q = port.lerp(pivot, i as f32 / 8.);
                if inside(q)? {
                    for _ in 0..7 {
                        let mid = outside.lerp(q, 0.5);
                        if inside(mid)? {
                            q = mid;
                        } else {
                            outside = mid;
                        }
                    }
                    return Some(Self { at: q, turn: None });
                }
                outside = q;
            }
            // A port near the corner of the short side must stay clear
            // of neighboring long-side lanes until it turns into the hull.
            if dir.dot(axial) == 0. {
                return Some(Self {
                    at: edge(inner.normalized())?,
                    turn: Some(pivot),
                });
            }
        }
        // If that heading misses the sprite, turn toward the contact on
        // this port's own bearing. Turning toward the center instead would
        // merge several neighboring leads on the same diagonal.
        let turn = at + inner * (1. - radius / offset.length());
        Some(Self {
            at,
            turn: can_turn.then_some(turn),
        })
    }
}

pub(super) fn housing(path: &[Pos2], [start, end]: [Option<Lead>; 2]) -> Vec<Pos2> {
    let mut route = Vec::with_capacity(path.len() + 4);
    if let Some(lead) = start {
        route.push(lead.at);
        route.extend(lead.turn);
    }
    route.extend_from_slice(path);
    if let Some(lead) = end {
        route.extend(lead.turn);
        route.push(lead.at);
    }
    route.dedup();
    route
}

pub(super) struct Socket {
    kind: Kind,
    frame: Rect,
    at: Pos2,
    turn: Option<Pos2>,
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
        next: Pos2,
        tube: f32,
        tint: Color32,
    ) -> Option<Self> {
        let Lead { at, turn } = Lead::trace(frame.center(), port, next, |dir| {
            art.hull_edge(kind, frame, dir)
        })?;
        let outward = (turn.unwrap_or(port) - at).normalized();
        if outward == Vec2::ZERO {
            return None;
        }
        let scale = tube * (0.65 + 0.35 * tube);
        Some(Self {
            kind,
            frame,
            at,
            turn,
            outward,
            scale,
            tint,
        })
    }

    pub(super) fn endpoint(&self) -> Lead {
        Lead {
            at: self.at - self.outward * (4. * self.scale),
            turn: self.turn,
        }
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
fn hull_leads_keep_their_heading_at_every_zoom_and_in_both_directions() {
    for zoom in [0.08, 0.43, 1., 2.2, 4.] {
        let center = pos2(416.75, 233.51);
        let radius = 32. * zoom;
        let hull = |dir: Vec2| Some(center + dir * radius);
        for side in [Vec2::UP, Vec2::DOWN, Vec2::LEFT, Vec2::RIGHT] {
            for offset in [-54., -9., 0., 18., 59.] {
                let port = center + (side * 118. + side.rot90() * offset) * zoom;
                let next = port + side * 80. * zoom;
                let lead = Lead::trace(center, port, next, hull).unwrap();
                assert!((lead.at.distance(center) - radius).abs() < 0.12 * zoom);
                assert_eq!(lead.turn.is_some(), offset.abs() > radius / zoom);
                let run = housing(&[port, next], [Some(lead), None]);
                let mut reverse = housing(&[next, port], [None, Some(lead)]);
                reverse.reverse();
                assert_eq!(run, reverse);
                for pair in run.windows(2) {
                    let d = (pair[1] - pair[0]).abs();
                    assert!(d.min_elem() < 0.001 || (d.x - d.y).abs() < 0.001, "{run:?}");
                }
            }
        }
    }
}

#[test]
fn adjacent_side_and_bottom_pins_reach_distinct_contacts() {
    let hull = |dir: Vec2| Some((dir * 23.).to_pos2());
    let side = Lead::trace(Pos2::ZERO, pos2(119., 29.), pos2(180., 29.), hull).unwrap();
    let bottom = Lead::trace(Pos2::ZERO, pos2(59., 53.), pos2(59., 124.), hull).unwrap();
    assert!(bottom.at.distance(side.at) > 11.);
    assert!(side.turn.unwrap().y < bottom.turn.unwrap().y);
    assert!(Lead::trace(Pos2::ZERO, pos2(17., 0.), pos2(125., 0.), hull).is_none());
}

#[test]
fn a_moved_hull_does_not_fold_its_housing_back_over_a_fixed_approach() {
    let hull = |dir: Vec2| Some((dir * 22.).to_pos2());
    for side in [Vec2::UP, Vec2::DOWN, Vec2::LEFT, Vec2::RIGHT] {
        for offset in [-90., 90.] {
            let port = (side * 42. + side.rot90() * offset).to_pos2();
            let next = port - side.rot90() * (offset * 0.5);
            let lead = Lead::trace(Pos2::ZERO, port, next, hull).unwrap();
            let run = housing(&[port, next], [Some(lead), None]);
            assert!(
                run.windows(3).all(|w| (w[1] - w[0]).dot(w[2] - w[1]) >= 0.),
                "{run:?}"
            );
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
            turn: None,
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
