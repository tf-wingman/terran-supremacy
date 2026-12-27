use super::*;
use DialInput::*;

fn diagram() -> (egui::Context, Pad, Gamepad) {
    (
        egui::Context::default(),
        Pad {
            canvas: input().screen_rect,
            ..Default::default()
        },
        Gamepad::default(),
    )
}

#[test]
fn square_tap_latches_and_cross_confirms_without_a_canvas_click() {
    let (ctx, mut pad, mut p) = diagram();
    p.digital_mut().press(West);
    frame(&ctx, &mut pad, &mut p);
    let point = pos2(500., 400.);
    assert_eq!(
        pad.dial,
        [Wheel {
            quick: false,
            point
        }]
    );
    assert!(!ctx.input(|i| i.pointer.any_down()));
    pad.wheel = true;
    pad.canvas = Some(Rect::NOTHING);
    p.digital_mut().release(West);
    frame(&ctx, &mut pad, &mut p);
    assert!(pad.dial.is_empty());
    p.digital_mut().press(DPadUp);
    p.digital_mut().press(DPadRight);
    frame(&ctx, &mut pad, &mut p);
    assert_eq!(pad.dial, [Aim(vec2(1., -1.).normalized())]);
    p.digital_mut().reset_all();
    frame(&ctx, &mut pad, &mut p);
    assert!(pad.dial.is_empty());
    p.digital_mut().press(South);
    frame(&ctx, &mut pad, &mut p);
    assert_eq!(pad.dial, [CommitWheel { held: false }]);
    pad.wheel = false;
    p.digital_mut().release(South);
    frame(&ctx, &mut pad, &mut p);
    assert_eq!(ctx.pointer_hover_pos(), Some(point));
    assert!(!ctx.input(|i| i.pointer.any_down() || i.pointer.any_click()));
}

#[test]
fn triangle_flick_keeps_the_anchor_and_rejects_jitter() {
    let (ctx, mut pad, mut p) = diagram();
    p.digital_mut().press(North);
    frame(&ctx, &mut pad, &mut p);
    let point = pos2(500., 400.);
    assert_eq!(pad.dial, [Wheel { quick: true, point }]);
    assert!(pad.flick_armed());
    pad.wheel = true;
    p.analog_mut().set(LeftStickX, 0.43);
    frame(&ctx, &mut pad, &mut p);
    assert!(pad.dial.is_empty());
    p.analog_mut().set(LeftStickX, 1.);
    p.analog_mut().set(RightStickY, 1.);
    p.analog_mut().set(RightTrigger2, 1.);
    p.digital_mut().press(RightThumb);
    p.digital_mut().press(Select);
    frame(&ctx, &mut pad, &mut p);
    assert_eq!(pad.dial, [Aim(vec2(1., 0.))]);
    assert_eq!(pad.actions, [PadAction::Dictate, PadAction::Emma]);
    p.analog_mut().set(LeftStickY, 0.47);
    frame(&ctx, &mut pad, &mut p);
    assert!(pad.dial.is_empty());
    p.analog_mut().set(LeftStickY, 0.75);
    frame(&ctx, &mut pad, &mut p);
    assert!(matches!(pad.dial[..], [Aim(v)] if v.x > 0.7 && v.y < -0.7));
    p.digital_mut().release(North);
    frame(&ctx, &mut pad, &mut p);
    assert_eq!(pad.dial, [CommitWheel { held: true }]);
    assert!(!pad.flick_armed());
    pad.wheel = false;
    frame(&ctx, &mut pad, &mut p);
    assert!(pad.dial.is_empty() && pad.actions.is_empty());
    assert_eq!(pad.reticle(), Some(point));
    p = Gamepad::default();
    frame(&ctx, &mut pad, &mut p);
    p.analog_mut().set(LeftStickX, 1.);
    frame(&ctx, &mut pad, &mut p);
    assert!(pad.reticle().unwrap().x > point.x);
}

#[test]
fn bumpers_turn_wheel_pages_without_dispatching_a_station_change_or_flick() {
    let (ctx, mut pad, mut p) = diagram();
    p.digital_mut().press(North);
    frame(&ctx, &mut pad, &mut p);
    pad.wheel = true;
    p.analog_mut().set(LeftStickX, 1.);
    frame(&ctx, &mut pad, &mut p);
    p.digital_mut().release(North);
    for (button, delta) in [(RightTrigger, 1), (LeftTrigger, -1)] {
        p.digital_mut().press(button);
        frame(&ctx, &mut pad, &mut p);
        assert_eq!(pad.dial, [Page(delta)]);
        assert!(!pad.flick_armed());
        assert!(pad.actions.is_empty());
        p.digital_mut().release(button);
        frame(&ctx, &mut pad, &mut p);
        assert!(pad.dial.is_empty());
    }
}

#[test]
fn same_direction_can_be_aimed_again_after_a_bumper_turn() {
    for digital in [true, false] {
        for held in [true, false] {
            let (ctx, mut pad, mut p) = diagram();
            pad.wheel = true;
            let right = |p: &mut Gamepad, down| {
                if digital {
                    if down {
                        p.digital_mut().press(DPadRight);
                    } else {
                        p.digital_mut().release(DPadRight);
                    }
                } else {
                    p.analog_mut().set(LeftStickX, if down { 1. } else { 0. });
                }
            };
            right(&mut p, true);
            frame(&ctx, &mut pad, &mut p);
            assert_eq!(pad.dial, [Aim(egui::Vec2::RIGHT)]);
            if !held {
                right(&mut p, false);
                frame(&ctx, &mut pad, &mut p);
            }
            p.digital_mut().press(RightTrigger);
            frame(&ctx, &mut pad, &mut p);
            assert_eq!(pad.dial, [Page(1)]);
            p.digital_mut().release(RightTrigger);
            frame(&ctx, &mut pad, &mut p);
            assert!(pad.dial.is_empty());
            right(&mut p, false);
            frame(&ctx, &mut pad, &mut p);
            assert!(pad.dial.is_empty());
            right(&mut p, true);
            frame(&ctx, &mut pad, &mut p);
            assert_eq!(pad.dial, [Aim(egui::Vec2::RIGHT)]);
        }
    }
}

#[test]
fn cross_can_accept_a_bumper_selection_with_both_sticks_at_rest() {
    let (ctx, mut pad, mut p) = diagram();
    pad.wheel = true;
    p.digital_mut().press(RightTrigger);
    frame(&ctx, &mut pad, &mut p);
    assert_eq!(pad.dial, [Page(1)]);
    p.digital_mut().reset_all();
    p.digital_mut().press(South);
    frame(&ctx, &mut pad, &mut p);
    assert_eq!(pad.dial, [CommitWheel { held: false }]);
    assert!(!ctx.input(|i| i.pointer.any_down()));
}

#[test]
fn aiming_requires_a_fresh_deflection_and_recentering_cancels() {
    let (ctx, mut pad, mut p) = diagram();
    p.analog_mut().set(LeftStickX, 1.);
    p.digital_mut().press(North);
    frame(&ctx, &mut pad, &mut p);
    pad.wheel = true;
    frame(&ctx, &mut pad, &mut p);
    assert!(pad.dial.is_empty());
    p.analog_mut().set(LeftStickX, 0.);
    frame(&ctx, &mut pad, &mut p);
    p.analog_mut().set(LeftStickY, -1.);
    frame(&ctx, &mut pad, &mut p);
    assert!(matches!(pad.dial[..], [Aim(v)] if v.y > 0.99));
    p.analog_mut().set(LeftStickY, 0.);
    frame(&ctx, &mut pad, &mut p);
    assert_eq!(pad.dial, [Aim(egui::Vec2::ZERO)]);
    p.digital_mut().release(North);
    frame(&ctx, &mut pad, &mut p);
    assert_eq!(pad.dial, [DismissWheel]);
}

#[test]
fn circle_disconnect_or_focus_loss_dismiss_instead_of_committing() {
    for cause in [0, 1, 2] {
        let (ctx, mut pad, mut p) = diagram();
        p.digital_mut().press(West);
        frame(&ctx, &mut pad, &mut p);
        pad.wheel = true;
        p.analog_mut().set(LeftStickX, 1.);
        frame(&ctx, &mut pad, &mut p);
        p.digital_mut().release(West);
        if cause == 0 {
            p.digital_mut().press(East);
        }
        let mut raw = input();
        raw.focused = cause != 1;
        pad.dial.clear();
        pad.update(
            &ctx,
            &mut raw,
            (cause != 2).then_some((Entity::PLACEHOLDER, &p)),
            0.01,
        );
        assert_eq!(pad.dial, [DismissWheel]);
        assert!(
            !raw.events
                .iter()
                .any(|e| matches!(e, Event::Key { .. } | Event::PointerButton { .. }))
        );
    }
}
