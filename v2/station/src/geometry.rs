//! Diagram-space operations shared by the orbital and conventional renderers.
mod layout;
pub use layout::layout;
mod routing;
pub use routing::path;
mod orbital;
pub use orbital::{orbital_path, orbital_span};

use crate::{Diagram, Id, Node};
use std::collections::HashSet;

const CAPTION: f32 = 42.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
    Top,
    Middle,
    Bottom,
    Horizontal,
    Vertical,
}

/// Align the selected shapes to their collective bounds. A selected, locked shape
/// acts as a reference, so one free shape can be lined up with a fixed one.
pub fn align(diagram: &mut Diagram, ids: &[Id], action: Align) {
    if diagram.locked || ids.len() < 2 {
        return;
    }
    let selected: HashSet<_> = ids.iter().copied().collect();
    let mut shapes: Vec<_> = diagram
        .nodes
        .iter_mut()
        .filter(|n| selected.contains(&n.id))
        .collect();
    if shapes.len() < 2 {
        return;
    }
    let vertical = matches!(
        action,
        Align::Top | Align::Middle | Align::Bottom | Align::Vertical
    );
    let center = |n: &Node| if vertical { n.y } else { n.x };
    let radius = |n: &Node| if vertical { n.h } else { n.w } * 0.5;
    let set = |n: &mut Node, value: f32| {
        if vertical {
            n.y = value;
        } else {
            n.x = value;
        }
    };

    if matches!(action, Align::Horizontal | Align::Vertical) {
        // Locked shapes split the row into independent spans. Space the visible
        // gaps evenly even when the shapes have different widths or heights.
        shapes.sort_by(|a, b| center(a).total_cmp(&center(b)));
        let mut start = 0;
        for end in 1..shapes.len() {
            if !shapes[end].locked && end + 1 < shapes.len() {
                continue;
            }
            let left = center(shapes[start]) + radius(shapes[start]);
            let right = center(shapes[end]) - radius(shapes[end]);
            let occupied: f32 = shapes[start + 1..end].iter().map(|n| radius(n) * 2.).sum();
            let gap = (right - left - occupied) / (end - start) as f32;
            let first = center(shapes[start]);
            let step = (center(shapes[end]) - first) / (end - start) as f32;
            let mut pos = left;
            for (i, n) in shapes[start + 1..end].iter_mut().enumerate() {
                // In overfull spans, keep the original order instead of reversing shapes.
                if gap < 0. {
                    set(n, first + step * (i + 1) as f32);
                } else {
                    pos += gap + radius(n);
                    set(n, pos);
                    pos += radius(n);
                }
            }
            start = end;
        }
        return;
    }

    let side = match action {
        Align::Left | Align::Top => -1.,
        Align::Right | Align::Bottom => 1.,
        _ => 0.,
    };
    let reference = if let Some(n) = shapes.iter().find(|n| n.locked) {
        center(n) + side * radius(n)
    } else {
        let lo = shapes
            .iter()
            .map(|n| center(n) - radius(n))
            .fold(f32::INFINITY, f32::min);
        let hi = shapes
            .iter()
            .map(|n| center(n) + radius(n))
            .fold(f32::NEG_INFINITY, f32::max);
        match action {
            Align::Left | Align::Top => lo,
            Align::Right | Align::Bottom => hi,
            _ => (lo + hi) * 0.5,
        }
    };
    // Matching the edge of an unusually large shape at a canvas limit can
    // push a narrower shape's center outside the persistable range.
    if shapes
        .iter()
        .any(|n| !n.locked && !crate::position(reference - side * radius(n)))
    {
        return;
    }
    for node in shapes {
        if !node.locked {
            set(node, reference - side * radius(node));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Kind;

    fn row() -> Diagram {
        let mut d = Diagram::new("Example");
        for (i, x) in [0., 20., 300., 335., 500.].into_iter().enumerate() {
            let mut n = Node::new(Kind::Server, x, i as f32 * 126.);
            n.w = 50.;
            d.nodes.push(n);
        }
        d
    }

    #[test]
    fn distribute_uses_edge_gaps_and_locked_anchors() {
        let mut d = row();
        d.nodes[0].w = 90.;
        d.nodes[1].w = 80.;
        d.nodes[2].locked = true;
        let ids: Vec<_> = d.ids().collect();
        align(&mut d, &ids, Align::Horizontal);
        assert_eq!(
            d.nodes.iter().map(|n| n.x).collect::<Vec<_>>(),
            [0., 160., 300., 400., 500.]
        );
        assert_eq!(d.nodes[1].y, 126.);
    }

    #[test]
    fn align_selected_to_a_locked_shape_only() {
        let mut d = row();
        d.nodes[2].locked = true;
        d.nodes[2].h = 180.;
        let ids = [d.nodes[0].id, d.nodes[2].id];
        align(&mut d, &ids, Align::Top);
        assert_eq!(d.nodes[0].y, 217.);
        assert_eq!(d.nodes[2].y, 252.);
        assert_eq!(d.nodes[1].y, 126.);
        d.locked = true;
        let snapshot = d.clone();
        align(&mut d, &ids, Align::Right);
        assert_eq!(d, snapshot);
    }

    #[test]
    fn alignment_is_atomic_at_the_canvas_boundary() {
        let mut d = row();
        d.nodes[0].x = 1_000_000.;
        d.nodes[0].w = 4096.;
        d.nodes[1].w = 4096.;
        let ids: Vec<_> = d.ids().collect();
        let before = d.clone();
        align(&mut d, &ids, Align::Right);
        assert_eq!(d, before);
        align(&mut d, &ids, Align::Center);
        assert!(d.nodes.windows(2).all(|p| p[0].x == p[1].x));
    }
}
