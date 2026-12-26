//! Canvas input shared by the mouse and controller pointer. A live transform is
//! provisional until release, so the host should defer sync while `active()`.
use crate::{
    art::{BLUE, MINT, arrow, line, outline},
    book::{Book, Snapshot},
    canvas::View,
};
use bevy_egui::egui::{
    CursorIcon, Event as Input, Key, Painter, PointerButton, Pos2, Rect, Sense, TouchPhase, Ui,
    Vec2, pos2,
};
use station::{Id, Kind, Link, Node, geometry};

mod guides;
mod handles;
use guides::Translation;
use handles::{Anchor, Corner, EdgeHandles, Endpoint, Handle};

#[cfg(test)]
mod tests;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Tool {
    #[default]
    Select,
    Hand,
    Connect,
    Place(Kind),
}

#[derive(Debug, PartialEq)]
pub enum Event {
    Error(String),
    Context(Pos2),
    Rename(Id),
    Placed,
    Connected,
    Selected,
    Moved,
}

#[derive(Default)]
pub struct Gesture {
    drag: Option<Drag>,
    source: Option<Anchor>,
    last_click: Option<Id>,
}

struct Drag {
    start: Pos2,
    action: Action,
}

enum Action {
    Pan {
        center: Pos2,
    },
    Marquee {
        additive: bool,
    },
    Connect(Anchor),
    Reconnect(Endpoint),
    Edit {
        before: Snapshot,
        transform: Transform,
    },
}

enum Transform {
    Move(Translation),
    Resize(Corner),
    Bend { edge: Id, anchor: Pos2 },
}

impl Gesture {
    pub fn active(&self) -> bool {
        self.drag.is_some()
    }

    pub fn cancel(&mut self, book: &mut Book) {
        if let Some(Drag {
            action: Action::Edit { before, .. },
            ..
        }) = self.drag.take()
        {
            book.restore(before);
        }
        self.source = None;
        self.last_click = None;
    }

    /// Run after the scene is drawn. Let egui arbitrate pointer capture, in
    /// particular when a floating panel or palette item covers the canvas.
    pub fn frame(
        &mut self,
        ui: &mut Ui,
        view: &mut View,
        book: &mut Book,
        tool: &mut Tool,
    ) -> Vec<Event> {
        let mut events = Vec::new();
        let response = ui.interact(
            view.area,
            ui.make_persistent_id("canvas"),
            Sense::click_and_drag(),
        );
        let painter = ui.painter().with_clip_rect(view.area);
        let (pointer, origin, additive, space, escape, focused) = ui.input(|i| {
            (
                i.pointer.interact_pos(),
                i.pointer.press_origin(),
                i.modifiers.shift || i.modifiers.command,
                i.key_down(Key::Space),
                i.key_pressed(Key::Escape),
                i.focused,
            )
        });
        if *tool != Tool::Connect
            || self
                .source
                .is_some_and(|a| book.page().node(a.node).is_none())
        {
            self.source = None;
        }
        // A controller disconnect synthesizes a release, then PointerGone.
        // A real touch release can also end with PointerGone and should commit.
        let lost_capture = self.active()
            && ui.input(|i| {
                i.events.contains(&Input::PointerGone)
                    && !i.events.iter().any(|e| {
                        matches!(
                            e,
                            Input::Touch {
                                phase: TouchPhase::End,
                                ..
                            }
                        )
                    })
            });
        if !focused
            || !ui.is_enabled()
            || lost_capture
            || (escape && (self.active() || !ui.ctx().wants_keyboard_input()))
        {
            if let Some(Drag {
                action: Action::Pan { center },
                ..
            }) = self.drag
            {
                view.center = center;
            }
            if self.active() {
                ui.ctx().request_repaint();
            }
            self.cancel(book);
            if escape {
                *tool = Tool::Select;
            }
            return events;
        }
        let Some(point) = pointer else {
            if self.active() {
                self.cancel(book);
            }
            return events;
        };
        let inside = response.contains_pointer() && view.area.contains(point);
        let hand = *tool == Tool::Hand || (space && !ui.ctx().wants_keyboard_input());
        let edge = if !self.active() && !hand && *tool == Tool::Select {
            EdgeHandles::new(view, book)
        } else {
            None
        };
        if let Some(edge) = &edge {
            edge.paint(&painter);
        }
        let middle = response.drag_started_by(PointerButton::Middle);
        if (middle || response.drag_started_by(PointerButton::Primary))
            && let Some(start) = origin.filter(|p| view.area.contains(*p))
        {
            self.last_click = None;
            let action = if hand || middle {
                Ok(Some(Action::Pan {
                    center: view.center,
                }))
            } else {
                self.begin(view, book, *tool, start, additive, edge.as_ref())
            };
            match action {
                Ok(Some(action)) => self.drag = Some(Drag { start, action }),
                Ok(None) => {}
                Err(e) => events.push(Event::Error(e)),
            }
        }
        if let Some(drag) = &mut self.drag {
            if !response.dragged() && !response.drag_stopped() {
                self.cancel(book);
                return events;
            }
            let end = view.area.clamp(point);
            let cursor = drag.update(&painter, view, book, end);
            ui.ctx().set_cursor_icon(cursor);
            if response.drag_stopped() {
                let drag = self.drag.take().unwrap();
                if let Some(event) = drag.finish(view, book, tool, end, inside) {
                    events.push(event);
                }
            }
            ui.ctx().request_repaint();
            return events;
        }

        if !inside || !response.hovered() {
            return events;
        }
        let zoom = ui.input(|i| (i.smooth_scroll_delta.y * 0.004).exp() * i.zoom_delta());
        if zoom != 1. {
            view.zoom(zoom, point);
            ui.ctx().request_repaint();
        }
        let hit = view.hit(book.page(), point);
        let handle = Handle::at(view, book, point, hit, edge.as_ref());
        let hit = match handle {
            Some(Handle::Endpoint(e)) => Some(e.edge),
            Some(Handle::Bend { edge, .. }) => Some(edge),
            _ => hit,
        };
        let cursor = if hand {
            CursorIcon::Grab
        } else if *tool != Tool::Select {
            CursorIcon::Crosshair
        } else if let Some(handle) = handle {
            handle.cursor()
        } else if hit.is_some_and(|id| !book.page().locked(id)) {
            CursorIcon::Move
        } else {
            CursorIcon::Default
        };
        ui.ctx().set_cursor_icon(cursor);
        if response.secondary_clicked() {
            self.cancel(book);
            *tool = Tool::Select;
            match hit {
                Some(id) if !book.selection.contains(&id) => book.select(id, additive),
                None if !additive => book.selection.clear(),
                _ => {}
            }
            events.push(Event::Context(point));
        } else if response.clicked() && !hand {
            if !additive && *tool == Tool::Select && matches!(handle, Some(Handle::Port(_))) {
                *tool = Tool::Connect;
            }
            let rename = response.double_clicked() && self.last_click == hit && !additive;
            self.last_click = hit;
            match *tool {
                Tool::Place(kind) => {
                    let q = snap(view, view.world(point));
                    events.push(match book.add(Node::new(kind, q.x, q.y)) {
                        Ok(()) => {
                            *tool = Tool::Select;
                            Event::Placed
                        }
                        Err(e) => Event::Error(e),
                    });
                }
                Tool::Connect => {
                    if let Err(e) = book.writable() {
                        events.push(Event::Error(e));
                    } else if let Some(node) = hit.and_then(|id| book.page().node(id)) {
                        let target = Anchor::at(view, node, point);
                        if let Some(source) = self.source.take() {
                            events.push(connect(book, tool, source, target));
                        } else {
                            self.source = Some(target);
                            book.select(target.node, false);
                            events.push(Event::Selected);
                        }
                    } else {
                        self.source = None;
                    }
                }
                Tool::Select => {
                    if let Some(id) = hit {
                        book.select(id, additive);
                        if rename && !book.page().locked(id) {
                            events.push(Event::Rename(id));
                        } else {
                            events.push(Event::Selected);
                        }
                    } else if !additive {
                        book.selection.clear();
                        events.push(Event::Selected);
                    }
                }
                Tool::Hand => {}
            }
        }
        if let Some(source) = self.source {
            preview(
                &painter,
                view,
                book,
                source.node,
                source.position(view, book),
                point,
                false,
            );
        }
        if !events.is_empty() {
            ui.ctx().request_repaint();
        }
        events
    }

    fn begin(
        &mut self,
        view: &View,
        book: &mut Book,
        tool: Tool,
        start: Pos2,
        additive: bool,
        edge: Option<&EdgeHandles>,
    ) -> Result<Option<Action>, String> {
        let hit = view.hit(book.page(), start);
        if tool == Tool::Connect {
            book.writable()?;
            let source = self.source.take().or_else(|| {
                hit.and_then(|id| book.page().node(id))
                    .map(|n| Anchor::at(view, n, start))
            });
            return Ok(source.map(Action::Connect));
        }
        if tool != Tool::Select {
            return Ok(None);
        }
        if let Some(handle) = Handle::at(view, book, start, hit, edge) {
            return Ok(Some(match handle {
                Handle::Port(source) => Action::Connect(source),
                Handle::Corner(corner) => Action::Edit {
                    before: book.before(),
                    transform: Transform::Resize(corner),
                },
                Handle::Endpoint(e) => Action::Reconnect(e),
                Handle::Bend { edge, anchor } => Action::Edit {
                    before: book.before(),
                    transform: Transform::Bend { edge, anchor },
                },
            }));
        }
        let Some(id) = hit else {
            return Ok(Some(Action::Marquee { additive }));
        };
        if book.page().locked(id) {
            return Err("Unlock this item before moving it.".into());
        }
        let before = book.before();
        if !book.selection.contains(&id) {
            book.select(id, additive);
        }
        let transform = if let Some(node) = book.page().node(id) {
            Transform::Move(Translation::new(view, book, node))
        } else {
            Transform::Bend {
                edge: id,
                anchor: view.world(start),
            }
        };
        Ok(Some(Action::Edit { before, transform }))
    }
}

impl Drag {
    fn update(&mut self, p: &Painter, view: &mut View, book: &mut Book, end: Pos2) -> CursorIcon {
        let delta = (end - self.start) / view.scale;
        match &mut self.action {
            Action::Pan { center } => {
                view.center = *center - delta;
                CursorIcon::Grabbing
            }
            Action::Marquee { .. } => {
                let r = Rect::from_two_pos(self.start, end);
                p.rect_filled(r, 0., BLUE.gamma_multiply(0.12));
                outline(p, r, BLUE, 0.);
                CursorIcon::Crosshair
            }
            Action::Connect(source) => {
                preview(
                    p,
                    view,
                    book,
                    source.node,
                    source.position(view, book),
                    end,
                    false,
                );
                CursorIcon::Crosshair
            }
            Action::Reconnect(e) => {
                preview(p, view, book, e.other, Some(e.port), end, e.source);
                CursorIcon::Crosshair
            }
            Action::Edit { transform, .. } => match transform {
                Transform::Move(translation) => {
                    translation.apply(p, view, book, delta);
                    CursorIcon::Grabbing
                }
                Transform::Resize(corner) => corner.resize(view, book, delta),
                Transform::Bend { edge, anchor } => {
                    let q = snap_drag(view, *anchor, delta);
                    if let Some(e) = book.page_mut().links.iter_mut().find(|e| e.id == *edge) {
                        e.bend = Some([q.x, q.y]);
                    }
                    CursorIcon::Grabbing
                }
            },
        }
    }

    fn finish(
        self,
        view: &View,
        book: &mut Book,
        tool: &mut Tool,
        end: Pos2,
        inside: bool,
    ) -> Option<Event> {
        let drop_target = |book: &Book| {
            if inside {
                let id = view.hit(book.page(), end)?;
                let node = book.page().node(id)?;
                Some(Anchor::at(view, node, end))
            } else {
                None
            }
        };
        match self.action {
            Action::Pan { .. } => None,
            Action::Marquee { additive } => {
                let r = Rect::from_two_pos(self.start, end);
                let d = book.page();
                let nodes = d
                    .nodes
                    .iter()
                    .filter(|n| r.intersects(view.rect(n)))
                    .map(|n| n.id);
                let links = d
                    .links
                    .iter()
                    .filter(|e| {
                        let path = geometry::path(d, e);
                        !path.is_empty() && path.iter().all(|&q| r.contains(view.at(q.into())))
                    })
                    .map(|e| e.id);
                let mut selected = if additive {
                    book.selection.clone()
                } else {
                    vec![]
                };
                for id in nodes.chain(links) {
                    if !selected.contains(&id) {
                        selected.push(id);
                    }
                }
                book.selection = selected;
                Some(Event::Selected)
            }
            Action::Connect(source) => {
                drop_target(book).map(|target| connect(book, tool, source, target))
            }
            Action::Reconnect(e) => drop_target(book).map(|target| e.reconnect(book, target)),
            // Returning to the press point should leave automatic routing intact.
            Action::Edit { before, .. } if self.start.distance(end) < 0.5 => {
                book.restore(before);
                None
            }
            Action::Edit { before, .. } => Some(match book.commit(before) {
                Ok(()) => Event::Moved,
                Err(e) => Event::Error(e),
            }),
        }
    }
}

fn connect(book: &mut Book, tool: &mut Tool, source: Anchor, target: Anchor) -> Event {
    if source.node == target.node {
        return Event::Error("Choose a different destination node.".into());
    }
    let mut link = Link::new(source.node, target.node);
    link.from_port = source.port;
    link.to_port = target.port;
    match book.connect(link) {
        Ok(()) => {
            *tool = Tool::Select;
            Event::Connected
        }
        Err(e) => Event::Error(e),
    }
}

fn preview(
    p: &Painter,
    view: &View,
    book: &Book,
    source: Id,
    port: Option<Pos2>,
    end: Pos2,
    reverse: bool,
) {
    let d = book.page();
    let Some(n) = d.node(source) else { return };
    let target = view
        .hit(d, end)
        .filter(|&id| id != source)
        .and_then(|id| d.node(id));
    let color = if let Some(node) = target {
        outline(p, view.rect(node).expand(4.), MINT, 4.);
        MINT
    } else {
        BLUE
    };
    let port = port.unwrap_or_else(|| {
        view.ports(n)
            .into_iter()
            .min_by(|a, b| a.distance_sq(end).total_cmp(&b.distance_sq(end)))
            .unwrap()
    });
    line(p, port, end, color, 2.);
    if reverse {
        arrow(p, port, port - end, 10., color);
    } else {
        arrow(p, end, end - port, 10., color);
    }
}

// Preserve off-grid coordinates on an untouched axis, including imported diagrams.
fn snap_drag(view: &View, anchor: Pos2, delta: Vec2) -> Pos2 {
    let q = snap(view, anchor + delta);
    pos2(
        if delta.x == 0. { anchor.x } else { q.x },
        if delta.y == 0. { anchor.y } else { q.y },
    )
}

pub fn snap(view: &View, p: Pos2) -> Pos2 {
    if view.snap {
        pos2((p.x / 16.).round() * 16., (p.y / 16.).round() * 16.)
    } else {
        p
    }
}
