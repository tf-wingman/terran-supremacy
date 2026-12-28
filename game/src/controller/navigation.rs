//! One target per deliberate flick. A small dead zone while holding a
//! direction and hysteresis at octant boundaries filter thumbstick wobble.
use super::*;

fn compass(pad: &Gamepad, last: IVec2) -> IVec2 {
    let digital = dpad(pad);
    if digital != IVec2::ZERO {
        return digital;
    }
    let stick = pad.left_stick();
    let dir = Vec2::new(stick.x, -stick.y);
    if dir.length() < 0.33 {
        return IVec2::ZERO;
    }
    if dir.length() < 0.57 || dir.normalize().dot(last.as_vec2().normalize_or_zero()) > 0.87 {
        return last;
    }
    let step = std::f32::consts::FRAC_PI_4;
    Vec2::from_angle((dir.to_angle() / step).round() * step)
        .round()
        .as_ivec2()
}

impl Pad {
    pub fn steering(&self) -> bool {
        self.active && !self.free && self.station.is_some()
    }

    pub(super) fn hide_pointer(&mut self, input: &mut RawInput) {
        self.warp = None;
        self.cursor = None;
        input.events.push(Event::PointerGone);
    }

    pub(super) fn navigate(&mut self, p: &Gamepad, dt: f32) {
        use Button::*;
        use PadAction::*;
        for (button, action) in [
            (East, Back),
            (Start, Help),
            (South, Activate),
            (LeftTrigger, Previous),
            (RightTrigger, Next),
        ] {
            if p.just_pressed(button) {
                self.actions.push(action);
                self.nudge = Repeat::default();
                self.wait_for_neutral = true;
                return;
            }
        }
        let dir = compass(p, self.nudge.direction);
        let interval = if self.positioning { 0.080 } else { 0.175 };
        let step = self.nudge.step(dir, dt, interval);
        if step != IVec2::ZERO {
            self.actions.push(Step(vec2(step.x as f32, step.y as f32)));
        }
        let trigger = zoom(p);
        if trigger != 0. {
            self.actions.push(Zoom((trigger * dt * 1.8).exp()));
        }
        let pan = stick(p.right_stick()) * (dt * 800.);
        if pan != egui::Vec2::ZERO {
            self.actions.push(Pan(pan.x, pan.y));
        }
    }
}
