//! A preview is a proposal on one station. Network saves, Emma, undo and
//! the real diagram only ever see a complete, confirmed edit.
use super::*;
use crate::controller::haptics::Pulse;
use station::{Link, LinkKind};

mod berth;

const CELL: f32 = 16.;

pub(super) struct Order {
    page: KeyId,
    revision: u64,
    by_pad: bool,
    warning: Option<String>,
    scene: Option<Diagram>,
    pub(super) task: Task,
}

pub(super) enum Task {
    Grid {
        ship: Node,
        origin: Option<Pos2>,
        step: f32,
        bridge: Option<Box<Link>>,
    },
    // A nil source means the next confirmation pins the first endpoint.
    Link(Link),
}

/// The snap grid reserves ship footprints. Frames, notes and other free
/// drawings can be layered. Existing overlaps remain reversible on imports.
pub(super) fn occupied(page: &Diagram, ship: &Node) -> bool {
    let overlaps = |a: &Node, b: &Node| {
        (a.x - b.x).abs() * 2. < a.w + b.w && (a.y - b.y).abs() * 2. < a.h + b.h
    };
    let old = page.node(ship.id);
    ship.kind.ship()
        && page.nodes.iter().any(|n| {
            n.kind.ship()
                && n.id != ship.id
                && overlaps(n, ship)
                && !old.is_some_and(|before| overlaps(n, before))
        })
}

impl Order {
    /// Keep one working copy per grid order. Reproject only on input, and
    /// always translate loops from their authored points to avoid drift.
    fn sync_grid(&mut self, page: &Diagram) {
        let Task::Grid { ship, origin, .. } = &self.task else {
            return;
        };
        let scene = self.scene.get_or_insert_with(|| {
            let mut scene = page.clone();
            if origin.is_none() {
                scene.nodes.push(ship.clone());
            }
            scene
        });
        if let Some(node) = scene.nodes.iter_mut().find(|n| n.id == ship.id) {
            (node.x, node.y) = (ship.x, ship.y);
        }
        let Some(origin) = origin else {
            return;
        };
        let delta = pos2(ship.x, ship.y) - *origin;
        for (edge, authored) in scene.links.iter_mut().zip(&page.links) {
            if !edge.locked && edge.from == ship.id && edge.to == ship.id {
                edge.clone_from(authored);
                edge.translate(delta.x, delta.y);
            }
        }
    }
}

impl Helm {
    pub(in crate::desk) fn moving_preview(&self) -> Option<&Diagram> {
        let order = self.order.as_ref()?;
        match order.task {
            Task::Grid {
                origin: Some(_), ..
            } => order.scene.as_ref(),
            _ => None,
        }
    }
}

impl Task {
    fn has_draft_notes(&self) -> bool {
        match self {
            Self::Grid {
                ship, origin: None, ..
            } => !ship.note.is_empty(),
            Self::Link(edge) => !edge.note.is_empty(),
            _ => false,
        }
    }

    pub(super) fn point(&self, page: &Diagram) -> Option<Pos2> {
        match self {
            Self::Grid { ship, .. } => Some(pos2(ship.x, ship.y)),
            Self::Link(edge) => page.node(edge.to).map(charts::contact),
        }
    }

    /// The selection is the source for a new branch only when explicitly
    /// armed. A move, text annotation or frame never adds a bridge.
    pub(super) fn source(&self, book: &Book) -> Option<KeyId> {
        let Self::Grid {
            ship, origin: None, ..
        } = self
        else {
            return None;
        };
        let attachable = |k: Kind| !k.backdrop() && !matches!(k, Kind::Note | Kind::Text);
        let from = book.page().node(book.single()?)?;
        (attachable(ship.kind) && attachable(from.kind) && !book.page().locked(from.id))
            .then_some(from.id)
    }

    fn step(&mut self, page: &Diagram, direction: Vec2) {
        match self {
            Self::Grid {
                ship, step, origin, ..
            } => {
                // Preserve the untouched coordinate on imported off-grid ships.
                let axis = |x: f32, d: f32, i: usize| {
                    if d == 0. {
                        x
                    } else {
                        let next = ((x / CELL).round() * CELL + d.signum() * *step)
                            .clamp(-1_000_000., 1_000_000.);
                        // Returning to the starting cell also restores the
                        // sub-cell offset of an imported or free-placed ship.
                        origin
                            .filter(|pos| (pos[i] / CELL).round() * CELL == next)
                            .map_or(next, |pos| pos[i])
                    }
                };
                ship.x = axis(ship.x, direction.x, 0);
                ship.y = axis(ship.y, direction.y, 1);
            }
            Self::Link(e) => {
                if let Some(node) = page.node(e.to)
                    && let Some(next) = neighbor(page, charts::contact(node), direction)
                {
                    e.to = next;
                }
            }
        }
    }

    fn turn(&mut self, page: &Diagram, delta: i32) {
        match self {
            Self::Grid { step, .. } => *step = if delta < 0 { CELL } else { CELL * 4. },
            Self::Link(edge) => {
                let ids = page
                    .nodes
                    .iter()
                    .filter(|n| !n.kind.backdrop() && n.id != edge.from)
                    .map(|n| n.id);
                if let Some(id) = cycle(ids, Some(edge.to), delta) {
                    edge.to = id;
                }
            }
        }
    }

    fn commit(&mut self, book: &mut Book) -> Result<Option<Cue>, String> {
        book.writable()?;
        if let Self::Grid { ship, .. } = self
            && occupied(book.page(), ship)
        {
            return Err("Berth occupied. Choose a clear grid cell.".into());
        }
        match self {
            Self::Grid {
                ship,
                origin: Some(before),
                ..
            } => {
                if book.single() != Some(ship.id)
                    || book.page().locked(ship.id)
                    || !book
                        .page()
                        .node(ship.id)
                        .is_some_and(|n| pos2(n.x, n.y) == *before)
                {
                    return Err("Ship changed. Select it again to move.".into());
                }
                book.edit(|b| b.move_selection(ship.x - before.x, ship.y - before.y))?;
                Ok(Some(Cue::Servo))
            }
            Self::Grid {
                ship,
                bridge: Some(edge),
                ..
            } => {
                if book.single() != Some(edge.from)
                    || book.page().locked(edge.from)
                    || book.page().node(edge.from).is_none()
                {
                    return Err("Source changed. Select the ship again.".into());
                }
                book.edit(|b| {
                    b.page_mut().nodes.push(ship.clone());
                    b.page_mut().links.push(edge.as_ref().clone());
                    b.selection = vec![ship.id];
                })?;
                Ok(Some(Cue::Deploy))
            }
            Self::Grid { ship, .. } => {
                book.add(ship.clone())?;
                Ok(Some(Cue::Deploy))
            }
            Self::Link(e) if e.from.is_nil() => {
                e.from = e.to;
                Ok(None)
            }
            Self::Link(e) => {
                if e.to == e.from {
                    return Err("Choose a different destination.".into());
                }
                book.connect(e.clone())?;
                Ok(Some(Cue::Connect))
            }
        }
    }
}

impl Desk {
    pub(in crate::desk) fn positioning(&self) -> bool {
        self.helm
            .order
            .as_ref()
            .is_some_and(|o| matches!(o.task, Task::Grid { .. }))
    }

    pub(in crate::desk) fn ordering(&self) -> bool {
        self.helm.order.is_some()
    }

    fn begin_order(&mut self, task: Task) {
        if let Err(message) = self.book.writable() {
            self.show_notice(message);
            return;
        }
        self.gesture.cancel(&mut self.book);
        self.tool = Tool::Select;
        self.panels.close();
        if let Some(point) = task.point(self.book.page()) {
            self.keep_in_view(point);
        }
        let mut order = Order {
            page: self.book.page().id,
            revision: self.book.serial,
            by_pad: self.pad_snap,
            warning: None,
            scene: None,
            task,
        };
        order.sync_grid(self.book.page());
        self.helm.order = Some(order);
    }

    pub(in crate::desk) fn start_move(&mut self) {
        let Some(ship) = self.book.single().and_then(|id| self.book.page().node(id)) else {
            self.show_notice("Select one ship to move.");
            return;
        };
        if ship.locked {
            self.show_notice("Unlock this ship to move it.");
            return;
        }
        self.begin_order(Task::Grid {
            ship: ship.clone(),
            origin: Some(pos2(ship.x, ship.y)),
            step: CELL * 2.,
            bridge: None,
        });
    }

    pub(in crate::desk) fn start_order(&mut self, tool: Tool, kind: LinkKind) {
        match tool {
            Tool::Place(k) => {
                let mut ship = berth::initial(self, k);
                if k == Kind::Note {
                    ship.color = 3;
                }
                self.begin_order(Task::Grid {
                    ship,
                    origin: None,
                    step: CELL * 2.,
                    bridge: None,
                });
            }
            Tool::Connect => {
                let page = self.book.page();
                let from = self
                    .book
                    .single()
                    .filter(|&id| page.node(id).is_some_and(|n| !n.kind.backdrop()));
                let Some(to) = from
                    .or_else(|| nearest(page, self.view.center, None))
                    .filter(|&id| page.nodes.iter().any(|n| !n.kind.backdrop() && n.id != id))
                else {
                    self.show_notice("Deploy two ships before linking them.");
                    return;
                };
                let mut edge = Link::new(from.unwrap_or_default(), to);
                edge.set_kind(kind);
                self.begin_order(Task::Link(edge));
            }
            _ => self.act(Act::Tool(tool)),
        }
    }

    /// A new item already owns its final ID. Late speech can still reach
    /// that item after deployment and can never spill into the next order.
    pub(in crate::desk) fn draft_subject(&self) -> Option<(KeyId, &'static str)> {
        match &self.helm.order.as_ref()?.task {
            Task::Grid {
                ship, origin: None, ..
            } => Some((ship.id, ship.kind.name())),
            Task::Link(edge) => Some((edge.id, edge.kind.name())),
            _ => None,
        }
    }

    pub(in crate::desk) fn draft_notes(&mut self, id: KeyId) -> Option<&mut String> {
        let order = self.helm.order.as_mut()?;
        if order.page != self.book.page().id || order.revision != self.book.serial {
            return None;
        }
        match &mut order.task {
            Task::Grid {
                ship, origin: None, ..
            } if ship.id == id => Some(&mut ship.note),
            Task::Link(edge) if edge.id == id => Some(&mut edge.note),
            _ => None,
        }
    }

    /// Property dictation is an independent text edit. Rebase just that
    /// known edit so the current preview survives and undo keeps both steps.
    /// An intervening lock or layout change still invalidates the order.
    pub(in crate::desk) fn property_dictated(&mut self, before: u64) {
        let Some(order) = &mut self.helm.order else {
            return;
        };
        let page = self.book.page();
        if order.page != page.id || order.revision != before {
            return;
        }
        if let Task::Grid {
            ship,
            origin: Some(_),
            ..
        } = &mut order.task
            && let Some(n) = page.node(ship.id)
        {
            ship.label.clone_from(&n.label);
            ship.note.clone_from(&n.note);
            ship.stack.clone_from(&n.stack);
        }
        order.revision = self.book.serial;
        order.scene = None;
        order.sync_grid(page);
    }

    pub(in crate::desk) fn check_order(&mut self, ctx: &Context, pad: &Pad) {
        if self.helm.order.as_ref().is_some_and(|o| {
            self.book.page().id != o.page
                || self.book.serial != o.revision
                || self.menu.is_some()
                || self.dialog.is_some()
                || self.wheel.open()
                || self.tool != Tool::Select
                || !ctx.input(|i| i.focused)
                || o.by_pad && !pad.connected
        }) {
            self.helm.order = None;
        }
    }

    pub(in crate::desk) fn order_command(&mut self, action: PadAction) -> bool {
        let Some(order) = &mut self.helm.order else {
            return false;
        };
        // Only retire feedback from this order, leaving host notices intact.
        if !matches!(
            action,
            PadAction::Zoom(_) | PadAction::Pan(..) | PadAction::Dictate | PadAction::Emma
        ) && order.warning.take().as_ref() == Some(&self.notice)
        {
            self.until = 0.;
        }
        if action == PadAction::Orders(false)
            && let Some(from) = order.task.source(&self.book)
            && let Task::Grid { ship, bridge, .. } = &mut order.task
        {
            *bridge = bridge.is_none().then(|| Box::new(Link::new(from, ship.id)));
            self.audio.cue(if bridge.is_some() {
                Cue::Dock
            } else {
                Cue::Cancel
            });
            return true;
        }
        match action {
            PadAction::Step(direction) => order.task.step(self.book.page(), direction),
            PadAction::Previous | PadAction::Next => {
                order.task.turn(
                    self.book.page(),
                    if action == PadAction::Next { 1 } else { -1 },
                );
            }
            PadAction::Back | PadAction::Pointer(_) | PadAction::Help | PadAction::Orders(_) => {
                let has_notes = order.task.has_draft_notes();
                self.helm.order = None;
                if has_notes {
                    self.show_notice("Preview canceled. Transcript saved in Emma.");
                }
                self.audio.cue(Cue::Cancel);
                return action == PadAction::Back;
            }
            PadAction::Activate => {
                // Panning and zoom are available during construction. If the
                // preview has left the playfield, reveal it before allowing
                // the next press to change the station.
                if let Some(at) = order.task.point(self.book.page())
                    && self.view.area.is_positive()
                    && (!self.view.area.contains(self.view.at(at))
                        || self.panels.blocks(self.view.at(at)))
                {
                    self.keep_in_view(at);
                    self.audio.cue(Cue::Dock);
                    return true;
                }
                match order.task.commit(&mut self.book) {
                    Ok(Some(cue)) => {
                        if self.pad_snap {
                            self.haptics.queue(match cue {
                                Cue::Connect => Pulse::Connect,
                                Cue::Deploy => Pulse::Deploy,
                                _ => Pulse::Move,
                            });
                        }
                        let with_notes = order.task.has_draft_notes();
                        self.helm.order = None;
                        if with_notes {
                            self.show_notice("Deployed with notes.");
                        }
                        self.audio.cue(cue);
                    }
                    Ok(None) => self.audio.cue(Cue::Dock),
                    Err(e) => {
                        order.warning = Some(e.clone());
                        if self.pad_snap {
                            self.haptics.queue(Pulse::Blocked);
                        }
                        self.audio.cue(Cue::Cancel);
                        self.show_notice(e);
                    }
                }
                return true;
            }
            _ => return false,
        }
        order.sync_grid(self.book.page());
        if let Some(at) = order.task.point(self.book.page()) {
            self.keep_in_view(at);
        }
        self.audio.cue(Cue::Step);
        true
    }

    pub(in crate::desk) fn order_keys(&mut self, ctx: &Context) -> bool {
        if !self.ordering() {
            if keys::tapped(ctx, Key::G) {
                self.start_move();
                return true;
            }
            if keys::tapped(ctx, Key::C) && self.book.single().is_some() {
                self.start_order(Tool::Connect, LinkKind::Bridge);
                return true;
            }
            return false;
        }
        let action = if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            Some(PadAction::Back)
        } else if keys::tapped(ctx, Key::Enter) {
            Some(PadAction::Activate)
        } else if keys::tapped(ctx, Key::Space)
            && self
                .helm
                .order
                .as_ref()
                .and_then(|o| o.task.source(&self.book))
                .is_some()
        {
            Some(PadAction::Orders(false))
        } else if keys::tapped(ctx, Key::OpenBracket) {
            Some(PadAction::Previous)
        } else if keys::tapped(ctx, Key::CloseBracket) {
            Some(PadAction::Next)
        } else {
            let delta = ctx.input(|i| {
                let step = |k| i.key_pressed(k) as i32 as f32;
                vec2(
                    step(Key::ArrowRight) - step(Key::ArrowLeft),
                    step(Key::ArrowDown) - step(Key::ArrowUp),
                )
            });
            (delta != Vec2::ZERO).then_some(PadAction::Step(delta))
        };
        if let Some(action) = action {
            self.order_command(action);
        }
        true
    }
}

impl Desk {
    pub(in crate::desk) fn order_mouse(&mut self, ctx: &Context, blocked: bool) {
        let Some(order) = &mut self.helm.order else {
            return;
        };
        if ctx.input(|i| i.pointer.secondary_pressed()) {
            self.order_command(PadAction::Back);
            return;
        }
        if blocked || self.pad_snap {
            return;
        }
        let (moved, clicked, point) = ctx.input(|i| {
            (
                // The first physical sample after the controller hid the
                // pointer has zero delta, but must still preview this cell.
                i.events.iter().any(|e| matches!(e, Event::PointerMoved(_))),
                i.pointer.primary_clicked(),
                i.pointer.interact_pos(),
            )
        });
        let Some(p) = point.filter(|p| (moved || clicked) && self.view.area.contains(*p)) else {
            return;
        };
        match &mut order.task {
            Task::Grid { ship, .. } => {
                let q = editor::gesture::snap(&self.view, self.view.world(p));
                (ship.x, ship.y) = (q.x, q.y);
            }
            Task::Link(edge) => {
                let Some(id) = self
                    .view
                    .hit(self.book.page(), p)
                    .filter(|&id| self.book.page().node(id).is_some())
                else {
                    return;
                };
                edge.to = id;
            }
        }
        order.sync_grid(self.book.page());
        if clicked {
            self.order_command(PadAction::Activate);
        }
    }

    pub(in crate::desk) fn draw_order(&self, p: &Painter) {
        let Some(order) = &self.helm.order else {
            return;
        };
        let page = self.book.page();
        match &order.task {
            Task::Grid {
                ship,
                origin,
                step,
                bridge,
            } => {
                let r = self.view.rect(ship);
                let blocked = occupied(page, ship);
                let color = if blocked { RED } else { MINT };
                if let (Some(edge), Some(scene)) = (bridge, &order.scene) {
                    let path = self.view.route(scene, edge);
                    if self.view.flat || blocked {
                        p.add(Shape::line(path, Stroke::new(2.0_f32, color)));
                    } else {
                        self.view.draft_link(p, &path, edge, Some(ship), false);
                    }
                }
                let spacing = (*step * self.view.scale).max(4.);
                let center = r.center();
                for x in -6..=6 {
                    for y in -6..=6 {
                        let v = vec2(x as f32, y as f32);
                        let q = center + v * spacing;
                        let power = (1. - v.length() / 7.).max(0.);
                        if !r.contains(q) && power > 0. {
                            let ink = if blocked { RED } else { skin::ICE }.gamma_multiply(power);
                            line(p, q - vec2(2., 0.), q + vec2(2., 0.), ink, 1.);
                            line(p, q - vec2(0., 2.), q + vec2(0., 2.), ink, 1.);
                        }
                    }
                }
                if let Some(start) = origin {
                    let old = self.view.at(*start);
                    if old.distance(center) > 2. {
                        p.circle_stroke(old, 6., Stroke::new(1.5_f32, skin::GOLD));
                        p.add(Shape::dashed_line(
                            &[old, center],
                            Stroke::new(1.3_f32, skin::GOLD),
                            6.,
                            4.,
                        ));
                    }
                    outline(p, r.expand(3.), color, 3.);
                } else if self.view.flat {
                    let fill = skin::ink(23, 63, 90, 180);
                    conventional(p, ship.kind, r, color, fill);
                    outline(p, r, color, 3.);
                } else if let Some(art) = &self.art {
                    self.view.project_berth(
                        p,
                        art,
                        ship,
                        blocked.then_some((editor::icons::Icon::Close, "Occupied")),
                    );
                }
            }
            Task::Link(edge) => {
                let Some(target) = page.node(edge.to) else {
                    return;
                };
                if edge.from.is_nil() || edge.from == edge.to {
                    outline(p, self.view.rect(target).expand(5.), skin::GOLD, 3.);
                } else {
                    let path = self.view.route(page, edge);
                    if self.view.flat {
                        p.add(Shape::line(path, Stroke::new(2_f32, MINT)));
                        outline(p, self.view.rect(target).expand(5.), MINT, 3.);
                    } else {
                        self.view.draft_link(p, &path, edge, Some(target), false);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use PadAction::*;

    fn setup() -> Desk {
        let mut d = Desk::default();
        d.book.page_mut().nodes = vec![
            Node::new(Kind::User, 5., 7.),
            Node::new(Kind::Server, 220., 7.),
        ];
        d.book.page_mut().links.clear();
        d.book.selection = vec![d.book.page().nodes[0].id];
        d.frame_page(rect(0., 0., 1000., 650.));
        d
    }

    #[test]
    fn confirm_recovers_an_offscreen_preview_before_applying_it() {
        for hidden_by_hud in [true, false] {
            let mut d = setup();
            d.start_move();
            d.order_command(Step(Vec2::RIGHT));
            let point = pos2(32., 7.);
            if hidden_by_hud {
                d.view.center = point + vec2(180., 0.) / d.view.scale;
                d.panels
                    .claim(Rect::from_center_size(d.view.at(point), Vec2::splat(50.)));
            } else {
                d.view.center = pos2(-30000., 0.);
            }
            d.order_command(Activate);
            assert_eq!(d.view.center, point);
            assert!(d.ordering() && !d.book.can_undo());
            d.order_command(Activate);
            assert!(!d.ordering() && d.book.can_undo());
        }
    }

    #[test]
    fn first_mouse_sample_sets_the_visible_cell_and_voice_controls_preserve_it() {
        let mut d = setup();
        let ctx = Context::default();
        d.start_move();
        let point = d.view.at(pos2(0., 96.));
        let raw = RawInput {
            events: vec![Event::PointerMoved(point)],
            ..Default::default()
        };
        let _ = ctx.run(raw, |ctx| d.order_mouse(ctx, false));
        let preview = d.helm.moving_preview().unwrap().clone();
        assert_eq!(preview.nodes[0].y, 96.);
        let raw = RawInput {
            events: vec![Event::PointerButton {
                pos: pos2(102., 30.),
                button: PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            }],
            ..Default::default()
        };
        let _ = ctx.run(raw, |ctx| d.order_mouse(ctx, true));
        assert_eq!(d.helm.moving_preview(), Some(&preview));
        assert!(!d.book.can_undo());
    }

    #[test]
    fn optional_bridge_follows_the_preview_and_commits_and_undoes_with_its_ship() {
        let mut d = setup();
        let before = d.book.page().clone();
        let from = d.book.single().unwrap();
        d.start_order(Tool::Place(Kind::Database), LinkKind::Bridge);
        assert!(d.order_command(Orders(false)));
        d.order_command(Step(Vec2::UP));
        let order = d.helm.order.as_ref().unwrap();
        let Task::Grid {
            bridge: Some(edge),
            ship,
            ..
        } = &order.task
        else {
            panic!()
        };
        let expected = edge.as_ref().clone();
        let preview = d.view.route(order.scene.as_ref().unwrap(), edge);
        assert_eq!((expected.from, expected.to), (from, ship.id));
        assert!(!preview.is_empty() && !d.book.can_undo());
        assert_eq!(d.book.page(), &before);
        d.order_command(Activate);
        assert!(!d.ordering());
        assert_eq!(d.book.single(), Some(expected.to));
        assert_eq!(d.view.route(d.book.page(), &expected), preview);
        assert_eq!(d.book.page().links, [expected]);
        d.book.undo(false).unwrap();
        assert_eq!(d.book.page(), &before);
        assert!(!d.book.can_undo());
    }

    #[test]
    fn bridge_toggle_is_reversible_and_does_not_attach_to_locked_nodes() {
        let mut d = setup();
        d.start_order(Tool::Place(Kind::Server), LinkKind::Bridge);
        for action in [Orders(false), Orders(false), Activate] {
            assert!(d.order_command(action));
        }
        assert_eq!(d.book.page().nodes.len(), 3);
        assert!(d.book.page().links.is_empty());
        d.book.page_mut().nodes[2].locked = true;
        d.start_order(Tool::Place(Kind::Database), LinkKind::Bridge);
        assert!(
            d.helm
                .order
                .as_ref()
                .unwrap()
                .task
                .source(&d.book)
                .is_none()
        );
    }

    #[test]
    fn movement_reuses_scene_and_recomputes_loops_from_the_original_bend() {
        let mut d = setup();
        let id = d.book.single().unwrap();
        let mut edge = Link::new(id, id);
        edge.bend = Some([2.43, -36.1]);
        d.book.page_mut().links.push(edge);
        d.start_move();
        let nodes = d.helm.moving_preview().unwrap().nodes.as_ptr();
        for _ in 0..10 {
            d.order_command(Step(Vec2::UP));
            d.order_command(Step(Vec2::DOWN));
        }
        let scene = d.helm.moving_preview().unwrap();
        assert_eq!(scene.nodes.as_ptr(), nodes);
        assert_eq!(scene, d.book.page());
        assert!(!d.book.can_undo());
    }

    #[test]
    fn movement_is_provisional_grid_aligned_and_one_undo() {
        let mut d = setup();
        let original = d.book.page().clone();
        d.start_move();
        d.order_command(Step(Vec2::RIGHT));
        let preview = d.helm.moving_preview().unwrap();
        assert_eq!((preview.nodes[0].x, preview.nodes[0].y), (32., 7.));
        assert_eq!(d.book.page(), &original);
        d.order_command(Back);
        assert!(!d.ordering() && !d.book.can_undo());
        d.start_move();
        for dir in [Vec2::RIGHT, Vec2::UP, Vec2::LEFT, Vec2::DOWN] {
            d.order_command(Step(dir));
        }
        d.order_command(Activate);
        assert_eq!(d.book.page(), &original);
        assert!(!d.book.can_undo());
        d.start_move();
        for action in [
            Next,
            Step(Vec2::RIGHT),
            Previous,
            Step(Vec2::DOWN),
            Activate,
        ] {
            assert!(d.order_command(action));
        }
        let moved = &d.book.page().nodes[0];
        assert_eq!((moved.x, moved.y), (64., 16.));
        d.book.undo(false).unwrap();
        assert_eq!(d.book.page(), &original);
        assert!(!d.book.can_undo());
    }

    #[test]
    fn lock_page_change_focus_loss_and_disconnect_drop_the_proposal() {
        let mut d = setup();
        let ctx = Context::default();
        let mut pad = Pad::default();
        d.book.page_mut().nodes[0].locked = true;
        d.start_move();
        assert!(!d.ordering());
        d.book.page_mut().nodes[0].locked = false;
        d.pad_snap = true;
        for (focus, connected) in [(false, true), (true, false)] {
            d.start_move();
            d.order_command(Step(Vec2::UP));
            pad.connected = connected;
            let _ = ctx.run(
                RawInput {
                    focused: focus,
                    ..Default::default()
                },
                |ctx| d.check_order(ctx, &pad),
            );
            assert!(!d.ordering());
            assert!(!d.book.can_undo());
        }
        d.pad_snap = false;
        d.start_move();
        d.book.adjacent(1);
        d.check_order(&ctx, &pad);
        assert!(!d.ordering());
        d.book.page_mut().locked = true;
        d.start_order(Tool::Place(Kind::App), LinkKind::Bridge);
        assert!(!d.ordering());
    }

    #[test]
    fn grid_refuses_a_new_overlap_without_blocking_free_annotations() {
        let mut d = setup();
        let page = d.book.page();
        for k in [Kind::Frame, Kind::Phase, Kind::Text, Kind::Note] {
            assert!(!occupied(page, &Node::new(k, 5., 7.)));
        }
        assert!(occupied(page, &Node::new(Kind::Server, 5., 7.)));
        d.start_move();
        d.order_command(Next);
        for _ in 0..3 {
            d.order_command(Step(Vec2::RIGHT));
        }
        d.order_command(Activate);
        assert!(!d.book.can_undo() && d.ordering());
        assert!(d.until > d.time);
        for _ in 0..2 {
            d.order_command(Step(Vec2::DOWN));
        }
        d.order_command(Activate);
        assert!(d.book.can_undo() && !d.ordering());
        assert!(d.until <= d.time);
    }

    #[test]
    fn a_confirmed_bridge_uses_the_exact_preview_id_and_kind() {
        for kind in LinkKind::ALL {
            let mut d = setup();
            d.start_order(Tool::Connect, kind);
            d.order_command(Activate);
            assert!(d.ordering() && d.book.page().links.is_empty());
            d.order_command(Step(Vec2::RIGHT));
            let Task::Link(preview) = &d.helm.order.as_ref().unwrap().task else {
                panic!()
            };
            let edge = preview.clone();
            assert_eq!(edge.kind, kind);
            assert_eq!(edge.from, d.book.page().nodes[0].id);
            assert_eq!(edge.to, d.book.page().nodes[1].id);
            assert!(!d.book.can_undo());
            d.order_command(Activate);
            assert_eq!(d.book.page().links, [edge]);
            assert!(!d.ordering());
        }
    }

    #[test]
    fn empty_selection_can_place_a_hull_and_choose_both_bridge_endpoints() {
        let mut d = setup();
        d.book.selection.clear();
        d.start_order(Tool::Connect, LinkKind::Signal);
        for a in [Activate, Next, Activate] {
            assert!(d.order_command(a));
        }
        assert_eq!(d.book.page().links.len(), 1);
        d.start_order(Tool::Place(Kind::App), LinkKind::Bridge);
        d.order_command(Step(Vec2::UP));
        let at = d.station_focus();
        assert_eq!(d.book.page().nodes.len(), 2);
        d.order_command(Activate);
        let node = &d.book.page().nodes[2];
        assert_eq!(d.view.at(pos2(node.x, node.y)), at);
        assert_eq!(d.book.single(), Some(node.id));
    }
}
