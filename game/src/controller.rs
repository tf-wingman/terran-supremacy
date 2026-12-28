//! Drive the station by target ID. The optional precision cursor uses egui's
//! pointer path for free placement, drag thresholds and double clicks.
use bevy::{
    input::gamepad::GamepadButton as Button,
    prelude::*,
    window::{CursorOptions, PrimaryWindow},
};
use bevy_egui::{
    EguiContext, EguiInput, EguiPreUpdateSet, EguiPrimaryContextPass, PrimaryEguiContext,
    egui::{self, Color32, Event, Key, PointerButton, Pos2, RawInput, Rect, Stroke, vec2},
};
mod chords;
mod dial;
pub mod haptics;
mod keyboard;
mod navigation;

pub struct ControllerPlugin;

impl Plugin for ControllerPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Pad>()
            .add_systems(
                PreUpdate,
                (chords::preserve, read)
                    .chain()
                    .after(EguiPreUpdateSet::ProcessInput)
                    .before(EguiPreUpdateSet::BeginPass),
            )
            .add_systems(EguiPrimaryContextPass, overlay);
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PadAction {
    Quick,
    Step(egui::Vec2),
    Activate,
    Back,
    Orders(bool),
    Pointer(bool),
    Previous,
    Next,
    Fit,
    Dictate,
    Help,
    Emma,
    Zoom(f32),
    Pan(f32, f32),
}

/// Screen-space directions point right and down. The editor resolves ship
/// locations and available commands from the current diagram.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DialInput {
    Hop(egui::Vec2),
    Wheel { quick: bool, point: Pos2 },
    Aim(egui::Vec2),
    Page(i8),
    CommitWheel { held: bool },
    DismissWheel,
}

#[derive(Resource, Default)]
pub struct Pad {
    pub connected: bool,
    pub confirming: Option<Entity>,
    pub active: bool,
    /// Drained by the editor once per frame, including on multipass frames.
    pub actions: Vec<PadAction>,
    pub dial: Vec<DialInput>,
    /// Set by the editor while a radial menu owns the controls.
    pub wheel: bool,
    /// Menus and the station list use row focus, independent of the pointer.
    pub deck: bool,
    pub manual: bool,
    /// Where to resume precise control. None while a form owns the pad.
    pub station: Option<Pos2>,
    /// Grid movement repeats faster than selecting individual ships.
    pub positioning: bool,
    free: bool,
    /// Keep D-pad pixel steps while placing ships or connecting ports.
    pub precise: bool,
    /// Outside the canvas the right stick scrolls the panel under the cursor.
    pub canvas: Option<Rect>,
    cursor: Option<Pos2>,
    warp: Option<Pos2>,
    selector: Option<dial::Selector>,
    wait_for_neutral: bool,
    capture: Option<Entity>,
    held: Option<(Button, PointerButton)>,
    nudge: Repeat,
    restore_cursor: bool,
    restore_click_timeout: Option<f64>,
    keyboard: Option<keyboard::Keyboard>,
}

/// One exact step on a tap, followed by typematic repeats when held down.
#[derive(Default)]
struct Repeat {
    direction: IVec2,
    delay: f32,
}

impl Repeat {
    fn step(&mut self, direction: IVec2, dt: f32, interval: f32) -> IVec2 {
        if self.direction != direction {
            self.direction = direction;
            self.delay = 0.30;
            direction
        } else {
            self.delay -= dt;
            if direction == IVec2::ZERO || self.delay > 0. {
                return IVec2::ZERO;
            }
            self.delay = interval;
            direction
        }
    }
}

fn dpad(p: &Gamepad) -> IVec2 {
    use Button::*;
    let held = |b| i32::from(p.pressed(b) || p.just_pressed(b));
    IVec2::new(
        held(DPadRight) - held(DPadLeft),
        held(DPadDown) - held(DPadUp),
    )
}

/// A radial dead zone and a squared ramp keep slow gestures precise.
fn stick(v: Vec2) -> egui::Vec2 {
    let speed = ((v.length() - 0.16) / 0.84).clamp(0., 1.);
    let dir = v.normalize_or_zero();
    vec2(dir.x, -dir.y) * (speed * speed)
}

fn zoom(p: &Gamepad) -> f32 {
    // Generic Linux gamepads may expose triggers as Z axes with -1 at rest.
    let trigger = |b: Button, z: GamepadAxis| {
        let v = p
            .get(b)
            .unwrap_or_default()
            .max(p.get(z).unwrap_or_default());
        if v == 0. && p.pressed(b) {
            1.
        } else {
            ((v - 0.1) / 0.9).clamp(0., 1.)
        }
    };
    trigger(Button::RightTrigger2, GamepadAxis::RightZ)
        - trigger(Button::LeftTrigger2, GamepadAxis::LeftZ)
}

fn using(p: &Gamepad) -> bool {
    p.get_just_pressed().next().is_some()
        || dpad(p) != IVec2::ZERO
        || stick(p.left_stick()) != egui::Vec2::ZERO
        || stick(p.right_stick()) != egui::Vec2::ZERO
        || zoom(p) != 0.
}

fn tap(input: &mut RawInput, key: Key) {
    for pressed in [true, false] {
        input.events.push(Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: input.modifiers,
        });
    }
}

fn read(
    devices: Query<(Entity, &Gamepad)>,
    mut contexts: Query<(&mut EguiInput, &mut EguiContext), With<PrimaryEguiContext>>,
    mut cursors: Query<&mut CursorOptions, With<PrimaryWindow>>,
    time: Res<Time<Real>>,
    mut pad: ResMut<Pad>,
) {
    pad.actions.clear();
    pad.dial.clear();
    pad.connected = !devices.is_empty();
    let Ok((mut input, mut context)) = contexts.single_mut() else {
        return;
    };
    let device = match pad.capture {
        Some(id) => devices.get(id).ok(),
        None => devices
            .iter()
            .find(|(_, p)| using(p))
            .or_else(|| devices.iter().next()),
    };
    pad.update(
        context.get_mut(),
        &mut input,
        device,
        time.delta_secs().min(0.066),
    );
    if let Ok(mut cursor) = cursors.single_mut() {
        if pad.active && cursor.visible {
            cursor.visible = false;
            pad.restore_cursor = true;
        } else if !pad.active && pad.restore_cursor {
            cursor.visible = true;
            pad.restore_cursor = false;
        }
    }
}

impl Pad {
    pub fn using_gamepad(&self) -> bool {
        self.active
    }

    pub fn reticle(&self) -> Option<Pos2> {
        self.warp.or(self.cursor)
    }

    /// Move the reticle now and bring egui's pointer along on the next input
    /// pass, before a subsequent Cross press is dispatched.
    pub fn warp(&mut self, pos: Pos2) {
        self.warp = Some(pos);
    }

    pub fn keyboard_open(&self) -> bool {
        self.keyboard.is_some()
    }

    fn relinquish(&mut self, input: &mut RawInput) {
        if let Some(pos) = self.cursor.take() {
            let mut cancel = Vec::new();
            if let Some((_, button)) = self.held.take() {
                // A disconnect over an action such as Approve must not click it.
                // Clear egui's click candidate, then release at the last drag point.
                cancel.push(Event::PointerMoved(pos + vec2(100., 0.)));
                cancel.push(Event::PointerButton {
                    pos,
                    button,
                    pressed: false,
                    modifiers: input.modifiers,
                });
            }
            cancel.push(Event::PointerGone);
            input.events.splice(0..0, cancel);
        }
        self.capture = None;
        self.keyboard = None;
        self.active = false;
        self.free = false;
        self.warp = None;
        self.selector = None;
        self.wait_for_neutral = false;
        self.nudge = Repeat::default();
    }

    fn update(
        &mut self,
        ctx: &egui::Context,
        input: &mut RawInput,
        device: Option<(Entity, &Gamepad)>,
        dt: f32,
    ) {
        self.confirming = None;
        if let Some(timeout) = self.restore_click_timeout.take() {
            ctx.options_mut(|o| o.input_options.max_click_duration = timeout);
        }
        let Some((id, p)) = device.filter(|_| input.focused) else {
            if self.wheel && self.selector.is_some() {
                self.dial.push(DialInput::DismissWheel);
            }
            self.relinquish(input);
            return;
        };
        self.update_controls(ctx, input, id, p, dt);
        // Voice is independent of pointer ownership, including during a
        // physical drag. Only a focused window with a live pad may start it.
        self.voice(p);
    }

    fn update_controls(
        &mut self,
        ctx: &egui::Context,
        input: &mut RawInput,
        id: Entity,
        p: &Gamepad,
        dt: f32,
    ) {
        use Button::*;
        if input.events.iter().any(|event| {
            matches!(
                event,
                Event::PointerButton { .. } | Event::MouseWheel { .. } | Event::Touch { .. }
            ) || (self.held.is_none()
                && matches!(
                    event,
                    Event::PointerMoved(_) | Event::Key { pressed: true, .. }
                ))
        }) {
            if self.keyboard_open() {
                // Never pass a click through a closing keyboard to the editor.
                input
                    .events
                    .retain(|event| !matches!(event, Event::PointerButton { .. }));
            }
            self.relinquish(input);
            return;
        }
        if self.held.is_some() {
            if p.just_pressed(East) {
                self.relinquish(input);
                tap(input, Key::Escape);
                return;
            }
            input
                .events
                .retain(|event| !matches!(event, Event::PointerMoved(_)));
        } else if ctx.input(|i| i.pointer.any_down()) {
            // A physical mouse drag owns the pointer until released.
            return;
        }
        if !self.active && !using(p) {
            return;
        }
        self.active = true;
        self.confirming = p.just_pressed(South).then_some(id);
        if self.held.is_none() && !self.wheel && self.type_with_controller(ctx, id, p, input, dt) {
            return;
        }
        if (self.deck || self.manual) && self.held.is_none() {
            self.command_deck(p, input, dt);
            return;
        }
        let bounds = input.screen_rect.unwrap_or_else(|| ctx.content_rect());
        let start = self
            .reticle()
            .or_else(|| ctx.pointer_hover_pos())
            .unwrap_or_else(|| bounds.center());
        if self.held.is_none()
            && !self.wheel
            && p.just_pressed(LeftThumb)
            && let Some(anchor) = self.station
        {
            self.free = !self.free;
            if self.free {
                self.warp(bounds.clamp(anchor));
            } else {
                self.hide_pointer(input);
            }
            self.wait_for_neutral = true;
            self.nudge = Repeat::default();
            self.actions.push(PadAction::Pointer(self.free));
            return;
        }
        if self.held.is_none() && self.wheel_input(id, p, bounds.clamp(start)) {
            return;
        }
        if self.steering() && self.held.is_none() {
            self.hide_pointer(input);
            self.navigate(p, dt);
            return;
        }
        self.warp = None;
        let hop = !self.free
            && !self.precise
            && self.held.is_none()
            && !p.just_pressed(South)
            && self.canvas.is_some_and(|area| area.contains(start));
        let direction = dpad(p);
        let step = self
            .nudge
            .step(direction, dt, if hop { 0.18 } else { 0.025 });
        let pos = if hop && direction != IVec2::ZERO {
            if step != IVec2::ZERO {
                self.dial.push(DialInput::Hop(
                    vec2(step.x as f32, step.y as f32).normalized(),
                ));
            }
            bounds.clamp(start)
        } else {
            let motion = stick(p.left_stick()) * (dt * bounds.width().clamp(740., 1800.) * 0.78);
            bounds.clamp(start + motion + vec2(step.x as f32, step.y as f32))
        };
        if self.cursor != Some(pos) {
            self.cursor = Some(pos);
            input.events.push(Event::PointerMoved(pos));
        }
        // The browser polls a gamepad once per frame. A slow frame can take
        // longer than egui's click timeout even on the first poll after press.
        // Allow that single release, keeping normal hold and drag semantics.
        if let Some((button, pointer)) = self.held
            && p.just_released(button)
            && let Some(now) = input.time
            && ctx.input(|i| i.pointer.button_pressed(pointer))
        {
            let gap = now - ctx.input(|i| i.time);
            ctx.options_mut(|o| {
                let timeout = &mut o.input_options.max_click_duration;
                if gap > *timeout {
                    self.restore_click_timeout = Some(*timeout);
                    *timeout = gap;
                }
            });
        }
        self.pointer(id, p, input, pos);
        self.shortcuts(p, input, pos, dt);
    }

    fn voice(&mut self, p: &Gamepad) {
        if p.just_pressed(Button::RightThumb) {
            self.actions.push(PadAction::Dictate);
        }
        if p.just_pressed(Button::Select) {
            self.actions.push(PadAction::Emma);
        }
    }

    fn command_deck(&mut self, p: &Gamepad, input: &mut RawInput, dt: f32) {
        use Button::*;
        // Share the deck's keyboard path. In particular, Cross should pick
        // the highlighted row even when the reticle is still over a ship.
        if p.any_just_pressed([East, Start]) {
            tap(input, Key::Escape);
            self.wait_for_neutral = true;
            return;
        }
        if self.manual {
            let dir = dpad(p);
            let stick = p.left_stick();
            let dx = (dir.x + dir.y).signum();
            let axis = if stick.x.abs() > stick.y.abs() {
                stick.x
            } else {
                -stick.y
            };
            let step = if dx == 0 && axis.abs() > 0.55 {
                axis.signum() as i32
            } else {
                dx
            };
            let turn = self.nudge.step(IVec2::new(step, 0), dt, 0.28).x;
            if turn > 0 || p.any_just_pressed([RightTrigger, South]) {
                tap(input, Key::PageDown);
            } else if turn < 0 || p.just_pressed(LeftTrigger) {
                tap(input, Key::PageUp);
            }
            return;
        }
        let mut y = dpad(p).y;
        let stick = p.left_stick().y;
        if y == 0 && stick.abs() > 0.55 {
            y = -stick.signum() as i32;
        }
        let step = self.nudge.step(IVec2::new(0, y), dt, 0.14);
        if step.y != 0 {
            tap(
                input,
                if step.y > 0 {
                    Key::ArrowDown
                } else {
                    Key::ArrowUp
                },
            );
        }
        if p.just_pressed(South) {
            tap(input, Key::Enter);
            self.wait_for_neutral = true;
        }
    }

    fn type_with_controller(
        &mut self,
        ctx: &egui::Context,
        id: Entity,
        p: &Gamepad,
        input: &mut RawInput,
        dt: f32,
    ) -> bool {
        if let Some(keyboard) = &mut self.keyboard {
            if !keyboard.update(ctx, p, input, dt) {
                self.keyboard = None;
                self.capture = None;
            }
            return true;
        }
        if p.just_pressed(Button::North)
            && let Some(keyboard) = keyboard::Keyboard::open(ctx)
        {
            self.keyboard = Some(keyboard);
            self.capture = Some(id);
            self.nudge = Repeat::default();
            return true;
        }
        false
    }

    fn pointer(&mut self, id: Entity, p: &Gamepad, input: &mut RawInput, pos: Pos2) {
        use Button::*;
        if self.held.is_none() {
            for (b, button) in [
                (South, PointerButton::Primary),
                (West, PointerButton::Secondary),
            ] {
                if p.just_pressed(b) {
                    self.held = Some((b, button));
                    self.capture = Some(id);
                    input.events.push(Event::PointerButton {
                        pos,
                        button,
                        pressed: true,
                        modifiers: input.modifiers,
                    });
                    break;
                }
            }
        }
        if let Some((b, button)) = self.held
            && !p.pressed(b)
        {
            self.held = None;
            self.capture = None;
            input.events.push(Event::PointerButton {
                pos,
                button,
                pressed: false,
                modifiers: input.modifiers,
            });
        }
    }

    fn shortcuts(&mut self, p: &Gamepad, input: &mut RawInput, pos: Pos2, dt: f32) {
        use Button::*;
        if p.just_pressed(East) {
            tap(input, Key::Escape);
        }
        if self.canvas != Some(Rect::NOTHING) {
            for (button, action) in [
                (North, PadAction::Quick),
                (LeftTrigger, PadAction::Previous),
                (RightTrigger, PadAction::Next),
                (LeftThumb, PadAction::Fit),
            ] {
                if p.just_pressed(button) {
                    self.actions.push(action);
                }
            }
            let zoom = zoom(p);
            if zoom != 0. {
                self.actions.push(PadAction::Zoom((zoom * dt * 1.8).exp()));
            }
        }
        if self.held.is_none() && p.just_pressed(Start) {
            self.actions.push(PadAction::Help);
        }
        let pan = stick(p.right_stick()) * (dt * 800.);
        if pan != egui::Vec2::ZERO {
            if self.canvas.is_none_or(|r| r.contains(pos)) {
                self.actions.push(PadAction::Pan(pan.x, pan.y));
            } else {
                input.events.push(Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: -pan,
                    modifiers: input.modifiers,
                });
            }
        }
    }
}

fn overlay(pad: Res<Pad>, mut contexts: Query<&mut EguiContext, With<PrimaryEguiContext>>) {
    let Ok(mut context) = contexts.single_mut() else {
        return;
    };
    let ctx = context.get_mut();
    if let Some(keyboard) = &pad.keyboard {
        keyboard.draw(ctx);
        return;
    }
    if pad.deck || pad.manual || pad.steering() {
        return;
    }
    let Some(pos) = pad.reticle() else { return };
    let p = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Tooltip,
        egui::Id::new("pad.cursor"),
    ));
    let (color, radius) = if pad.held.is_some() {
        (Color32::from_rgb(255, 193, 84), 7.)
    } else {
        (Color32::from_rgb(112, 232, 255), 10.)
    };
    p.circle_stroke(
        pos,
        radius,
        Stroke::new(4_f32, Color32::from_black_alpha(205)),
    );
    p.circle_stroke(pos, radius, Stroke::new(1.5_f32, color));
    p.circle_filled(pos, 3., Color32::BLACK);
    p.circle_filled(pos, 1.8, color);
}

#[cfg(test)]
mod tests;
