//! Use the same visible reference geometry for placement and group translation.
use super::{Book, View, snap};
use crate::art::{MINT, line};
use bevy_egui::egui::{Painter, Pos2, Rect, Vec2, pos2, vec2};
use station::{Kind, Node};
use std::collections::HashSet;

fn bounds(n: &Node) -> Rect {
    Rect::from_center_size(pos2(n.x, n.y), vec2(n.w, n.h))
}

fn aligned(
    view: &View,
    center: Pos2,
    size: Vec2,
    axes: [bool; 2],
    peers: impl Iterator<Item = Rect>,
    painter: Option<&Painter>,
) -> Pos2 {
    if !view.snap {
        return center;
    }
    let mut target = snap(view, center);
    let moving = Rect::from_center_size(center, size);
    let mut nearest = [(5. / view.scale).min(8.); 2];
    let mut guides = [None; 2];
    for peer in peers {
        for (a, b) in [
            (center, peer.center()),
            (moving.min, peer.min),
            (moving.max, peer.max),
        ] {
            for axis in [0, 1] {
                let offset = b[axis] - a[axis];
                if offset.abs() < nearest[axis] && (axes[axis] || offset == 0.) {
                    nearest[axis] = offset.abs();
                    target[axis] = center[axis] + offset;
                    guides[axis] = Some((b[axis], peer));
                }
            }
        }
    }
    for axis in [0, 1] {
        // Do not move an off-grid coordinate on a stationary drag axis.
        if !axes[axis] {
            target[axis] = center[axis];
        }
        if let (Some(p), Some((position, peer))) = (painter, guides[axis]) {
            let mut r = moving.union(peer).expand(10. / view.scale);
            r.min[axis] = position;
            r.max[axis] = position;
            line(
                p,
                view.at(r.min),
                view.at(r.max),
                MINT.gamma_multiply(0.8),
                1.,
            );
        }
    }
    target
}

/// The drag preview and the final drop must resolve to exactly the same point.
/// All visible nodes are stationary references, including the current selection.
pub fn placement(
    view: &View,
    book: &Book,
    kind: Kind,
    point: Pos2,
    painter: Option<&Painter>,
) -> Node {
    let mut node = Node::new(kind, point.x, point.y);
    let peers = book
        .page()
        .nodes
        .iter()
        .filter(|n| view.area.intersects(view.rect(n)))
        .map(bounds);
    let at = aligned(view, point, vec2(node.w, node.h), [true; 2], peers, painter);
    node.x = at.x;
    node.y = at.y;
    node
}

pub(super) struct Translation {
    anchor: Pos2,
    size: Vec2,
    applied: Vec2,
    references: Vec<Rect>,
}

impl Translation {
    pub(super) fn new(view: &View, book: &Book, node: &Node) -> Self {
        let mut references = Vec::new();
        if view.snap {
            // Sample once. Moving nodes must never snap to their previous positions.
            let selected: HashSet<_> = book.selection.iter().copied().collect();
            for n in &book.page().nodes {
                if (n.locked || !selected.contains(&n.id)) && view.area.intersects(view.rect(n)) {
                    references.push(bounds(n));
                }
            }
        }
        Self {
            anchor: pos2(node.x, node.y),
            size: vec2(node.w, node.h),
            applied: Vec2::ZERO,
            references,
        }
    }

    pub(super) fn apply(&mut self, p: &Painter, view: &View, book: &mut Book, delta: Vec2) {
        let target = aligned(
            view,
            self.anchor + delta,
            self.size,
            [delta.x != 0., delta.y != 0.],
            self.references.iter().copied(),
            Some(p),
        ) - self.anchor;
        let step = target - self.applied;
        if step != Vec2::ZERO {
            book.move_selection(step.x, step.y);
            self.applied = target;
        }
    }
}
