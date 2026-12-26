//! Align the dragged node to visible neighbors while translating its entire selection.
use super::{Book, View, snap_drag};
use crate::art::{MINT, line};
use bevy_egui::egui::{Painter, Pos2, Rect, Vec2, pos2, vec2};
use station::Node;
use std::collections::HashSet;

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
                    references.push(Rect::from_center_size(pos2(n.x, n.y), vec2(n.w, n.h)));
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
        let mut target = snap_drag(view, self.anchor, delta) - self.anchor;
        if view.snap {
            let moving = Rect::from_center_size(self.anchor + delta, self.size);
            for axis in [0, 1] {
                let mut closest = (5. / view.scale).min(8.);
                let mut guide = None;
                for peer in &self.references {
                    for (a, b) in [
                        (moving.center(), peer.center()),
                        (moving.min, peer.min),
                        (moving.max, peer.max),
                    ] {
                        let offset = b[axis] - a[axis];
                        if offset.abs() < closest && (delta[axis] != 0. || offset == 0.) {
                            closest = offset.abs();
                            target[axis] = delta[axis] + offset;
                            guide = Some((b[axis], *peer));
                        }
                    }
                }
                if let Some((position, peer)) = guide {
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
        }
        let step = target - self.applied;
        if step != Vec2::ZERO {
            book.move_selection(step.x, step.y);
            self.applied = target;
        }
    }
}
