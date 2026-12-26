use super::{Book, Event, View, snap_drag};
use crate::art::{BLUE, DEEP, MINT};
use bevy_egui::egui::{CursorIcon, Painter, Pos2, Stroke, Vec2, pos2, vec2};
use station::{Id, geometry};

#[derive(Clone, Copy)]
pub(super) enum Handle {
    Port { source: Id, port: Pos2 },
    Corner(Corner),
    Endpoint(Endpoint),
    Bend { edge: Id, anchor: Pos2 },
}

impl Handle {
    pub(super) fn at(
        view: &View,
        book: &Book,
        point: Pos2,
        hit: Option<Id>,
        edge: Option<&EdgeHandles>,
    ) -> Option<Self> {
        let page = book.page();
        if page.locked {
            return None;
        }
        // A selected link terminates on a node. Give its two handles
        // priority over the underlying ports until the link is deselected.
        if let Some(handle) = edge.and_then(|e| e.hit(view, point)) {
            return Some(handle);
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
            Self::Port { .. } | Self::Endpoint(_) => CursorIcon::Crosshair,
            Self::Corner(corner) => corner.cursor(),
            Self::Bend { .. } => CursorIcon::Grab,
        }
    }
}

pub(super) struct EdgeHandles {
    id: Id,
    from: Id,
    to: Id,
    start: Pos2,
    end: Pos2,
    bend: Pos2,
}

impl EdgeHandles {
    pub(super) fn new(view: &View, book: &Book) -> Option<Self> {
        let page = book.page();
        let edge = page.link(book.single()?)?;
        if edge.locked || page.locked {
            return None;
        }
        let path = geometry::path(page, edge);
        Some(Self {
            id: edge.id,
            from: edge.from,
            to: edge.to,
            start: view.at((*path.first()?).into()),
            end: view.at((*path.last()?).into()),
            bend: view.link_handle(page, edge)?,
        })
    }

    pub(super) fn paint(&self, p: &Painter) {
        for (point, color) in [(self.start, BLUE), (self.end, MINT)] {
            p.circle(point, 5., DEEP, Stroke::new(2_f32, color));
        }
    }

    fn hit(&self, view: &View, point: Pos2) -> Option<Handle> {
        let start = point.distance(self.start);
        let end = point.distance(self.end);
        let bend = point.distance(self.bend);
        if bend <= 9. && bend <= start.min(end) {
            return Some(Handle::Bend {
                edge: self.id,
                anchor: view.world(self.bend),
            });
        }
        if start.min(end) > 8. {
            return None;
        }
        let source = start < end;
        Some(Handle::Endpoint(Endpoint {
            edge: self.id,
            source,
            other: if source { self.to } else { self.from },
            port: if source { self.end } else { self.start },
        }))
    }
}

#[derive(Clone, Copy)]
pub(super) struct Endpoint {
    pub edge: Id,
    pub source: bool,
    pub other: Id,
    pub port: Pos2,
}

impl Endpoint {
    pub(super) fn reconnect(self, book: &mut Book, target: Id) -> Event {
        if self.other == target {
            return Event::Error("Choose a different destination node.".into());
        }
        if book.page().locked(self.edge) {
            return Event::Error("Unlock this connector before reconnecting it.".into());
        }
        match book.edit(|b| {
            if let Some(edge) = b.page_mut().links.iter_mut().find(|e| e.id == self.edge) {
                if self.source {
                    edge.from = target;
                } else {
                    edge.to = target;
                }
            }
        }) {
            Ok(()) => Event::Connected,
            Err(e) => Event::Error(e),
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
