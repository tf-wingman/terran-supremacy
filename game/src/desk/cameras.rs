//! Manual diagram views survive navigation, even when it was Emma or undo
//! that switched pages. Auto framing keeps room to draw on sparse pages.
mod destinations;
use super::*;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq)]
struct Pose(Pos2, f32);

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum SelectionMove {
    Toggle,
    Focus,
    Pan,
}

impl Pose {
    fn read(view: &View) -> Self {
        Self(view.center, view.scale)
    }

    fn apply(self, view: &mut View) {
        (view.center, view.scale) = (self.0, self.1);
    }
}

struct Flight {
    from: Pose,
    to: Pose,
    last: Pose,
    start: f64,
    duration: f64,
    route: Vec<Pos2>,
}

impl Flight {
    fn pose(&self, now: f64) -> Pose {
        let t = ((now - self.start) / self.duration).clamp(0., 1.) as f32;
        if t >= 1. {
            return self.to;
        }
        let t = t * t * (3. - 2. * t);
        let Pose(a, near) = self.from;
        let Pose(b, far) = self.to;
        let scale = near * (far / near).powf(t);
        // Interpolate apparent position on screen. Simple world-space
        // interpolation can first push a distant target farther off screen.
        let pan = if (far - near).abs() < 0.001 {
            t
        } else {
            (scale - near) / (far - near) * (far / scale)
        };
        let center = editor::canvas::along(&self.route, pan.clamp(0., 1.))
            .map_or_else(|| a.lerp(b, pan), |(q, _)| q);
        Pose(center, scale)
    }
}

#[derive(Default)]
pub(super) struct Cameras {
    page: Option<KeyId>,
    trail: Vec<KeyId>,
    returning_to: Option<KeyId>,
    manual: HashMap<KeyId, Pose>,
    automatic: Option<Pose>,
    refit: bool,
    pub explicit: bool,
    flight: Option<Flight>,
    focus: Option<(Pose, Pose)>,
    absorb_press: bool,
}

impl Cameras {
    fn go(&mut self, view: &mut View, target: Pose, now: f64, audio: &mut Audio) {
        self.automatic = None;
        let from = Pose::read(view);
        self.flight = None;
        if from == target || !view.motion || view.flat || now <= 0. {
            target.apply(view);
            return;
        }
        let octaves = (target.1 / from.1).log2().abs().min(3.);
        let travel = (target.0 - from.0) * from.1;
        if octaves > 0.2 || travel.length() > 100. {
            let pan = travel.x * 2. / view.area.width().max(1.);
            audio.cue_at(Cue::Flight, pan.clamp(-1., 1.));
        }
        self.flight = Some(Flight {
            from,
            to: target,
            last: from,
            start: now,
            duration: 0.315 + 0.04 * f64::from(octaves),
            route: Vec::new(),
        });
    }
}

// Use the spare width of a landscape viewport before sacrificing scale.
// The diamond's sloping edge keeps more room than a rectangular sidebar.
fn clear_radar(view: &mut View, diagram: &station::Diagram, s: f32) {
    let Some(radar) = panels::radar_rect(view.area, s) else {
        return;
    };
    let center = radar.center();
    let mut need = 0_f32;
    let mut room = view.area.width() * 0.12;
    for node in &diagram.nodes {
        let mut r = view.rect(node);
        r.max.y += 29. * s;
        room = room.min(r.left() - view.area.left() - 30. * s);
        let dy = (center.y - r.y_range().clamp(center.y)).abs();
        if dy < radar.height() * 0.5 + 15. * s {
            need = need.max(r.right() + 19. * s - radar.left() - dy);
        }
    }
    view.center.x += need.min(room.max(0.)) / view.scale;
}

/// A wide chart can fly over the construction bays. A tall chart gets
/// the full height beside them. Keep the log, radar and captain in reach
/// without reserving the entire perimeter or moving nodes in the model.
fn frame_detailed(view: &mut View, page: &station::Diagram, panels: &Panels) {
    let area = view.area;
    let s = panels.scale();
    let right = area.right() - 270. * s;
    let x = area.left() + 16. * s;
    let top = area.top() + 80. * s;
    let (log_w, log_h) = if panels.log_open(area, page) {
        (250., 258.)
    } else {
        (195., 131.)
    };
    let above = area.bottom() - (if panels.bays_open(area) { 192. } else { 81. }) * s;
    let candidates = [
        Rect::from_min_max(pos2(x, area.top() + log_h * s), pos2(right, above)),
        Rect::from_min_max(pos2(area.left() + log_w * s, top), pos2(right, above)),
        Rect::from_min_max(
            pos2(area.left() + 365. * s, top),
            pos2(right, area.bottom() - 56. * s),
        ),
    ];
    let mut bounds = Rect::NOTHING;
    for n in &page.nodes {
        let mut r = Rect::from_center_size(pos2(n.x, n.y), vec2(n.w, n.h));
        if n.kind.ship() && !matches!(n.kind, Kind::Table | Kind::Lifeline) {
            r.max.y += 40.;
        }
        bounds = bounds.union(r);
    }
    for e in &page.links {
        for q in view.path(page, e) {
            bounds.extend_with(q.into());
        }
    }
    if !bounds.is_positive() {
        return;
    }
    let Some((factor, center)) = candidates
        .into_iter()
        .filter(|r| r.is_positive())
        .map(|r| ((r.size() / bounds.size()).min_elem(), r.center()))
        .max_by(|a, b| a.0.total_cmp(&b.0))
    else {
        return;
    };
    view.scale = view.scale.min(factor).max(0.08);
    view.center = bounds.center() + (area.center() - center) / view.scale;
}

impl Desk {
    pub(super) fn flying(&self) -> bool {
        self.cameras.flight.is_some() || self.cameras.absorb_press
    }

    /// A zoom issued right after navigation belongs at the requested destination,
    /// even if the camera has yet to reach it.
    pub(super) fn settle_camera(&mut self) -> Result<(), &'static str> {
        if !self.view.area.is_positive() || self.gesture.active() {
            return Err("Wait for the diagram to be ready.");
        }
        self.frame_page(self.view.area);
        if let Some(flight) = self.cameras.flight.take() {
            flight.to.apply(&mut self.view);
        }
        self.cameras.automatic = None;
        self.cameras.focus = None;
        Ok(())
    }

    /// Follow a remote endpoint at the pilot's current zoom. Browsing a
    /// long bridge often puts the camera midway along it. Join the closest
    /// segment from here so the flight never rewinds to the source first.
    pub(super) fn fly_bridge(&mut self, destination: KeyId, point: Pos2) {
        let page = self.book.page();
        let Some(edge) = self.book.single().and_then(|id| page.link(id)) else {
            return;
        };
        let mut route: Vec<Pos2> = self
            .view
            .path(page, edge)
            .into_iter()
            .map(Pos2::from)
            .collect();
        if edge.from == destination {
            route.reverse();
        }
        let here = self.view.center;
        let nearest = route
            .windows(2)
            .enumerate()
            .map(|(i, pair)| {
                let delta = pair[1] - pair[0];
                let t = ((here - pair[0]).dot(delta) / delta.length_sq().max(0.001)).clamp(0., 1.);
                let join = pair[0] + delta * t;
                (i, join, here.distance_sq(join))
            })
            .min_by(|a, b| a.2.total_cmp(&b.2));
        self.book.select(destination, false);
        self.cameras.focus = None;
        let goal = Pose(point, self.view.scale);
        self.cameras
            .go(&mut self.view, goal, self.time, &mut self.audio);
        if let Some(f) = &mut self.cameras.flight {
            if let Some((i, join, _)) = nearest {
                f.route.extend([here, join]);
                f.route.extend_from_slice(&route[i + 1..]);
                f.route.push(point);
            }
            f.duration = 0.24;
        }
    }

    pub(super) fn focus_flight(&mut self) {
        if let Err(message) = self.frame_selection(SelectionMove::Toggle) {
            self.show_notice(message);
        }
    }

    /// Focus includes the actual route and its endpoints for selected links.
    /// Only the manual shortcut toggles back. Repeated voice requests always
    /// land on the same selection.
    pub(super) fn frame_selection(&mut self, action: SelectionMove) -> Result<(), &'static str> {
        let area = self.view.area;
        if !area.is_positive() || self.gesture.active() {
            return Err("Wait for the diagram to be ready.");
        }
        let page = self.book.page();
        let mut ids: HashSet<_> = self.book.selection.iter().copied().collect();
        let mut bounds = Rect::NOTHING;
        for e in &page.links {
            if ids.contains(&e.id) {
                ids.extend([e.from, e.to]);
                for q in self.view.path(page, e) {
                    bounds.extend_with(q.into());
                }
            }
        }
        for n in &page.nodes {
            if ids.contains(&n.id) {
                bounds = bounds.union(Rect::from_center_size(pos2(n.x, n.y), vec2(n.w, n.h)));
            }
        }
        if !bounds.is_positive() {
            return Err("Select a ship or link to focus.");
        }
        // Emma may switch pages and move the camera in one input frame.
        if self.cameras.page != Some(page.id) || self.cameras.explicit {
            self.frame_page(area);
        }
        let room = if ids.len() == 1 { 0.48 } else { 0.68 };
        let scale = if action == SelectionMove::Pan {
            self.view.scale
        } else {
            (area.size() * room / bounds.size())
                .min_elem()
                .clamp(0.08, 3.8)
        };
        let target = Pose(bounds.center(), scale);
        let here = Pose::read(&self.view);
        let camera = &mut self.cameras;
        if camera.flight.as_ref().is_some_and(|f| f.to == target)
            || action != SelectionMove::Toggle && here == target && camera.flight.is_none()
        {
            return Ok(());
        }
        let next = if action == SelectionMove::Pan {
            camera.focus = None;
            target
        } else if action == SelectionMove::Toggle
            && let Some((last, home)) = camera.focus.take()
            && last == target
            && here == target
        {
            home
        } else {
            camera.focus = Some((target, here));
            target
        };
        camera.go(&mut self.view, next, self.time, &mut self.audio);
        Ok(())
    }

    /// Called once per input frame before drawing. The first press stops
    /// movement without placing a pending tool on a passing ship.
    pub(super) fn flight_controls(&mut self, ctx: &Context) {
        let (pressed, interrupt, delta) = ctx.input(|i| {
            let pressed = i.pointer.any_pressed();
            let interrupt = pressed
                || i.pointer.any_down()
                || !i.focused
                || i.raw_scroll_delta != Vec2::ZERO
                || i.events.iter().any(|e| matches!(e, Event::Zoom(_)));
            let drive = |k| matches!(k, Key::W | Key::A | Key::S | Key::D);
            let key = |k| if i.key_down(k) { 1. } else { 0. };
            let delta = if !interrupt && !i.modifiers.any() && i.keys_down.iter().all(|&k| drive(k))
            {
                vec2(key(Key::D) - key(Key::A), key(Key::S) - key(Key::W)).normalized()
                    * (i.stable_dt.min(0.05) * 660.)
            } else {
                Vec2::ZERO
            };
            (pressed, interrupt, delta)
        });
        let camera = &mut self.cameras;
        camera.absorb_press = pressed && camera.flight.is_some();
        if interrupt || self.gesture.active() {
            camera.flight = None;
            return;
        }
        if delta != Vec2::ZERO
            && !ctx.wants_keyboard_input()
            && self.menu.is_none()
            && self.dialog.is_none()
            && !self.wheel.open()
            && self.view.area.is_positive()
        {
            camera.flight = None;
            self.view.center += delta / self.view.scale;
            ctx.request_repaint();
        }
        if camera.flight.is_some() || camera.explicit {
            ctx.request_repaint();
        }
    }

    pub(super) fn reveal(&mut self, r: Rect) {
        if !self.view.area.contains_rect(r) {
            // Respect a manual zoom. Shift the camera only if the object
            // would otherwise be entirely outside the viewport.
            if self.cameras.automatic == Some(Pose(self.view.center, self.view.scale)) {
                self.cameras.refit = true;
            } else if !self.view.area.intersects(r) {
                self.view.center = self.view.world(r.center());
            }
        }
    }

    pub(super) fn previous_page(&self) -> Option<&station::Diagram> {
        self.cameras.trail.iter().rev().find_map(|&id| {
            self.book
                .data
                .diagram(id)
                .map(|(_, d)| d)
                .filter(|d| d.id != self.book.page().id)
        })
    }

    pub(super) fn return_to_previous(&mut self) -> Result<(), String> {
        let id = self.previous_page().ok_or("No previous diagram.")?.id;
        self.cameras.returning_to = Some(id);
        self.open(id);
        Ok(())
    }

    pub(super) fn frame_page(&mut self, area: Rect) {
        let s = self.panels.scale();
        let page = self.book.page();
        let camera = &mut self.cameras;
        let mut pose = Pose::read(&self.view);
        let switched = camera.page != Some(page.id);
        let returning = camera.returning_to.take() == Some(page.id);
        let resized = area.size() != self.view.area.size();
        self.view.area = area;
        // Radar, controller and wheel movements take precedence over a glide.
        if let Some(f) = camera.flight.as_mut() {
            if pose != f.last || self.gesture.active() {
                camera.flight = None;
            } else {
                pose = if switched || self.view.flat || !self.view.motion {
                    f.to
                } else {
                    f.pose(self.time)
                };
                pose.apply(&mut self.view);
                f.last = pose;
                if pose == f.to {
                    camera.flight = None;
                }
            }
        }
        if camera.automatic != Some(pose) {
            camera.automatic = None;
        }
        if switched {
            camera.focus = None;
            if let Some(previous) = camera.page.replace(page.id) {
                // Record all navigation, including the controller and voice tools.
                camera
                    .trail
                    .retain(|&id| self.book.data.diagram(id).is_some());
                // Following a reciprocal link is still forward navigation.
                // Only the explicit Back action consumes a history entry.
                if returning {
                    if let Some(i) = camera.trail.iter().rposition(|&id| id == page.id) {
                        camera.trail.truncate(i);
                    }
                } else if self.book.data.diagram(previous).is_some() {
                    if camera.trail.len() == 64 {
                        camera.trail.remove(0);
                    }
                    camera.trail.push(previous);
                }
                if camera.automatic.is_none() {
                    camera.manual.insert(previous, pose);
                }
            }
            if let Some(Pose(center, scale)) = camera.manual.remove(&page.id) {
                self.view.scale = scale;
                self.view.center = center;
                camera.automatic = None;
            } else {
                camera.refit = true;
            }
        } else if resized && camera.automatic.is_some() {
            camera.refit = true;
        }
        // Never change the projection underneath a live drag.
        if !switched && self.gesture.active() {
            return;
        }
        if camera.refit || camera.explicit {
            // The map always occupies the window. Frame the ships a little
            // inside the controls, then restore that full camera projection.
            let pad = vec2(
                (area.width() * 0.05).min(84. * s),
                (area.height() * 0.072).min(76. * s),
            );
            self.view.area = area.shrink2(pad);
            self.view.fit(page);
            self.view.area = area;
            if !camera.explicit {
                self.view.scale = self.view.scale.min(1.25);
            }
            if !self.panels.quiet {
                if Panels::detailed(page) && area.width() >= 800. && area.height() >= 490. {
                    frame_detailed(&mut self.view, page, &self.panels);
                } else {
                    clear_radar(&mut self.view, page, s);
                }
            }
            let target = Pose::read(&self.view);
            camera.focus = None;
            if camera.explicit && !switched {
                pose.apply(&mut self.view);
                camera.go(&mut self.view, target, self.time, &mut self.audio);
            } else {
                camera.flight = None;
                camera.automatic = (!camera.explicit).then_some(target);
            }
            camera.explicit = false;
            camera.refit = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selection_approaches_screen_center_without_overshoot_then_returns() {
        let mut d = Desk::default();
        let area = rect(0., 0., 1280., 720.);
        d.time = 1.;
        d.frame_page(area);
        assert!(!d.flying());
        d.view.scale = 0.22;
        d.view.center = pos2(2180., -600.);
        let home = Pose::read(&d.view);
        let node = &d.book.page().nodes[2];
        let destination = pos2(node.x, node.y);
        let mut last = d.view.at(destination).distance(area.center());
        d.focus_flight();
        for frame in 1..=30 {
            d.time = 1. + f64::from(frame) / 60.;
            d.frame_page(area);
            let pose = Pose::read(&d.view);
            d.frame_page(area);
            assert_eq!(pose, Pose::read(&d.view));
            let error = d.view.at(destination).distance(area.center());
            assert!(error <= last + 0.001);
            last = error;
            if frame == 10 {
                assert!(d.flying() && d.view.scale > home.1);
            }
        }
        assert!(!d.flying());
        assert_eq!(d.view.center, destination);
        assert!(d.view.scale > 3.);
        d.focus_flight();
        d.time += 0.45;
        d.frame_page(area);
        assert_eq!(Pose::read(&d.view), home);
    }

    #[test]
    fn fit_interpolates_once_and_manual_changes_win_immediately() {
        let mut d = Desk::default();
        let area = rect(0., 0., 1280., 720.);
        d.time = 1.;
        d.frame_page(area);
        d.view.scale = 3.8;
        d.act(Act::Fit);
        d.frame_page(area);
        assert!(d.flying());
        d.time += 0.18;
        d.frame_page(area);
        assert!((1.0..3.8).contains(&d.view.scale));
        d.view.center += vec2(40., -62.);
        let manual = Pose::read(&d.view);
        d.time += 0.3;
        d.frame_page(area);
        assert!(!d.flying());
        assert_eq!(manual, Pose::read(&d.view));
        for flat in [true, false] {
            d.view.flat = flat;
            d.view.motion = flat;
            d.focus_flight();
            assert!(!d.flying());
            d.act(Act::Fit);
            d.frame_page(area);
            assert!(!d.flying());
            assert!(d.view.scale < 1.5);
        }
    }

    #[test]
    fn wasd_respects_chords_editing_and_menus_and_interruption_masks_the_press() {
        let mut d = Desk::default();
        let area = rect(0., 0., 1280., 720.);
        d.time = 1.;
        d.frame_page(area);
        let home = d.view.center;
        let key = |modifiers| Event::Key {
            key: Key::D,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        };
        let input = |d: &mut Desk, event, modifiers, editing| {
            let _ = Context::default().run(
                RawInput {
                    screen_rect: Some(area),
                    modifiers,
                    events: vec![event],
                    ..Default::default()
                },
                |ctx| {
                    if editing {
                        ctx.memory_mut(|m| m.request_focus(Id::new("note")));
                    }
                    d.flight_controls(ctx);
                },
            );
        };
        input(&mut d, key(Modifiers::COMMAND), Modifiers::COMMAND, false);
        d.menu = Some((Menu::File, area.center()));
        input(&mut d, key(Modifiers::NONE), Modifiers::NONE, false);
        d.menu = None;
        input(&mut d, key(Modifiers::NONE), Modifiers::NONE, true);
        assert_eq!(home, d.view.center);
        input(&mut d, key(Modifiers::NONE), Modifiers::NONE, false);
        assert!(d.view.center.x > home.x && d.view.center.y == home.y);
        d.focus_flight();
        input(&mut d, Event::Zoom(1.2), Modifiers::NONE, false);
        assert!(!d.flying());
        d.focus_flight();
        input(
            &mut d,
            Event::PointerButton {
                pos: area.center(),
                button: PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            },
            Modifiers::NONE,
            false,
        );
        assert!(d.flying() && d.cameras.flight.is_none());
        input(
            &mut d,
            Event::PointerMoved(area.center()),
            Modifiers::NONE,
            false,
        );
        assert!(!d.flying());
    }

    #[test]
    fn tables_and_timelines_clear_both_left_bays_and_the_starboard_hud() {
        let mut desk = Desk::default();
        let page = desk.book.page_mut();
        page.nodes.clear();
        page.links.clear();
        for (x, y) in [(-500., -300.), (500., 300.), (-500., 300.), (500., -300.)] {
            page.nodes.push(Node::new(Kind::Table, x, y));
        }
        for (w, h) in [(1600., 960.), (1280., 720.), (1152., 900.)] {
            desk.panels.width = w;
            desk.frame_page(rect(0., 0., w, h));
            let s = desk.panels.scale();
            for node in &desk.book.page().nodes {
                let r = desk.view.rect(node);
                assert!(r.right() <= w - 267. * s);
                assert!(!r.intersects(rect(0., 0., 189. * s, 125. * s)));
                assert!(!r.intersects(rect(0., h - 185. * s, 356. * s, 185. * s)));
            }
        }
    }

    #[test]
    fn starter_hulls_and_their_tags_clear_the_radar() {
        let mut d = Desk::default();
        for (w, h) in [(1280., 720.), (1520., 872.), (1707., 960.)] {
            let screen = rect(0., 0., w, h);
            d.panels.width = w;
            let scale = d.panels.scale();
            d.frame_page(screen);
            assert_eq!(screen, d.view.area);
            let radar = panels::radar_rect(screen, scale).unwrap();
            for n in &d.book.page().nodes {
                let mut r = d.view.rect(n);
                r.max.y += 29. * scale;
                let gap = (radar.center() - r.clamp(radar.center())).abs();
                assert!(
                    gap.x + gap.y > radar.width() * 0.5 + 6.,
                    "{} at {w}",
                    n.label
                );
            }
        }
    }

    #[test]
    fn user_view_survives_tab_switch_resize_and_remote_edits() {
        let mut d = Desk::default();
        let area = rect(0., 0., 1000., 650.);
        let small = rect(0., 0., 650., 550.);
        d.frame_page(area);
        d.view.center = pos2(150., -80.);
        d.view.scale = 1.73;
        let here = d.book.page().id;
        d.book.adjacent(1);
        d.frame_page(area);
        d.view.center = Pos2::ZERO;
        d.view.scale = 0.4;
        d.open(here);
        d.frame_page(small);
        d.frame_page(area);
        assert_eq!(d.view.center, pos2(150., -80.));
        assert_eq!(d.view.scale, 1.73);
        d.book.adjacent(1);
        d.frame_page(area);
        assert_eq!(d.view.scale, 0.4);
    }

    #[test]
    fn following_a_link_to_the_previous_station_does_not_consume_history() {
        let mut d = Desk::default();
        let screen = rect(0., 0., 1280., 720.);
        d.frame_page(screen);
        let here = d.book.page().id;
        let mut detail = station::Diagram::new("Second");
        let there = detail.id;
        let mut reciprocal = Node::new(Kind::Server, 0., 0.);
        reciprocal.detail = Some(here);
        let node = reciprocal.id;
        detail.nodes.push(reciprocal);
        d.book.add_page(detail, None).unwrap();
        d.frame_page(screen);
        d.book.selection = vec![node];
        d.execute(Act::Detail).unwrap();
        d.frame_page(screen);
        assert_eq!(d.book.page().id, here);
        for id in [there, here] {
            d.execute(Act::Previous).unwrap();
            d.frame_page(screen);
            assert_eq!(d.book.page().id, id);
        }
        assert!(d.previous_page().is_none());
    }

    #[test]
    fn back_retraces_multiple_stations_without_entering_edit_history() {
        let mut d = Desk::default();
        let screen = rect(0., 0., 1280., 720.);
        d.frame_page(screen);
        let master = d.book.page().id;
        d.view.center = pos2(72., 328.);
        for title in ["Flow", "Data"] {
            d.book.add_page(station::Diagram::new(title), None).unwrap();
            d.frame_page(screen);
        }
        let initial = d.book.data.clone();
        assert_eq!(d.previous_page().unwrap().name, "Flow");
        d.act(Act::Previous);
        d.frame_page(screen);
        assert_eq!(d.book.page().name, "Flow");
        d.act(Act::Previous);
        d.frame_page(screen);
        assert_eq!(d.book.page().id, master);
        assert_eq!(d.view.center, pos2(72., 328.));
        assert!(d.previous_page().is_none());
        assert_eq!(d.book.data, initial);
    }

    #[test]
    fn explicit_fit_can_zoom_closer_than_initial_framing() {
        let mut d = Desk::default();
        let area = rect(0., 0., 1040., 690.);
        d.book
            .add_page(station::Diagram::new("Detail"), None)
            .unwrap();
        d.book.add(Node::new(Kind::Server, 0., 0.)).unwrap();
        d.frame_page(area);
        assert_eq!(d.view.scale, 1.25);
        d.act(Act::Fit);
        d.frame_page(area);
        assert!(d.view.scale > 1.25);
    }
}
