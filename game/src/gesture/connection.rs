//! A draft lives outside the book until the second click or a valid drop.
//! Use its eventual ID and route so parallel links keep their preview lane.
use super::{
    Book, Event, Tool, View,
    handles::{Anchor, Endpoint},
};
use crate::art::{BLUE, DEEP, MINT, arrow, outline};
use bevy_egui::egui::{Color32, Painter, Pos2, Shape, Stroke};
use station::{Arrows, Id, Link, geometry};

pub(super) struct Connection {
    draft: Link,
    moving: Option<Endpoint>,
}

impl Connection {
    pub(super) fn new(source: Anchor, kind: station::LinkKind) -> Self {
        let mut draft = Link::new(source.node, Id::nil());
        draft.set_kind(kind);
        draft.from_port = source.port;
        draft.trace.start = source.fraction;
        Self {
            draft,
            moving: None,
        }
    }

    pub(super) fn rewire(book: &Book, moving: Endpoint) -> Result<Self, String> {
        let edge = book
            .page()
            .link(moving.edge)
            .ok_or("This connector no longer exists.")?;
        Ok(Self {
            draft: edge.clone(),
            moving: Some(moving),
        })
    }

    pub(super) fn fixed(&self) -> Anchor {
        if self.moving.is_some_and(|e| e.source) {
            Anchor {
                node: self.draft.to,
                port: self.draft.to_port,
                fraction: self.draft.trace.end,
            }
        } else {
            Anchor {
                node: self.draft.from,
                port: self.draft.from_port,
                fraction: self.draft.trace.start,
            }
        }
    }

    pub(super) fn target(view: &View, book: &Book, end: Pos2, inside: bool) -> Option<Anchor> {
        if !inside {
            return None;
        }
        let id = view.hit_for(book.page(), end, true)?;
        Some(Anchor::at(view, book.page().node(id)?, end))
    }

    fn attach(&mut self, target: Anchor) {
        if let Some(e) = self.moving {
            e.attach(&mut self.draft, target);
        } else {
            self.draft.to = target.node;
            self.draft.to_port = target.port;
            self.draft.trace.end = target.fraction;
        }
    }

    fn accepts(&self, target: Anchor) -> bool {
        let source = self.fixed();
        source.node != target.node
            || matches!((source.port,target.port),(Some(a),Some(b)) if a!=b)
            || matches!((source.fraction,target.fraction),(Some(a),Some(b)) if a!=b)
    }

    pub(super) fn commit(mut self, book: &mut Book, tool: &mut Tool, target: Anchor) -> Event {
        if !self.accepts(target) {
            return Event::Error("Choose another node or a different port on this one.".into());
        }
        if let Some(endpoint) = self.moving {
            return endpoint.reconnect(book, target);
        }
        self.attach(target);
        match book.connect(self.draft) {
            Ok(()) => {
                *tool = Tool::Select;
                Event::Connected
            }
            Err(e) => Event::Error(e),
        }
    }

    pub(super) fn preview(
        &mut self,
        p: &Painter,
        view: &View,
        book: &Book,
        end: Pos2,
        inside: bool,
    ) {
        let fixed = self.fixed();
        let page = book.page();
        let moving_source = self.moving.is_some_and(|e| e.source);
        if let Some(target) = Self::target(view, book, end, inside)
            && let Some(node) = page.node(target.node)
        {
            if !self.accepts(target) || (!view.flat && page.locked) {
                if !view.flat {
                    view.draft_source(p, node, page.locked);
                }
                if !page.locked
                    && let Some(pin) = fixed.position(view, book)
                {
                    p.circle(pin, 5., DEEP, Stroke::new(2_f32, BLUE));
                }
                return;
            }
            self.attach(target);
            let points = view.route(page, &self.draft);
            if view.flat {
                outline(p, view.rect(node).expand(4.), MINT, 4.);
                paint(p, points, MINT, self.draft.arrows);
            } else {
                view.draft_link(p, &points, &self.draft, Some(node), moving_source);
            }
            return;
        }
        let Some(node) = page.node(fixed.node) else {
            return;
        };
        let port = fixed
            .position(view, book)
            .or_else(|| self.moving.map(|e| e.port))
            .unwrap_or_else(|| {
                view.ports(node)
                    .into_iter()
                    .min_by(|a, b| a.distance_sq(end).total_cmp(&b.distance_sq(end)))
                    .unwrap()
            });
        let (a, b) = if moving_source {
            (end, port)
        } else {
            (port, end)
        };
        if view.flat {
            paint(p, vec![a, b], BLUE, self.draft.arrows);
        } else {
            let points: Vec<_> = geometry::orbital_span(a.into(), b.into())
                .into_iter()
                .map(Pos2::from)
                .collect();
            view.draft_link(p, &points, &self.draft, None, moving_source);
        }
    }
}

fn paint(p: &Painter, points: Vec<Pos2>, color: Color32, arrows: Arrows) {
    if points.len() < 2 {
        return;
    }
    let start = points[0];
    let next = points[1];
    let end = points[points.len() - 1];
    let previous = points[points.len() - 2];
    p.add(Shape::line(points, Stroke::new(2_f32, color)));
    if arrows != Arrows::None {
        arrow(p, end, end - previous, 10., color);
    }
    if arrows == Arrows::Both {
        arrow(p, start, start - next, 10., color);
    }
    for pin in [start, end] {
        p.circle(pin, 3.5, DEEP, Stroke::new(2_f32, color));
    }
}
