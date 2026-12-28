//! Tap to latch a menu, or hold, aim and release for a quick command.
//! The diagram decides which commands are safe to execute on release.
use super::*;
use Button::*;
use egui::Vec2;

#[derive(Default)]
pub(super) struct Selector {
    opener: Option<Button>,
    direction: Vec2,
    aimed: bool,
    ready: bool,
}

impl Pad {
    pub fn flick_armed(&self) -> bool {
        self.selector.as_ref().is_some_and(|s| s.opener.is_some())
    }

    pub(super) fn wheel_input(&mut self, id: Entity, p: &Gamepad, point: Pos2) -> bool {
        let stick = p.left_stick();
        let stick = vec2(stick.x, -stick.y);
        let arrows = dpad(p);
        let neutral = stick.length() <= 0.30 && arrows == IVec2::ZERO;
        if !self.wheel {
            if self.selector.take().is_some() {
                self.capture = None;
                self.wait_for_neutral = true;
            }
            // The same deflection that selected a command must not move the
            // pointer, jump to another ship, or pan the newly opened panel.
            if self.wait_for_neutral {
                if neutral && p.right_stick().length() <= 0.30 {
                    self.wait_for_neutral = false;
                } else if !self.steering()
                    || !p.any_just_pressed([
                        East,
                        South,
                        Start,
                        LeftTrigger,
                        RightTrigger,
                        West,
                        North,
                    ])
                {
                    // Ignore held steering after a flick, but never swallow
                    // a fresh button press, especially Circle to cancel.
                    return true;
                }
            }
            let Some(button) = [North, West].into_iter().find(|&b| p.just_pressed(b)) else {
                return false;
            };
            if !self.steering() && !self.canvas.is_some_and(|area| area.contains(point))
                || p.any_just_pressed([South, East])
            {
                return false;
            }
            if self.steering() {
                self.actions.push(PadAction::Orders(button == North));
            } else {
                self.dial.push(DialInput::Wheel {
                    quick: button == North,
                    point,
                });
                self.warp(point);
            }
            self.capture = Some(id);
            self.nudge = Repeat::default();
            self.selector = Some(Selector {
                opener: p.pressed(button).then_some(button),
                // Opening while moving the cursor must never arm a flick.
                ready: neutral,
                ..Default::default()
            });
            return true;
        }

        self.capture = Some(id);
        // Also allow taking over a menu opened with the mouse.
        let state = self.selector.get_or_insert_with(|| Selector {
            ready: true,
            ..Default::default()
        });
        if p.any_just_pressed([North, West, East]) {
            self.dial.push(DialInput::DismissWheel);
            return true;
        }
        for (button, delta) in [(LeftTrigger, -1), (RightTrigger, 1)] {
            if p.just_pressed(button) {
                // Paging cancels any flick. The new ring needs an explicit
                // choice, even if the opening button is released this frame.
                state.opener = None;
                // The highlighted sector now belongs to the wheel. Forget
                // the old aim, but don't let a held stick or D-pad take the
                // highlight back until it has returned to neutral.
                state.direction = Vec2::ZERO;
                state.ready = neutral;
                self.dial.push(DialInput::Page(delta));
                return true;
            }
        }
        state.ready |= neutral;
        let released = state.opener.is_some_and(|button| !p.pressed(button));
        let direction = state.aim(stick, arrows, released);
        if direction != state.direction {
            state.direction = direction;
            state.aimed |= direction != Vec2::ZERO;
            self.dial.push(DialInput::Aim(direction));
        }
        // A bumper can select a wedge without moving either stick. The
        // displayed wheel owns that choice and ignores an empty sector.
        if p.just_pressed(South) {
            state.opener = None;
            self.dial.push(DialInput::CommitWheel { held: false });
        } else if released {
            state.opener = None;
            if direction != Vec2::ZERO {
                self.dial.push(DialInput::CommitWheel { held: true });
            } else if state.aimed {
                self.dial.push(DialInput::DismissWheel);
            }
        }
        true
    }
}

impl Selector {
    fn aim(&self, stick: Vec2, arrows: IVec2, released: bool) -> Vec2 {
        if !self.ready {
            return Vec2::ZERO;
        }
        if arrows != IVec2::ZERO {
            return vec2(arrows.x as f32, arrows.y as f32).normalized();
        }
        // Recenter while holding to cancel. A latched selection stays
        // highlighted so the thumb can leave the stick to confirm.
        if stick.length() <= 0.30 && self.opener.is_some() && !released {
            return Vec2::ZERO;
        }
        if stick.length() < 0.55 {
            return self.direction;
        }
        // Require an extra six degrees past a sector boundary to switch.
        if stick.normalized().dot(self.direction) >= 28.5_f32.to_radians().cos() {
            return self.direction;
        }
        let step = std::f32::consts::FRAC_PI_4;
        Vec2::angled((stick.angle() / step).round() * step)
    }
}
