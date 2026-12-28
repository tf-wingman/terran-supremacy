//! Orbit previews share the node and port projection used after deployment.
use super::{View, clipped_area, near_edge, obstruction, targeting};
use crate::{
    art::{Art, DEEP, FG, RED, conventional, line, text},
    icons::{Icon, glyph},
};
use bevy_egui::egui::*;
use station::{Kind, Node};

const CYAN: Color32 = Color32::from_rgb(63, 222, 255);

/// Thin scan lines follow the sprite's alpha. Only their brightness changes
/// during a scan, so every pixel remains registered to the underlying hull.
fn hologram(texture: TextureId, r: Rect, uv: Rect, tint: Color32, scan: Option<f32>) -> Mesh {
    let count = (r.height() / 4.).round().clamp(2., 128.) as u32;
    let mut mesh = Mesh::with_texture(texture);
    mesh.reserve_vertices((4 * count + 2) as usize);
    mesh.reserve_triangles((4 * count) as usize);
    for i in 0..=count * 2 {
        let y = i as f32 / (count * 2) as f32;
        let power = scan.map_or(0., |t| (1. - (t - y).abs() * 9.).max(0.));
        let color = tint
            .lerp_to_gamma(FG, 0.10 + power * 0.77)
            .gamma_multiply(if i % 2 == 0 { 0.60 + power * 0.20 } else { 1. });
        for x in [0., 1.] {
            let f = vec2(x, y);
            mesh.vertices.push(epaint::Vertex {
                pos: r.min + f * r.size(),
                uv: uv.min + f * uv.size(),
                color,
            });
        }
        if i > 0 {
            let k = 2 * i;
            mesh.add_triangle(k - 2, k - 1, k);
            mesh.add_triangle(k - 1, k + 1, k);
        }
    }
    mesh
}

fn footprint(p: &Painter, r: Rect, tint: Color32) {
    let span = r.size().min_elem();
    let cut = (span * 0.125).min(10.);
    let x = vec2(cut, 0.);
    let y = vec2(0., cut);
    p.add(Shape::convex_polygon(
        vec![
            r.min + x,
            r.right_top() - x,
            r.right_top() + y,
            r.max - y,
            r.max - x,
            r.left_bottom() + x,
            r.left_bottom() - y,
            r.min + y,
        ],
        Color32::from_rgba_unmultiplied(3, 14, 24, 164),
        Stroke::new(1_f32, tint.gamma_multiply(0.52)),
    ));
    targeting::bloom(p, r.center(), r.size() * 0.65, tint.gamma_multiply(0.31));
    if span >= 58. {
        let field = r.shrink(cut);
        for i in 1..6 {
            let x = field.width() * i as f32 / 6.;
            let y = field.height() * i as f32 / 6.;
            let ink = tint.gamma_multiply(0.13);
            line(
                p,
                field.min + vec2(x, 0.),
                field.left_bottom() + vec2(x, 0.),
                ink,
                1.,
            );
            line(
                p,
                field.min + vec2(0., y),
                field.right_top() + vec2(0., y),
                ink,
                1.,
            );
        }
    }
}

impl View {
    /// Draw at the already-snapped position supplied by both placement tools.
    pub fn placement(&self, p: &Painter, art: &Art, node: &Node, locked: bool) {
        self.project_berth(
            p,
            art,
            node,
            locked.then_some((Icon::Lock, "Diagram locked")),
        );
    }

    pub fn project_berth(&self, p: &Painter, art: &Art, node: &Node, error: Option<(Icon, &str)>) {
        let locked = error.is_some();
        self.hide_note(p.ctx());
        let p = &p.with_clip_rect(self.area);
        let r = self.rect(node);
        let frame = self.ship_frame(r);
        let tint = if locked { RED } else { CYAN };
        footprint(p, r, tint);
        if let Some((texture, rect, uv)) = art.sprite(p, node.kind, frame) {
            let scan = (self.motion && !locked).then(|| {
                p.ctx()
                    .input(|i| (i.time / 2.8).fract() as f32 * 1.3 - 0.15)
            });
            p.add(Shape::mesh(hologram(texture, rect, uv, tint, scan)));
        } else {
            match node.kind {
                Kind::Decision => targeting::decision(p, r, tint, false),
                Kind::Note => targeting::note(p, node, r, self.tube_scale(), false),
                Kind::Text => text(
                    p,
                    r.center(),
                    Align2::CENTER_CENTER,
                    &node.label,
                    17. * self.tube_scale().max(0.86),
                    tint,
                ),
                kind => conventional(p, kind, r, tint, tint.gamma_multiply(0.18)),
            }
        }
        targeting::brackets(p, r, tint);
        if !locked && r.size().min_elem() >= 24. {
            let radius = (4. * self.tube_scale()).clamp(2.5, 5.5);
            for q in self.ports(node) {
                let axis = (q - r.center()).normalized();
                if let Some(hull) = art.hull_edge(node.kind, frame, axis)
                    && (q - hull).dot(axis) > radius + 3.
                {
                    let rim = axis.rot90() * radius;
                    line(p, hull, q, tint.gamma_multiply(0.55), 1.2);
                    line(p, hull - rim, hull + rim, tint, 1.6);
                }
                p.circle(q, radius, DEEP, Stroke::new(1.5_f32, tint));
                p.circle_filled(q, radius * 0.35, FG);
            }
        }
        if let Some((icon, label)) = error {
            self.build_tag(p, r, icon, label, tint);
        } else if !matches!(node.kind, Kind::Note | Kind::Text) {
            self.build_tag(p, r, Icon::Plus, node.kind.name(), tint);
        }
    }

    pub(super) fn build_tag(
        &self,
        p: &Painter,
        bounds: Rect,
        icon: Icon,
        label: &str,
        tint: Color32,
    ) {
        let text = p.layout_no_wrap(label.into(), FontId::proportional(13.), FG);
        let size = text.size() + vec2(31., 7.);
        let offset = bounds.size() * 0.5 + size * 0.5 + Vec2::splat(10.);
        let cache = self.cache.0.borrow();
        let best = [Vec2::DOWN, Vec2::UP, Vec2::RIGHT, Vec2::LEFT]
            .map(|dir| {
                near_edge(
                    Rect::from_center_size(bounds.center() + dir * offset, size),
                    self.area,
                )
            })
            .into_iter()
            .min_by_key(|tag| {
                (clipped_area(*tag, self.area) * 4.
                    + self.labels_in(*tag)
                    + obstruction(*tag, &[], &cache.paths, 5.)) as i32
            })
            .unwrap();
        targeting::field_tag(p, best, Some(tint), false);
        glyph(p, icon, best.left_center() + vec2(12., 0.), 15., tint);
        p.galley(best.min + vec2(23., 3.5), text, FG);
    }
}

#[test]
fn hologram_scans_change_color_without_stretching_or_shifting_the_ship() {
    let uv = Rect::from_min_max(pos2(0.3, 0.2), pos2(0.65, 0.5));
    for h in [16., 102., 890.] {
        let r = Rect::from_center_size(pos2(310., 170.), vec2(h * 1.23, h));
        let draw = |scan| hologram(TextureId::default(), r, uv, CYAN, scan);
        let still = draw(None);
        let lit = draw(Some(0.5));
        assert!(lit.is_valid());
        assert_eq!(lit.calc_bounds(), r);
        assert!(lit.vertices.len() <= 514);
        assert_ne!(still.vertices, lit.vertices);
        for (a, b) in still.vertices.iter().zip(lit.vertices) {
            assert_eq!(a.pos, b.pos);
            assert_eq!(a.uv, b.uv);
            let sample = r.min + (a.uv - uv.min) / uv.size() * r.size();
            assert!(sample.distance(a.pos) < 0.001);
        }
    }
}
