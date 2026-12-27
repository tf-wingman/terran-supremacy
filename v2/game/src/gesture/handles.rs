use super::{Book, Event, View, snap_drag};
use crate::art::{BLUE, DEEP, MINT};
use bevy_egui::egui::{CursorIcon, Painter, Pos2, Stroke, Vec2, pos2, vec2};
use station::{Id, Link, Node, Port, geometry};

/// Keep the selected side in graph coordinates, including between two clicks
/// separated by a pan or zoom. Clicking the body leaves routing automatic.
#[derive(Clone, Copy)]
pub(super) struct Anchor {
    pub node: Id,
    pub port: Option<Port>,
    pub fraction: Option<[f32; 2]>,
}

impl Anchor {
    pub(super) fn at(view: &View, node: &Node, point: Pos2) -> Self {
        // At overview zoom the body must still be draggable between handles.
        let radius = (view.rect(node).size().min_elem() * 0.3).min(8.);
        let port = Port::ALL
            .into_iter()
            .zip(view.ports(node))
            .find(|(_, p)| point.distance(*p) <= radius)
            .map(|(port, _)| port);
        let r = view.rect(node);
        let fraction = if node.kind == station::Kind::Lifeline
            && (point.x - r.center().x).abs() <= 8.
            && point.y >= r.top() + 68. * view.scale
        {
            Some([0.5, ((point.y - r.top()) / r.height()).clamp(0., 1.)])
        } else {
            None
        };
        Self {
            node: node.id,
            port: if fraction.is_some() { None } else { port },
            fraction,
        }
    }

    pub(super) fn position(self, view: &View, book: &Book) -> Option<Pos2> {
        let node = book.page().node(self.node)?;
        if let Some(f) = self.fraction {
            let r = view.rect(node);
            return Some(r.min + r.size() * Vec2::from(f));
        }
        let port = self.port?;
        Port::ALL
            .into_iter()
            .zip(view.ports(node))
            .find(|(p, _)| *p == port)
            .map(|(_, pos)| pos)
    }
}

#[derive(Clone, Copy)]
pub(super) enum Handle {
    Port(Anchor),
    Corner(Corner),
    Endpoint(Endpoint),
    Bend {
        edge: Id,
        anchor: Pos2,
        waypoint: Option<usize>,
    },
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
        if !node.locked && book.selection.contains(&node.id) {
            let radius = (r.size().min_elem() * 0.3).min(8.);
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
        let anchor = Anchor::at(view, node, point);
        anchor.port.map(|_| Self::Port(anchor))
    }

    pub(super) fn cursor(self) -> CursorIcon {
        match self {
            Self::Port(_) | Self::Endpoint(_) => CursorIcon::Crosshair,
            Self::Corner(corner) => corner.cursor(),
            Self::Bend { .. } => CursorIcon::Grab,
        }
    }
}

pub(super) struct EdgeHandles {
    id: Id,
    start: Pos2,
    end: Pos2,
    bends: Vec<(Pos2, Option<usize>)>,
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
            start: view.at((*path.first()?).into()),
            end: view.at((*path.last()?).into()),
            bends: if edge.trace.via.is_empty() {
                vec![(view.link_handle(page, edge)?, None)]
            } else {
                edge.trace
                    .via
                    .iter()
                    .enumerate()
                    .map(|(i, &p)| (view.at(p.into()), Some(i)))
                    .collect()
            },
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
        if let Some(&(q, waypoint)) = self
            .bends
            .iter()
            .min_by(|a, b| point.distance_sq(a.0).total_cmp(&point.distance_sq(b.0)))
            && point.distance(q) <= 9_f32.min(start).min(end)
        {
            return Some(Handle::Bend {
                edge: self.id,
                anchor: view.world(q),
                waypoint,
            });
        }
        if start.min(end) > 8. {
            return None;
        }
        let source = start < end;
        Some(Handle::Endpoint(Endpoint {
            edge: self.id,
            source,
            port: if source { self.end } else { self.start },
        }))
    }
}

#[derive(Clone, Copy)]
pub(super) struct Endpoint {
    pub edge: Id,
    pub source: bool,
    pub port: Pos2,
}

impl Endpoint {
    pub(super) fn attach(self, edge: &mut Link, target: Anchor) {
        if self.source {
            edge.from = target.node;
            edge.from_port = target.port;
            edge.trace.start = target.fraction;
        } else {
            edge.to = target.node;
            edge.to_port = target.port;
            edge.trace.end = target.fraction;
        }
    }

    pub(super) fn reconnect(self, book: &mut Book, target: Anchor) -> Event {
        if book.page().locked(self.edge) {
            return Event::Error("Unlock this connector before reconnecting it.".into());
        }
        match book.edit(|b| {
            if let Some(edge) = b.page_mut().links.iter_mut().find(|e| e.id == self.edge) {
                self.attach(edge, target);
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
