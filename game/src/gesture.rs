//! Canvas input shared by the mouse and controller pointer. A live transform is
//! provisional until release, so the host should defer sync while `active()`.
use crate::{
    art::{BLUE, outline},
    book::{Book, Snapshot},
    canvas::View,
};
use bevy_egui::egui::{
    CursorIcon, Event as Input, Key, Painter, PointerButton, Pos2, Rect, Sense, TouchPhase, Ui,
    Vec2, pos2,
};
use station::{Id, Kind};

mod camera;
mod connection;
mod guides;
mod handles;
use connection::Connection;
use guides::Translation;
pub use guides::placement;
use handles::{Anchor, Corner, EdgeHandles, Handle};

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
    Detail(Id),
    Placed,
    Connected,
    Selected,
    Moved,
}

#[derive(Default)]
pub struct Gesture {
    pub connector: station::LinkKind,
    drag: Option<Drag>,
    pending: Option<Connection>,
    last_click: Option<Id>,
    wheel: Option<camera::Wheel>,
    pinching: bool,
    hud_press: bool,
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
    Connect(Connection),
    Edit {
        before: Snapshot,
        transform: Transform,
    },
}

enum Transform {
    Move(Translation),
    Resize(Corner),
    Bend {
        edge: Id,
        anchor: Pos2,
        waypoint: Option<usize>,
    },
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
        self.pending = None;
        self.connector = station::LinkKind::Bridge;
        self.last_click = None;
        self.wheel = None;
        self.pinching = false;
        self.hud_press = false;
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
        self.frame_masked(ui, view, book, tool, false)
    }

    /// Pass `blocked` when a HUD element shares the canvas's egui layer
    /// and covers the pointer, including while the canvas owns a drag.
    pub fn frame_masked(
        &mut self,
        ui: &mut Ui,
        view: &mut View,
        book: &mut Book,
        tool: &mut Tool,
        blocked: bool,
    ) -> Vec<Event> {
        let mut events = Vec::new();
        // Early returns (lost focus, overlays and drags) interrupt camera motion.
        let wheel = self.wheel.take();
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
        if *tool != Tool::Connect {
            self.connector = station::LinkKind::Bridge;
        }
        if *tool != Tool::Connect
            || self
                .pending
                .as_ref()
                .is_some_and(|c| book.page().node(c.fixed().node).is_none())
        {
            self.pending = None;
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
        // Keep capture when crossing an instrument. Freeze the transform,
        // and roll it back if the pointer is released over the instrument.
        let covered = !response.contains_pointer()
            && ui
                .ctx()
                .pointer_latest_pos()
                .is_some_and(|p| view.area.contains(p));
        // A press on empty panel chrome can otherwise become a canvas drag
        // when the pointer crosses onto the map before the drag threshold.
        if !self.active() && ui.input(|i| i.pointer.any_pressed()) {
            self.hud_press = blocked || covered;
        }
        if blocked || covered || self.hud_press {
            self.hud_press &= ui.input(|i| i.pointer.any_down());
            if self.active() && !response.dragged() {
                self.cancel(book);
                ui.ctx().request_repaint();
            }
            return events;
        }
        // Bevy also reports the first finger as a primary button. Once a
        // second finger lands, swallow that synthetic drag through release.
        let touch = ui.input(|i| i.multi_touch());
        if self.pinching || touch.is_some() {
            if self.active() {
                self.cancel(book);
            }
            self.pinching = ui.input(|i| i.any_touches());
            if let Some(touch) = touch
                && response.is_pointer_button_down_on()
                && response.contains_pointer()
                && view.area.contains(touch.center_pos)
                && touch.zoom_delta.is_finite()
                && touch.zoom_delta > 0.
                && touch.zoom_delta != 1.
            {
                view.zoom(touch.zoom_delta, touch.center_pos);
                ui.ctx().request_repaint();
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
        // Let egui distinguish a right-button drag from a context click.
        // Panning keeps the armed tool and any unfinished link intact.
        let pan = response.drag_started_by(PointerButton::Middle)
            || response.drag_started_by(PointerButton::Secondary);
        if (pan || response.drag_started_by(PointerButton::Primary))
            && let Some(start) = origin.filter(|p| view.area.contains(*p))
        {
            self.last_click = None;
            let action = if hand || pan {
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
            let cursor = drag.update(&painter, view, book, end, inside);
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
        self.wheel = camera::scroll(ui, view, point, wheel);
        let hit = view.hit_for(book.page(), point, *tool == Tool::Connect);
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
            let activate = response.double_clicked() && self.last_click == hit && !additive;
            self.last_click = hit;
            match *tool {
                Tool::Place(kind) => {
                    let node = placement(view, book, kind, view.world(point), None);
                    events.push(match book.add(node) {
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
                        if let Some(connection) = self.pending.take() {
                            events.push(connection.commit(book, tool, target));
                        } else {
                            self.pending = Some(Connection::new(target, self.connector));
                            book.select(target.node, false);
                            events.push(Event::Selected);
                        }
                    } else {
                        self.pending = None;
                    }
                }
                Tool::Select => {
                    if let Some(id) = hit {
                        book.select(id, additive);
                        if activate && let Some(page) = book.page().node(id).and_then(|n| n.detail)
                        {
                            events.push(Event::Detail(page));
                        } else if activate && !book.page().locked(id) {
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
        if let Some(connection) = &mut self.pending {
            connection.preview(&painter, view, book, point, inside);
        } else if *tool == Tool::Connect
            && !hand
            && !view.flat
            && book.page().locked
            && let Some(node) = hit.and_then(|id| book.page().node(id))
        {
            view.draft_source(&painter, node, true);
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
        let hit = view.hit_for(book.page(), start, tool == Tool::Connect);
        if tool == Tool::Connect {
            book.writable()?;
            let connection = self.pending.take().or_else(|| {
                hit.and_then(|id| book.page().node(id))
                    .map(|n| Connection::new(Anchor::at(view, n, start), self.connector))
            });
            return Ok(connection.map(Action::Connect));
        }
        if tool != Tool::Select {
            return Ok(None);
        }
        if let Some(handle) = Handle::at(view, book, start, hit, edge) {
            return Ok(Some(match handle {
                Handle::Port(source) => Action::Connect(Connection::new(source, self.connector)),
                Handle::Corner(corner) => Action::Edit {
                    before: book.before(),
                    transform: Transform::Resize(corner),
                },
                Handle::Endpoint(e) => Action::Connect(Connection::rewire(book, e)?),
                Handle::Bend {
                    edge,
                    anchor,
                    waypoint,
                } => Action::Edit {
                    before: book.before(),
                    transform: Transform::Bend {
                        edge,
                        anchor,
                        waypoint,
                    },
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
            // A drag on an existing run adds a corner on that segment.
            // Dragging one of its visible handles moves only that corner.
            let edge = book.page().link(id).unwrap();
            let anchor = view.world(start);
            let waypoint = if edge.trace.via.is_empty() {
                None
            } else {
                if edge.trace.via.len() >= 256 {
                    return Err("This connector already has 256 waypoints.".into());
                }
                let route = view.path(book.page(), edge);
                let index = waypoint_slot(&route, &edge.trace.via, anchor);
                let e = book
                    .page_mut()
                    .links
                    .iter_mut()
                    .find(|e| e.id == id)
                    .unwrap();
                e.trace.via.insert(index, anchor.into());
                Some(index)
            };
            Transform::Bend {
                edge: id,
                anchor,
                waypoint,
            }
        };
        Ok(Some(Action::Edit { before, transform }))
    }
}

/// One authored span can produce several visible legs in orbit. Insert
/// after the last authored anchor, skipping all generated routing corners.
fn waypoint_slot(route: &[[f32; 2]], via: &[[f32; 2]], anchor: Pos2) -> usize {
    let mut slot = 0;
    let mut nearest = (f32::INFINITY, 0);
    for pair in route.windows(2) {
        while via.get(slot) == Some(&pair[0]) {
            slot += 1;
        }
        let q = Pos2::from(pair[0]);
        let dir = Pos2::from(pair[1]) - q;
        let t = ((anchor - q).dot(dir) / dir.length_sq().max(0.001)).clamp(0., 1.);
        let distance = anchor.distance_sq(q + dir * t);
        if distance < nearest.0 {
            nearest = (distance, slot);
        }
    }
    nearest.1
}

impl Drag {
    fn update(
        &mut self,
        p: &Painter,
        view: &mut View,
        book: &mut Book,
        end: Pos2,
        inside: bool,
    ) -> CursorIcon {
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
            Action::Connect(connection) => {
                connection.preview(p, view, book, end, inside);
                CursorIcon::Crosshair
            }
            Action::Edit { transform, .. } => match transform {
                Transform::Move(translation) => {
                    translation.apply(p, view, book, delta);
                    CursorIcon::Grabbing
                }
                Transform::Resize(corner) => corner.resize(view, book, delta),
                Transform::Bend {
                    edge,
                    anchor,
                    waypoint,
                } => {
                    let q = snap_drag(view, *anchor, delta);
                    if let Some(e) = book.page_mut().links.iter_mut().find(|e| e.id == *edge) {
                        if let Some(index) = *waypoint {
                            e.trace.via[index] = q.into();
                        } else {
                            e.bend = Some([q.x, q.y]);
                        }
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
                        let path = view.path(d, e);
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
            Action::Connect(connection) => {
                let target = Connection::target(view, book, end, inside)?;
                Some(connection.commit(book, tool, target))
            }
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
