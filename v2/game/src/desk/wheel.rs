//! Clockwise from twelve. Keep the same compass slots even when a command
//! is unavailable so a learned controller flick never changes meaning.
mod catalog;
use super::*;
use crate::{controller::DialInput, voice::Mode as Voice};
use editor::icons::{Icon, glyph};
use hangar::Bay;
use skin::{GOLD, ICE, STEEL, WHITE, ink};
use station::LinkKind;
use std::f32::consts::{FRAC_PI_2, FRAC_PI_4};

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Quick,
    Selection,
    Build { here: bool, bay: Bay },
}

struct Dial {
    mode: Mode,
    point: Pos2,
    world: Pos2,
    page: KeyId,
    selection: Vec<KeyId>,
    channel: Option<Voice>,
    sector: Option<usize>,
    keyboard: bool,
    opened: f64,
    scroll: f32,
    fresh: bool,
}

#[derive(Default)]
pub(super) struct Wheel(Option<Dial>);

impl Wheel {
    pub(super) fn open(&self) -> bool {
        self.0.is_some()
    }
    pub(super) fn close(&mut self) {
        self.0 = None
    }
}

#[derive(Clone, Copy)]
enum Command {
    Action(Act),
    Panel(Panel),
    Ship(Kind),
    Build(Bay),
    Link(LinkKind),
    Voice(Voice),
    Move,
    Plan,
    More,
    Notes,
}

impl Command {
    // An explicit allow-list keeps future actions behind a click or Cross.
    fn flick(self) -> bool {
        matches!(
            self,
            Self::Action(Act::Inventory | Act::Fit | Act::Detail)
                | Self::Move
                | Self::Panel(_)
                | Self::Ship(_)
                | Self::Build(_)
                | Self::Link(_)
                | Self::More
                | Self::Notes
        )
    }
}

#[derive(Clone, Copy)]
struct Slot {
    name: &'static str,
    icon: Icon,
    command: Command,
    enabled: bool,
}

fn slots(mode: Mode, book: &Book) -> [Slot; 8] {
    use Command::Action;
    use Icon::*;
    let slot = |name, icon, command, enabled| Slot {
        name,
        icon,
        command,
        enabled,
    };
    let edit = !book.page().locked;
    let connect = slot("Connect", Link, Command::Link(LinkKind::Bridge), edit);
    match mode {
        Mode::Quick => [
            slot("Build", Plus, Command::Build(Bay::Ships), edit),
            slot("Links", Connect, Command::Build(Bay::Links), edit),
            slot("Redo", Redo, Action(Act::Redo), book.can_redo()),
            slot("Talk", Headset, Command::Voice(Voice::Emma), true),
            slot("Diagrams", Pages, Action(Act::Inventory), true),
            slot("Fit view", Fit, Action(Act::Fit), true),
            slot("Undo", Undo, Action(Act::Undo), book.can_undo()),
            slot("Dictate", Mic, Command::Voice(Voice::Dictate), true),
        ],
        Mode::Selection => {
            let node = book.single().and_then(|id| book.page().node(id));
            let locked = book.selection.iter().all(|&id| book.page().locked(id));
            let detail = node.is_some_and(|n| n.detail.is_some());
            [
                slot(
                    "Inspect",
                    Inspector,
                    Command::Panel(Panel::Properties),
                    true,
                ),
                connect,
                slot(
                    "Move",
                    Hand,
                    Command::Move,
                    edit && node.is_some() && !locked,
                ),
                slot(
                    if detail { "Open detail" } else { "New detail" },
                    Page,
                    Action(Act::Detail),
                    detail || node.is_some() && !locked,
                ),
                slot("Plan", Plan, Command::Plan, true),
                slot(
                    if locked { "Unlock" } else { "Lock" },
                    if locked { Unlock } else { Lock },
                    Action(Act::Lock),
                    edit,
                ),
                slot("More", More, Command::More, true),
                slot("Notes", Note, Command::Notes, book.single().is_some()),
            ]
        }
        Mode::Build { bay, .. } => catalog::slots(bay, edit),
    }
}

fn axis(index: usize) -> Vec2 {
    Vec2::angled(index as f32 * FRAC_PI_4 - FRAC_PI_2)
}

fn sector(v: Vec2) -> Option<usize> {
    (v != Vec2::ZERO).then(|| {
        let slot = ((v.angle() + FRAC_PI_2) / FRAC_PI_4).round() as i32;
        slot.rem_euclid(8) as usize
    })
}

struct Ring {
    center: Pos2,
    scale: f32,
}

impl Ring {
    fn new(screen: Rect, point: Pos2, build: bool) -> Self {
        // The visual center may move in from a corner. The diagram anchor
        // always stays at the original click or reticle.
        let strip = if build { 44. } else { 0. };
        let max_scale = (screen.width() / 1300.).clamp(1., 1.15);
        let scale = (screen.width() / 400.)
            .min(screen.height() / (400. + strip))
            .clamp(0.01, max_scale);
        let mut bounds = screen.shrink(195. * scale);
        bounds.max.y -= strip * scale;
        Self {
            center: bounds.clamp(point),
            scale,
        }
    }

    fn hit(&self, point: Pos2) -> Option<usize> {
        let delta = (point - self.center) / self.scale;
        (64.0..=186.)
            .contains(&delta.length())
            .then(|| sector(delta))
            .flatten()
    }

    fn wedge(&self, p: &Painter, i: usize, enabled: bool, lit: bool) {
        let at =
            |a: f32, r: f32| self.center + Vec2::angled(axis(i).angle() + a) * (self.scale * r);
        let accent = if lit { GOLD } else { ICE };
        let (inside, outside) = if lit {
            (ink(87, 49, 20, 240), ink(178, 103, 24, 234))
        } else if enabled {
            (ink(7, 28, 44, 235), ink(19, 61, 79, 227))
        } else {
            (ink(8, 19, 31, 230), ink(17, 34, 47, 220))
        };
        // Construct the annulus as a strip. A convex polygon would bridge
        // the concave inner edge and cover parts of the central instrument.
        let mut strip = Mesh::default();
        let mut rim = Vec::new();
        let mut inner = Vec::new();
        for j in 0..=16 {
            let t = j as f32 / 8. - 1.;
            let a = at(t * 0.365, 67.);
            let b = at(t * 0.381, if j == 0 || j == 16 { 166. } else { 173. });
            rim.push(b);
            inner.push(a);
            strip.colored_vertex(a, inside);
            strip.colored_vertex(b, outside);
            if j > 0 {
                let k = j * 2;
                strip.add_triangle(k - 2, k - 1, k);
                strip.add_triangle(k - 1, k, k + 1);
            }
        }
        p.add(Shape::mesh(strip));
        rim.extend(inner.into_iter().rev());
        let edge = if lit {
            GOLD
        } else {
            STEEL.gamma_multiply(0.46)
        };
        p.add(Shape::closed_line(rim, Stroke::new(1.0_f32, edge)));
        let arc = |r, width: f32, color| {
            p.add(Shape::line(
                (-8..=8).map(|k| at(k as f32 * 0.041, r)).collect(),
                Stroke::new(width, color),
            ));
        };
        arc(
            178.,
            if lit { 3. } else { 1. },
            accent.gamma_multiply(if lit { 1. } else { 0.55 }),
        );
        if lit {
            arc(176., 9., GOLD.gamma_multiply(0.14));
            arrow(p, at(0., 75.), axis(i), 9. * self.scale, GOLD);
        }
        for k in -3..=3 {
            let angle = k as f32 * 0.072;
            let r = if k == 0 { 187. } else { 184. };
            line(
                p,
                at(angle, 181.),
                at(angle, r),
                if lit { GOLD } else { STEEL },
                1.1,
            );
        }
    }

    fn draw(&self, p: &Painter, desk: &Desk, dial: &Dial, slots: &[Slot; 8], controller: &Pad) {
        let pad = controller.using_gamepad() && !dial.keyboard;
        let c = self.center;
        let s = self.scale;
        p.circle_filled(c + vec2(0., 6.), 185. * s, C::from_black_alpha(80));
        p.circle_filled(c, 190. * s, ink(2, 13, 23, 203));
        p.circle_stroke(
            c,
            190. * s,
            Stroke::new(1.0_f32, STEEL.gamma_multiply(0.65)),
        );
        for (i, slot) in slots.iter().enumerate() {
            let lit = dial.sector == Some(i) && slot.enabled;
            let on_air = matches!(slot.command, Command::Voice(mode) if Some(mode) == dial.channel);
            self.wedge(p, i, slot.enabled, lit);
            let point = c + axis(i) * (122. * s);
            let fg = if !slot.enabled {
                STEEL
            } else if lit {
                GOLD
            } else {
                ICE
            };
            if on_air {
                glyph(p, Icon::Stop, point - vec2(0., 9.) * s, 30. * s, GOLD);
            } else if let Command::Ship(kind) = slot.command {
                let r = Rect::from_center_size(point - vec2(0., 10.) * s, vec2(65., 52.) * s);
                if !desk.view.flat
                    && kind.ship()
                    && let Some(art) = &desk.art
                {
                    art.ship(p, kind, r)
                } else {
                    // Text and state markers use the compact symbol at heights below 36.
                    conventional(p, kind, r.shrink2(vec2(9., 11.) * s), fg, DEEP)
                }
            } else if let Command::Link(kind) = slot.command {
                catalog::sample(p, kind, point - vec2(0., 9.) * s, s, fg);
            } else {
                glyph(p, slot.icon, point - vec2(0., 9.) * s, 30. * s, fg);
            }
            let below = if matches!(slot.command, Command::Ship(_)) {
                24.
            } else {
                16.
            };
            title(
                p,
                point + vec2(0., below) * s,
                A::CENTER_CENTER,
                if on_air { "Stop mic" } else { slot.name },
                14.5 * s,
                if slot.enabled { WHITE } else { STEEL },
            );
        }
        p.circle(c, 61. * s, ink(4, 21, 34, 245), Stroke::new(1.0_f32, STEEL));
        let age = (desk.time - dial.opened) as f32;
        if desk.view.motion && age < 0.24 {
            let t = (age / 0.24).clamp(0., 1.);
            // Keep the opening pulse on the rim so labels are legible
            // immediately, even during a rapid hold-and-release.
            p.circle_stroke(
                c,
                (175. + 17. * t) * s,
                Stroke::new(2.0_f32, ICE.gamma_multiply(1. - t)),
            );
            p.ctx().request_repaint();
        }
        let mode = match dial.mode {
            Mode::Quick => "TOOLS",
            Mode::Selection => "TARGET",
            Mode::Build { here, bay } => {
                self.draw_tabs(p, bay, pad);
                if bay == Bay::Links {
                    "LINKS"
                } else if here && !(pad && desk.pad_snap || dial.keyboard) {
                    "DEPLOY"
                } else {
                    "BUILD"
                }
            }
        };
        let prompt = match dial.sector.map(|i| slots[i]) {
            Some(slot) if !slot.enabled => "Unavailable",
            Some(_) if dial.keyboard => "Enter to use",
            Some(slot) if pad && controller.flick_armed() && slot.command.flick() => {
                "Release to use"
            }
            Some(Slot {
                command: Command::Voice(mode),
                ..
            }) if pad => {
                if Some(mode) == dial.channel {
                    "Cross to stop"
                } else {
                    "Cross to start"
                }
            }
            Some(_) if pad => "Cross to use",
            Some(_) => "Click to use",
            None if pad && controller.flick_armed() => "Aim to choose",
            None if pad => "Circle to exit",
            None => "Arrows / Esc",
        };
        title(
            p,
            c - vec2(0., 22.) * s,
            A::CENTER_CENTER,
            mode,
            17. * s,
            WHITE,
        );
        text(
            p,
            c + vec2(0., 22.) * s,
            A::CENTER_CENTER,
            prompt,
            12. * s,
            ICE,
        );
        if pad && !matches!(dial.mode, Mode::Build { .. }) {
            glyph(p, Icon::Left, c - vec2(35., 0.) * s, 16. * s, STEEL);
            title(p, c, A::CENTER_CENTER, "L1 / R1", 14. * s, GOLD);
            glyph(p, Icon::Right, c + vec2(35., 0.) * s, 16. * s, STEEL);
            return;
        }
        for side in [-1., 1.] {
            line(
                p,
                c + vec2(side * 19., 0.) * s,
                c + vec2(side * 48., 0.) * s,
                STEEL,
                1.,
            );
        }
        if !pad {
            glyph(p, Icon::Close, c, 18. * s, STEEL);
        }
    }
}

/// Prefer an aligned ship to a closer one nearly perpendicular to the
/// requested direction. Use visible targets before moving the camera.
fn nearest(book: &Book, view: &View, point: Pos2, direction: Vec2) -> Option<Pos2> {
    let current = view.hit(book.page(), point);
    book.page()
        .nodes
        .iter()
        .filter_map(|node| {
            let target = view.at(pos2(node.x, node.y));
            let delta = target - point;
            if current == Some(node.id) || delta.dot(direction) <= 0.5 {
                return None;
            }
            let score = delta.length() + delta.dot(direction.rot90()).abs() * 1.6;
            Some((!view.area.contains(target), score, target))
        })
        .min_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)))
        .map(|(_, _, target)| target)
}

impl Desk {
    pub(super) fn launch_wheel(&mut self, quick: bool, point: Pos2) {
        self.gesture.cancel(&mut self.book);
        let mode = if quick {
            Mode::Quick
        } else if self.book.selection.is_empty() {
            Mode::Build {
                here: true,
                bay: Bay::Ships,
            }
        } else {
            Mode::Selection
        };
        self.wheel.0 = Some(Dial {
            mode,
            point,
            world: self.view.world(point),
            page: self.book.page().id,
            selection: self.book.selection.clone(),
            channel: self.comms.voice.mode(),
            sector: None,
            keyboard: false,
            opened: self.time,
            scroll: 0.,
            fresh: true,
        });
        self.audio.cue(Cue::Radial);
    }

    fn choose(&mut self, ctx: &Context, mut dial: Dial, command: Command, pad: bool) {
        let snap = dial.keyboard || (pad && self.pad_snap);
        match command {
            Command::Move => self.start_move(),
            Command::Action(act) => self.act(act),
            Command::Panel(panel) => self.inspect(panel),
            Command::Notes => {
                self.inspect(Panel::Properties);
                if let Some(id) = self
                    .book
                    .single()
                    .filter(|id| !self.book.page().locked(*id))
                {
                    let field = Id::new((id, inspector::Property::Notes));
                    ctx.memory_mut(|m| m.request_focus(field));
                }
            }
            Command::Voice(channel) => {
                self.toggle_voice(channel, ctx);
                return;
            }
            Command::Plan => self.new_plan(),
            Command::More => self.toggle_menu(Menu::Edit, dial.point),
            Command::Link(kind) if snap => self.start_order(Tool::Connect, kind),
            Command::Link(kind) => {
                self.act(Act::Tool(Tool::Connect));
                self.gesture.connector = kind;
            }
            Command::Build(bay) => {
                dial.mode = Mode::Build { here: false, bay };
                dial.opened = self.time;
                dial.fresh = true;
                if !pad && !dial.keyboard {
                    dial.sector = None;
                }
                self.wheel.0 = Some(dial);
                self.audio.cue(Cue::Radial);
                return;
            }
            Command::Ship(kind) if snap => self.start_order(Tool::Place(kind), LinkKind::Bridge),
            Command::Ship(kind) if matches!(dial.mode, Mode::Build { here: true, .. }) => {
                let node =
                    editor::gesture::placement(&self.view, &self.book, kind, dial.world, None);
                if let Err(e) = self.book.add(node) {
                    self.show_notice(e);
                    return;
                }
                self.tool = Tool::Select;
                self.audio.cue(Cue::Dock);
                return;
            }
            Command::Ship(kind) => self.act(Act::Tool(Tool::Place(kind))),
        }
        self.audio.cue(Cue::Select);
    }

    pub(super) fn show_wheel(&mut self, ctx: &Context, pad: &mut Pad) {
        let mut confirm = None;
        let mut page_step = 0;
        for event in std::mem::take(&mut pad.dial) {
            match event {
                DialInput::Hop(direction) if !self.wheel.open() => {
                    let point = pad.reticle().unwrap_or(self.view.area.center());
                    if let Some(mut target) = nearest(&self.book, &self.view, point, direction) {
                        // A Cross press after a hop must hit the ship even if
                        // its current projection is behind a floating panel.
                        if !self.view.area.contains(target) || self.panels.blocks(target) {
                            let center = self.view.area.center();
                            let focus = if self.panels.blocks(center) {
                                point
                            } else {
                                center
                            };
                            if self.panels.blocks(focus) {
                                continue;
                            }
                            self.view.center += (target - focus) / self.view.scale;
                            target = focus;
                        }
                        pad.warp(target);
                        self.audio.cue_at(Cue::Step, direction.x);
                        ctx.request_repaint();
                    }
                }
                DialInput::Wheel { quick, point } if !self.panels.blocks(point) => {
                    if !quick {
                        self.tool = Tool::Select;
                        match self.view.hit(self.book.page(), point) {
                            Some(id) if !self.book.selection.contains(&id) => {
                                self.book.select(id, false)
                            }
                            None => self.book.selection.clear(),
                            _ => {}
                        }
                    }
                    self.launch_wheel(quick, point);
                }
                DialInput::Aim(direction) => {
                    if let Some(dial) = &mut self.wheel.0 {
                        dial.sector = sector(direction);
                        dial.keyboard = false;
                        if dial.sector.is_some() {
                            self.audio.cue_at(Cue::Step, direction.x)
                        }
                    }
                }
                DialInput::Page(delta) => page_step = delta,
                DialInput::CommitWheel { held } => confirm = Some(held),
                DialInput::DismissWheel => self.wheel.close(),
                _ => {}
            }
        }
        pad.wheel = false;
        let Some(mut dial) = self.wheel.0.take() else {
            return;
        };
        let cancel = ctx.input(|i| {
            !i.focused || i.key_pressed(Key::Escape) || !dial.fresh && i.pointer.secondary_clicked()
        });
        // Never restart the microphone on a stale Stop release after the
        // session ended, or toggle twice when Create, R3, F3 or F4 was used.
        let channel_changed = dial.mode == Mode::Quick && self.comms.voice.mode() != dial.channel;
        if cancel
            || channel_changed
            || self.book.page().id != dial.page
            || self.book.selection != dial.selection
        {
            self.audio.cue(Cue::Cancel);
            return;
        }
        let screen = ctx.content_rect();
        let ring = Ring::new(screen, dial.point, matches!(dial.mode, Mode::Build { .. }));
        let layer = Id::new("command wheel");
        // Cover the gaps too, so a dismissing click cannot operate the HUD.
        Area::new(layer)
            .order(Order::Foreground)
            .movable(false)
            .fixed_pos(screen.min)
            .default_size(screen.size())
            .show(ctx, |ui| {
                ui.allocate_exact_size(screen.size(), Sense::click_and_drag());
            });
        let changed_bay = ring.change_bay(ctx, &mut dial, page_step, pad.using_gamepad());
        if changed_bay {
            dial.fresh = true;
            confirm = None;
            self.audio.cue(Cue::Servo);
        }
        let choices = slots(dial.mode, &self.book);
        // A digital player can reach diagonal orders without having to
        // press two directions at once. Keep the compass layout fixed.
        if page_step != 0 && !matches!(dial.mode, Mode::Build { .. }) {
            let start = dial
                .sector
                .map_or(if page_step > 0 { 7 } else { 0 }, |i| i as i32);
            let step = i32::from(page_step.signum());
            dial.sector = (1..=8)
                .map(|n| (start + n * step).rem_euclid(8) as usize)
                .find(|&i| choices[i].enabled);
            dial.keyboard = false;
            confirm = None;
            if let Some(i) = dial.sector {
                self.audio.cue_at(Cue::Step, axis(i).x);
            }
        }
        if !pad.using_gamepad() && !dial.fresh {
            let (point, clicked, moved) = ctx.input(|i| {
                (
                    i.pointer.interact_pos(),
                    i.pointer.primary_clicked(),
                    i.pointer.delta() != Vec2::ZERO,
                )
            });
            if moved || clicked {
                dial.keyboard = false;
                let hover = point.and_then(|pos| ring.hit(pos));
                if hover != dial.sector
                    && let Some(i) = hover
                {
                    self.audio.cue_at(Cue::Step, axis(i).x);
                }
                dial.sector = hover;
            }
            if clicked {
                if dial.sector.is_none() {
                    self.audio.cue(Cue::Cancel);
                    return;
                }
                confirm = Some(false);
            }
            if !dial.keyboard && dial.sector.is_some_and(|i| choices[i].enabled) {
                ctx.set_cursor_icon(CursorIcon::PointingHand);
            }
        }
        if let Some(i) = ctx.input(|input| {
            if input.key_pressed(Key::ArrowUp) {
                Some(0)
            } else if input.key_pressed(Key::ArrowDown) {
                Some(4)
            } else if input.key_pressed(Key::ArrowRight) {
                Some(dial.sector.map_or(2, |i| (i + 1) % 8))
            } else if input.key_pressed(Key::ArrowLeft) {
                Some(dial.sector.map_or(6, |i| (i + 7) % 8))
            } else {
                None
            }
        }) {
            if dial.sector != Some(i) {
                self.audio.cue_at(Cue::Step, axis(i).x);
            }
            dial.sector = Some(i);
            dial.keyboard = true;
        }
        // Consume Enter before opening a form so the same event cannot also
        // submit that form. Repeating a held key must not pick a second item.
        if dial.keyboard
            && !changed_bay
            && ctx.input_mut(|input| {
                input.events.iter().any(|e| {
                    matches!(
                        e,
                        Event::Key {
                            key: Key::Enter,
                            pressed: true,
                            repeat: false,
                            ..
                        }
                    )
                }) && input.consume_key(Modifiers::NONE, Key::Enter)
            })
        {
            confirm = Some(false);
        }
        dial.fresh = false;
        if let (Some(held), Some(i)) = (confirm, dial.sector)
            && choices[i].enabled
            && (!held || choices[i].command.flick())
        {
            self.choose(ctx, dial, choices[i].command, pad.using_gamepad());
            pad.wheel = self.wheel.open();
            ctx.request_repaint();
            return;
        }
        let painter = ctx.layer_painter(LayerId::new(Order::Foreground, layer));
        painter.rect_filled(screen, 0., ink(0, 6, 12, 99));
        ring.draw(&painter, self, &dial, &choices, pad);
        self.wheel.0 = Some(dial);
        pad.wheel = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene() -> (Context, Desk, Pad) {
        let ctx = Context::default();
        let mut fonts = FontDefinitions::default();
        fonts.families.insert(
            FontFamily::Name("Display".into()),
            fonts.families[&FontFamily::Proportional].clone(),
        );
        ctx.set_fonts(fonts);
        let mut desk = Desk::default();
        desk.view.area = Rect::from_min_size(Pos2::ZERO, vec2(950., 720.));
        desk.view.center = Pos2::ZERO;
        desk.view.scale = 1.;
        desk.book.selection.clear();
        desk.book.page_mut().links.clear();
        desk.book.page_mut().nodes = vec![Node::new(Kind::App, 0., 0.)];
        (ctx, desk, Pad::default())
    }

    fn frame(ctx: &Context, desk: &mut Desk, pad: &mut Pad, events: Vec<Event>) -> bool {
        let mut click = false;
        let raw = RawInput {
            screen_rect: Some(desk.view.area),
            events,
            ..Default::default()
        };
        let _ = ctx.run(raw, |ctx| {
            CentralPanel::default().show(ctx, |ui| {
                click = ui
                    .interact(ui.max_rect(), Id::new("hud"), Sense::click())
                    .clicked();
                desk.show_wheel(ctx, pad);
            });
        });
        click
    }

    #[test]
    fn arrow_keys_navigate_nested_tools_without_an_accidental_second_choice() {
        let (ctx, mut desk, mut pad) = scene();
        desk.launch_wheel(true, desk.view.area.center());
        let key = |key, repeat| Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat,
            modifiers: Modifiers::NONE,
        };
        frame(
            &ctx,
            &mut desk,
            &mut pad,
            vec![key(Key::ArrowUp, false), key(Key::Enter, false)],
        );
        assert!(desk.wheel.open() && desk.tool == Tool::Select);
        frame(&ctx, &mut desk, &mut pad, vec![key(Key::Enter, true)]);
        assert!(desk.wheel.open() && desk.tool == Tool::Select);
        frame(
            &ctx,
            &mut desk,
            &mut pad,
            vec![
                key(Key::ArrowLeft, false),
                Event::Key {
                    key: Key::Enter,
                    physical_key: None,
                    pressed: false,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                },
            ],
        );
        frame(&ctx, &mut desk, &mut pad, vec![key(Key::Enter, false)]);
        assert!(!desk.wheel.open());
        assert!(desk.ordering());
        assert_eq!(desk.book.page().nodes.len(), 1);
        assert!(desk.order_command(PadAction::Activate));
        assert_eq!(desk.book.page().nodes[1].kind, Kind::Database);
    }

    #[test]
    fn snap_wheel_preview_needs_a_separate_cross_to_build_move_or_link() {
        let (ctx, mut desk, mut pad) = scene();
        desk.pad_snap = true;
        pad.active = true;
        let choose = |desk: &mut Desk, pad: &mut Pad, i| {
            desk.launch_wheel(false, desk.view.area.center());
            pad.dial.extend([
                DialInput::Aim(axis(i)),
                DialInput::CommitWheel { held: false },
            ]);
            frame(&ctx, desk, pad, vec![]);
            assert!(desk.ordering() && !desk.wheel.open());
        };
        choose(&mut desk, &mut pad, 0);
        assert_eq!(desk.book.page().nodes.len(), 1);
        desk.order_command(PadAction::Activate);
        let ship = desk.book.page().nodes[1].clone();
        assert_eq!(ship.kind, Kind::Server);
        choose(&mut desk, &mut pad, 2);
        desk.order_command(PadAction::Step(Vec2::RIGHT));
        assert_eq!(desk.book.page().node(ship.id), Some(&ship));
        desk.order_command(PadAction::Activate);
        assert!(desk.book.page().node(ship.id).unwrap().x > ship.x);
        choose(&mut desk, &mut pad, 1);
        desk.order_command(PadAction::Next);
        assert!(desk.book.page().links.is_empty());
        desk.order_command(PadAction::Activate);
        let edge = &desk.book.page().links[0];
        assert_eq!(edge.kind, LinkKind::Bridge);
        assert_eq!(edge.from, ship.id);
        assert_eq!(edge.to, desk.book.page().nodes[0].id);
    }

    #[test]
    fn context_plan_requires_confirmation_and_only_opens_the_plan_form() {
        let (ctx, mut desk, mut pad) = scene();
        let point = desk.view.area.center();
        pad.active = true;
        pad.dial.push(DialInput::Wheel {
            quick: false,
            point,
        });
        frame(&ctx, &mut desk, &mut pad, vec![]);
        assert_eq!(desk.book.single(), Some(desk.book.page().nodes[0].id));
        pad.dial.extend([
            DialInput::Aim(Vec2::DOWN),
            DialInput::CommitWheel { held: true },
        ]);
        frame(&ctx, &mut desk, &mut pad, vec![]);
        assert!(pad.wheel && desk.dialog.is_none());
        pad.dial.push(DialInput::CommitWheel { held: false });
        frame(&ctx, &mut desk, &mut pad, vec![]);
        assert!(!pad.wheel && desk.dialog == Some(Dialog::Plan));
    }

    #[test]
    fn bumpers_rotate_through_enabled_commands_without_diagonal_input() {
        let (ctx, mut desk, mut pad) = scene();
        pad.active = true;
        desk.launch_wheel(true, desk.view.area.center());
        for (direction, index) in [(1, 0), (1, 1), (1, 3), (-1, 1), (-1, 0), (-1, 7), (1, 0)] {
            pad.dial.push(DialInput::Page(direction));
            frame(&ctx, &mut desk, &mut pad, vec![]);
            assert_eq!(desk.wheel.0.as_ref().unwrap().sector, Some(index));
        }
        pad.dial.push(DialInput::CommitWheel { held: false });
        frame(&ctx, &mut desk, &mut pad, vec![]);
        assert!(matches!(
            desk.wheel.0.as_ref().unwrap().mode,
            Mode::Build {
                bay: Bay::Ships,
                ..
            }
        ));
    }

    #[test]
    fn radio_requires_confirmation_and_a_stale_stop_is_dismissed() {
        let (ctx, mut desk, mut pad) = scene();
        pad.active = true;
        for (sector, channel) in [(3, Voice::Emma), (7, Voice::Dictate)] {
            let action = slots(Mode::Quick, &desk.book)[sector].command;
            assert!(matches!(action, Command::Voice(mode) if mode == channel));
            assert!(!action.flick());
            desk.launch_wheel(true, desk.view.area.center());
            pad.dial.extend([
                DialInput::Aim(axis(sector)),
                DialInput::CommitWheel { held: true },
            ]);
            frame(&ctx, &mut desk, &mut pad, vec![]);
            assert!(pad.wheel && desk.comms.voice.mode().is_none());
            // Emulate an ended session without opening a real audio device.
            desk.wheel.0.as_mut().unwrap().channel = Some(channel);
            frame(&ctx, &mut desk, &mut pad, vec![]);
            assert!(!pad.wheel && desk.comms.voice.mode().is_none());
        }
    }

    #[test]
    fn hop_reveals_a_ship_under_the_hud_without_changing_zoom() {
        let (ctx, mut desk, mut pad) = scene();
        let target = Node::new(Kind::Database, 134., 0.);
        let id = target.id;
        let q = desk.view.area.center();
        desk.view.scale = 2.;
        desk.panels.claim(desk.view.rect(&target));
        desk.book.page_mut().nodes.push(target);
        pad.warp(q);
        pad.dial.push(DialInput::Hop(Vec2::RIGHT));
        frame(&ctx, &mut desk, &mut pad, vec![]);
        let point = pad.reticle().unwrap();
        assert!(!desk.panels.blocks(point));
        assert_eq!(desk.view.hit(desk.book.page(), point), Some(id));
        assert_eq!(desk.view.scale, 2.);
        assert!(desk.book.selection.is_empty());
    }

    #[test]
    fn edge_click_places_at_original_anchor_and_outside_dismissal_cannot_click_through() {
        let (ctx, mut desk, mut pad) = scene();
        let point = pos2(20., 20.);
        let q = editor::gesture::snap(&desk.view, desk.view.world(point));
        let ring = Ring::new(desk.view.area, point, true);
        for target in [
            desk.view.area.right_bottom() - vec2(20., 20.),
            ring.center + axis(0) * 120.,
        ] {
            desk.launch_wheel(false, point);
            frame(&ctx, &mut desk, &mut pad, vec![]);
            for pressed in [true, false] {
                let events = vec![
                    Event::PointerMoved(target),
                    Event::PointerButton {
                        pos: target,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::default(),
                    },
                ];
                assert!(!frame(&ctx, &mut desk, &mut pad, events));
            }
            assert!(!desk.wheel.open());
        }
        assert_eq!(desk.book.page().nodes.len(), 2);
        let server = &desk.book.page().nodes[1];
        assert_eq!(server.kind, Kind::Server);
        assert_eq!(pos2(server.x, server.y), q);
    }

    #[test]
    fn every_object_and_connector_has_a_compass_slot_that_respects_the_page_lock() {
        let mut book = Book::new(station::examples::library());
        let mut ships = Vec::new();
        let mut links = Vec::new();
        for bay in [Bay::Ships, Bay::Logic, Bay::Shapes, Bay::Links] {
            let mode = Mode::Build { here: false, bay };
            for slot in slots(mode, &book) {
                assert!(slot.enabled);
                match slot.command {
                    Command::Ship(kind) => ships.push(kind),
                    Command::Link(kind) => links.push(kind),
                    _ => panic!("unexpected build action"),
                }
            }
            book.page_mut().locked = true;
            assert!(slots(mode, &book).iter().all(|s| !s.enabled));
            book.page_mut().locked = false;
        }
        assert!(Kind::ALL.into_iter().all(|k| ships.contains(&k)));
        assert!(LinkKind::ALL.into_iter().all(|k| links.contains(&k)));
    }

    #[test]
    fn bumpers_cycle_bays_without_committing_and_keep_the_aimed_direction() {
        let (ctx, mut desk, mut pad) = scene();
        desk.launch_wheel(false, desk.view.area.center());
        pad.active = true;
        pad.dial.push(DialInput::Aim(Vec2::DOWN));
        for (delta, expected) in [(-1, Bay::Links), (1, Bay::Ships), (-1, Bay::Links)] {
            pad.dial.extend([
                DialInput::Page(delta),
                DialInput::CommitWheel { held: true },
            ]);
            frame(&ctx, &mut desk, &mut pad, vec![]);
            let dial = desk.wheel.0.as_ref().unwrap();
            assert!(matches!(dial.mode, Mode::Build{bay, ..} if bay==expected));
            assert_eq!(dial.sector, Some(4));
            assert_eq!(desk.book.page().nodes.len(), 1);
            assert_eq!(desk.tool, Tool::Select);
        }
        pad.dial.push(DialInput::CommitWheel { held: false });
        frame(&ctx, &mut desk, &mut pad, vec![]);
        assert!(!pad.wheel);
        assert_eq!(desk.tool, Tool::Connect);
        assert_eq!(desk.gesture.connector, LinkKind::Relationship);
    }

    #[test]
    fn keyboard_and_pointer_switch_the_same_construction_tabs() {
        let (ctx, mut desk, mut pad) = scene();
        let point = desk.view.area.right_bottom();
        desk.launch_wheel(false, point);
        frame(
            &ctx,
            &mut desk,
            &mut pad,
            vec![Event::Key {
                key: Key::PageDown,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
        );
        assert!(matches!(
            desk.wheel.0.as_ref().unwrap().mode,
            Mode::Build {
                bay: Bay::Logic,
                ..
            }
        ));
        let ring = Ring::new(desk.view.area, point, true);
        for (x, expected) in [(167., Bay::Shapes), (-167., Bay::Logic), (35., Bay::Shapes)] {
            let tab = ring.center + vec2(x, 218.) * ring.scale;
            for pressed in [true, false] {
                frame(
                    &ctx,
                    &mut desk,
                    &mut pad,
                    vec![
                        Event::PointerMoved(tab),
                        Event::PointerButton {
                            pos: tab,
                            button: PointerButton::Primary,
                            pressed,
                            modifiers: Modifiers::NONE,
                        },
                    ],
                );
            }
            let dial = desk.wheel.0.as_ref().unwrap();
            assert!(matches!(dial.mode,Mode::Build{bay,..} if bay==expected));
            assert!(dial.sector.is_none());
            assert_eq!(dial.world, desk.view.world(point));
        }
        assert_eq!(desk.book.page().nodes.len(), 1);
    }

    #[test]
    fn sectors_match_at_all_edges_and_scales() {
        assert_eq!(sector(Vec2::ZERO), None);
        assert_eq!(sector(Vec2::UP), Some(0));
        assert_eq!(sector(Vec2::RIGHT), Some(2));
        for size in [vec2(1680., 960.), vec2(1040., 780.), vec2(310., 240.)] {
            let screen = Rect::from_min_size(pos2(30., 40.), size);
            for anchor in [screen.left_top(), screen.right_bottom(), screen.center()] {
                let ring = Ring::new(screen, anchor, true);
                assert_eq!(ring.hit(ring.center), None);
                assert!(screen.contains(ring.center + vec2(188., 235.) * ring.scale));
                for i in 0..8 {
                    let ray = axis(i) * ring.scale;
                    assert!(screen.contains(ring.center + ray * 190.));
                    assert_eq!(ring.hit(ring.center + ray * 130.), Some(i));
                    assert_eq!(ring.hit(ring.center + ray * 191.), None);
                }
            }
        }
    }

    #[test]
    fn plan_history_locks_and_deletion_cannot_run_by_flick() {
        for action in [Act::Undo, Act::Redo, Act::Lock, Act::Delete] {
            assert!(!Command::Action(action).flick());
        }
        assert!(!Command::Plan.flick());
        assert!(Command::Action(Act::Fit).flick());
        assert!(Command::Ship(Kind::Server).flick());
    }

    #[test]
    fn hops_skip_current_and_favor_aligned_visible_targets() {
        let mut book = Book::new(station::examples::library());
        let view = View {
            area: Rect::from_min_size(Pos2::ZERO, vec2(800., 600.)),
            scale: 1.,
            center: Pos2::ZERO,
            ..Default::default()
        };
        let page = book.page_mut();
        page.links.clear();
        page.nodes = [(0., 0.), (55., 170.), (275., 0.), (440., 0.)]
            .map(|(x, y)| Node::new(Kind::App, x, y))
            .to_vec();
        let point = view.at(pos2(-30., 0.));
        assert_eq!(
            nearest(&book, &view, point, Vec2::RIGHT),
            Some(view.at(pos2(275., 0.)))
        );
        assert_eq!(nearest(&book, &view, point, Vec2::LEFT), None);
        assert_eq!(
            nearest(&book, &view, point, Vec2::DOWN),
            Some(view.at(pos2(55., 170.)))
        );
    }
}
