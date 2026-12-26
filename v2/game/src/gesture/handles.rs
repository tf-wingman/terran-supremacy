use super::{Book, View, snap_drag};
use bevy_egui::egui::{CursorIcon, Pos2, Vec2, pos2, vec2};
use station::Id;

#[derive(Clone, Copy)]
pub(super) enum Handle {
    Port { source: Id, port: Pos2 },
    Corner(Corner),
}

impl Handle {
    pub(super) fn at(view: &View, book: &Book, point: Pos2, hit: Option<Id>) -> Option<Self> {
        let page = book.page();
        if page.locked {
            return None;
        }
        let node = page.node(hit?)?;
        let r = view.rect(node);
        // At overview zoom the body must still be draggable between handles.
        let radius = (r.size().min_elem() * 0.3).min(8.);
        if !node.locked && book.selection.contains(&node.id) {
            for corner in [r.min, r.max, r.right_top(), r.left_bottom()] {
                if point.distance(corner) <= radius {
                    let offset = (corner - r.center()) / view.scale;
                    let center = pos2(node.x, node.y);
                    return Some(Self::Corner(Corner {
                        node: node.id,
                        corner: center + offset,
                        fixed: center - offset,
                    }));
                }
            }
        }
        view.ports(node)
            .into_iter()
            .find(|port| point.distance(*port) <= radius)
            .map(|port| Self::Port {
                source: node.id,
                port,
            })
    }

    pub(super) fn cursor(self) -> CursorIcon {
        match self {
            Self::Port { .. } => CursorIcon::Crosshair,
            Self::Corner(corner) => corner.cursor(),
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Corner {
    node: Id,
    corner: Pos2,
    fixed: Pos2,
}

impl Corner {
    fn cursor(self) -> CursorIcon {
        let side = self.corner - self.fixed;
        if side.x * side.y > 0. {
            CursorIcon::ResizeNwSe
        } else {
            CursorIcon::ResizeNeSw
        }
    }

    pub(super) fn resize(self, view: &View, book: &mut Book, delta: Vec2) -> CursorIcon {
        let target = snap_drag(view, self.corner, delta);
        let side = self.corner - self.fixed;
        let sign = vec2(side.x.signum(), side.y.signum());
        let size = ((target - self.fixed) * sign).clamp(vec2(32., 24.), Vec2::splat(4096.));
        let center = self.fixed + size * sign * 0.5;
        if let Some(node) = book.page_mut().nodes.iter_mut().find(|n| n.id == self.node) {
            node.x = center.x;
            node.y = center.y;
            node.w = size.x;
            node.h = size.y;
        }
        self.cursor()
    }
}
