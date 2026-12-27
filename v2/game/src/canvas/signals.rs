//! Signals, sequence messages and data relationships use lighter wiring
//! than a steel bridge. The same endpoint symbols are used in both views.
use super::*;
use station::{Cardinality, LinkKind};

pub(super) fn tint(edge: &Link) -> Color32 {
    if edge.color != 0 {
        return color(edge.color);
    }
    match edge.kind {
        LinkKind::Bridge => BLUE,
        LinkKind::Signal => Color32::from_rgb(184, 158, 255),
        LinkKind::Reference => Color32::from_rgb(164, 184, 207),
        LinkKind::Relationship => Color32::from_rgb(103, 222, 219),
        LinkKind::Message => Color32::from_rgb(114, 211, 255),
        LinkKind::Reply => MINT,
    }
}

/// The outer glyph (bar or fork) is the maximum cardinality. The inner
/// glyph (bar or hollow circle) is the minimum. Leave the port itself free.
pub(super) fn crow_foot(
    p: &Painter,
    at: Pos2,
    run: Vec2,
    value: Cardinality,
    c: Color32,
    scale: f32,
) {
    let dir = run.normalized() * scale;
    let normal = dir.rot90();
    let width = (2. * scale).max(1.4);
    let bar = |x: f32| {
        line(
            p,
            at + x * dir - 6. * normal,
            at + x * dir + 6. * normal,
            c,
            width,
        )
    };
    if matches!(value, Cardinality::Many | Cardinality::OneOrMore) {
        let joint = at + dir * 14.;
        for side in [-1., 1.] {
            line(p, joint, at + dir * 2. + normal * (side * 7.), c, width);
        }
    } else {
        bar(8.);
    }
    if matches!(value, Cardinality::Optional | Cardinality::Many) {
        p.circle(at + dir * 20., 4.4 * scale, DEEP, Stroke::new(width, c));
    } else {
        bar(18.);
    }
}

pub(super) struct Wire<'a> {
    pub edge: &'a Link,
    pub tint: Color32,
    pub hot: bool,
    pub time: f32,
}

impl View {
    pub(super) fn wire(
        &self,
        p: &Painter,
        path: &[Pos2],
        docks: [Option<Pos2>; 2],
        wire: Wire<'_>,
    ) {
        let Wire {
            edge,
            tint,
            hot,
            time,
        } = wire;
        let s = self.tube_scale();
        let size = s.max(0.72);
        let mut linework = Vec::with_capacity(path.len() + 2);
        linework.extend(docks[0]);
        linework.extend_from_slice(path);
        linework.extend(docks[1]);
        if !p
            .clip_rect()
            .expand(25. * s)
            .intersects(Rect::from_points(&linework))
        {
            return;
        }
        if hot || !self.flat {
            let width = if hot { 10. } else { 5. };
            let alpha = if hot { 0.29 } else { 0.12 };
            p.add(Shape::line(
                linework.clone(),
                Stroke::new(width * size, tint.gamma_multiply(alpha)),
            ));
        }
        let stroke = Stroke::new(if hot { 3.0 } else { 1.75 } * size, tint);
        if edge.kind.dashed() {
            // Bound tessellation even for imported coordinates far outside the view.
            let unit = size.max(path_length(&linework) / 40_000.);
            let on = if edge.kind == LinkKind::Reference {
                3.
            } else {
                9.
            };
            p.extend(Shape::dashed_line(&linework, stroke, on * unit, 5. * unit));
        } else {
            p.add(Shape::line(linework, stroke));
        }
        if let Some([start, end]) = edge.cardinality {
            let n = path.len();
            let scale = size.min(path_length(path) / 54.).max(0.34);
            crow_foot(p, path[0], path[1] - path[0], start, tint, scale);
            crow_foot(p, path[n - 1], path[n - 2] - path[n - 1], end, tint, scale);
        } else if !self.flat && self.motion && edge.arrows != station::Arrows::None {
            let offset = (edge.id.as_u128() % 53) as f32 / 53.;
            if let Some((q, dir)) = along(path, (time * 0.24 + offset).fract()) {
                line(
                    p,
                    q - dir * 7. * size,
                    q,
                    tint.gamma_multiply(0.74),
                    3.2 * size,
                );
                p.circle_filled(q, 2.3 * size, FG);
            }
        }
    }
}

// An authored label belongs to a particular part of the wire even when a
// longer segment would also have room. Pan and zoom in world coordinates.
pub(super) fn label(path: &[Pos2], size: Vec2, offset: [f32; 2], zoom: f32) -> Option<Rect> {
    let (center, _) = along(path, 0.5)?;
    Some(Rect::from_center_size(
        center + Vec2::from(offset) * zoom,
        size,
    ))
}

#[test]
fn message_label_stays_above_its_own_turn() {
    let route = [pos2(4., 8.), pos2(28., 8.), pos2(28., 16.), pos2(4., 16.)];
    assert_eq!(
        label(&route, vec2(80., 14.), [20., -10.], 2.)
            .unwrap()
            .center(),
        pos2(68., -8.)
    );
}
