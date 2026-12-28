use super::*;
use Button::*;
use GamepadAxis::*;
use egui::pos2;

mod dial;

fn input() -> RawInput {
    RawInput {
        screen_rect: Some(Rect::from_min_max(Pos2::ZERO, pos2(1000., 800.))),
        ..Default::default()
    }
}

fn frame(ctx: &egui::Context, pad: &mut Pad, device: &mut Gamepad) {
    let mut raw = input();
    pad.actions.clear();
    pad.dial.clear();
    pad.update(ctx, &mut raw, Some((Entity::PLACEHOLDER, device)), 1. / 60.);
    device.digital_mut().clear();
    let _ = ctx.run(raw, |_| {});
}

#[test]
fn command_deck_focus_confirm_and_back_do_not_touch_the_cursor() {
    let ctx = egui::Context::default();
    let mut pad = Pad {
        canvas: Some(Rect::NOTHING),
        ..Default::default()
    };
    let mut device = Gamepad::default();
    device.digital_mut().press(Start);
    frame(&ctx, &mut pad, &mut device);
    assert_eq!(pad.actions, [PadAction::Help]);
    let cursor = pad.reticle();
    pad.deck = true;
    for (button, key) in [
        (DPadDown, Key::ArrowDown),
        (DPadUp, Key::ArrowUp),
        (South, Key::Enter),
        (East, Key::Escape),
        (Start, Key::Escape),
    ] {
        device.digital_mut().reset_all();
        device.digital_mut().press(button);
        frame(&ctx, &mut pad, &mut device);
        assert!(ctx.input(|i| i.key_pressed(key) && !i.pointer.any_down()));
        assert_eq!(pad.reticle(), cursor);
        assert!(pad.actions.is_empty() && pad.dial.is_empty());
        frame(&ctx, &mut pad, &mut device);
        assert!(!ctx.input(|i| i.key_pressed(key)));
    }
}

#[test]
fn turn_the_flight_manual_without_a_pointer_or_map_input() {
    let ctx = egui::Context::default();
    let mut pad = Pad {
        manual: true,
        ..Default::default()
    };
    let mut device = Gamepad::default();
    for (button, key) in [
        (DPadRight, Key::PageDown),
        (LeftTrigger, Key::PageUp),
        (South, Key::PageDown),
        (East, Key::Escape),
    ] {
        device.digital_mut().reset_all();
        device.digital_mut().press(button);
        frame(&ctx, &mut pad, &mut device);
        assert!(ctx.input(|i| i.key_pressed(key) && !i.pointer.any_down()));
        assert!(pad.reticle().is_none() && pad.actions.is_empty());
    }
}

#[test]
fn deck_stick_repeats_and_confirm_cannot_spill_into_canvas_movement() {
    let ctx = egui::Context::default();
    let mut pad = Pad {
        deck: true,
        canvas: Some(Rect::NOTHING),
        ..Default::default()
    };
    let mut device = Gamepad::default();
    device.analog_mut().set(LeftStickY, -0.25);
    frame(&ctx, &mut pad, &mut device);
    assert!(!ctx.input(|i| i.key_pressed(Key::ArrowDown)));
    device.analog_mut().set(LeftStickY, -1.);
    let mut moves = 0;
    for _ in 0..25 {
        frame(&ctx, &mut pad, &mut device);
        moves += ctx.input(|i| i.num_presses(Key::ArrowDown));
    }
    assert_eq!(moves, 2);
    device.digital_mut().press(South);
    frame(&ctx, &mut pad, &mut device);
    pad.deck = false;
    pad.canvas = input().screen_rect;
    device.digital_mut().release(South);
    frame(&ctx, &mut pad, &mut device);
    assert!(pad.reticle().is_none());
    assert!(!ctx.input(|i| i.pointer.any_click()));
    device.analog_mut().set(LeftStickY, 0.);
    frame(&ctx, &mut pad, &mut device);
    assert_eq!(pad.reticle(), Some(pos2(500., 400.)));
}

#[test]
fn dpad_hops_warp_egui_before_cross_then_drag_uses_pixels() {
    let mut device = Gamepad::default();
    let mut pad = Pad {
        canvas: input().screen_rect,
        ..Default::default()
    };
    let ctx = egui::Context::default();
    device.digital_mut().press(DPadRight);
    frame(&ctx, &mut pad, &mut device);
    assert!(pad.using_gamepad());
    assert_eq!(pad.dial, [DialInput::Hop(vec2(1., 0.))]);
    assert_eq!(pad.reticle(), Some(pos2(500., 400.)));
    let target = pos2(710., 335.);
    pad.warp(target);
    assert_eq!(pad.reticle(), Some(target));
    device.digital_mut().release(DPadRight);
    device.digital_mut().press(South);
    frame(&ctx, &mut pad, &mut device);
    assert_eq!(ctx.input(|i| i.pointer.press_origin()), Some(target));
    device.digital_mut().press(DPadDown);
    frame(&ctx, &mut pad, &mut device);
    assert!(pad.dial.is_empty());
    assert_eq!(ctx.pointer_hover_pos(), Some(target + vec2(0., 1.)));
}

#[test]
fn dpad_keeps_pixel_steps_while_placing_or_outside_the_canvas() {
    for precise in [true, false] {
        let mut device = Gamepad::default();
        let mut pad = Pad {
            canvas: if precise {
                input().screen_rect
            } else {
                Some(Rect::NOTHING)
            },
            precise,
            ..Default::default()
        };
        device.digital_mut().press(DPadUp);
        frame(&egui::Context::default(), &mut pad, &mut device);
        assert!(pad.dial.is_empty());
        assert_eq!(pad.reticle(), Some(pos2(500., 399.)));
    }
}

#[test]
fn dead_zone_preserves_mouse_then_discrete_steps_and_drag_use_egui() {
    let mut device = Gamepad::default();
    let mut pad = Pad::default();
    let ctx = egui::Context::default();
    device.analog_mut().set(LeftStickX, 0.08);
    device.analog_mut().set(LeftZ, -1.);
    let tick = |p: &mut Gamepad, pad: &mut Pad| {
        let mut raw = input();
        pad.update(&ctx, &mut raw, Some((Entity::PLACEHOLDER, p)), 1. / 60.);
        p.digital_mut().clear();
        let _ = ctx.run(raw, |_| {});
    };
    tick(&mut device, &mut pad);
    assert!(!pad.active);
    device.digital_mut().press(DPadUp);
    tick(&mut device, &mut pad);
    assert_eq!(ctx.pointer_hover_pos(), Some(pos2(500., 399.)));
    device.digital_mut().release(DPadUp);
    device.digital_mut().press(South);
    tick(&mut device, &mut pad);
    assert!(ctx.input(|i| i.pointer.primary_pressed()));
    device.analog_mut().set(LeftStickX, 1.);
    tick(&mut device, &mut pad);
    assert!(ctx.input(|i| i.pointer.is_decidedly_dragging()));
    assert!(ctx.pointer_hover_pos().unwrap().x > 500.);
    device.digital_mut().release(South);
    tick(&mut device, &mut pad);
    assert!(ctx.input(|i| i.pointer.primary_released() && !i.pointer.any_click()));
}

#[test]
fn short_taps_and_discrete_actions() {
    let mut device = Gamepad::default();
    let mut pad = Pad::default();
    let ctx = egui::Context::default();
    for b in [
        West,
        East,
        North,
        LeftTrigger,
        RightTrigger,
        LeftThumb,
        RightThumb,
        Start,
        Select,
    ] {
        device.digital_mut().press(b);
        device.digital_mut().release(b);
    }
    let mut raw = input();
    pad.update(&ctx, &mut raw, Some((Entity::PLACEHOLDER, &device)), 0.01);
    let _ = ctx.run(raw, |_| {});
    assert!(ctx.input(|i| i.pointer.secondary_clicked() && i.key_pressed(Key::Escape)));
    use PadAction::*;
    assert_eq!(
        pad.actions,
        [Quick, Previous, Next, Fit, Help, Dictate, Emma]
    );
}

#[test]
fn losing_gamepad_or_focus_safely_releases_without_confirming() {
    for disconnected in [true, false] {
        let mut device = Gamepad::default();
        let mut pad = Pad::default();
        let ctx = egui::Context::default();
        device.digital_mut().press(South);
        let connected = Some((Entity::PLACEHOLDER, &device));
        let mut raw = input();
        pad.update(&ctx, &mut raw, connected, 0.01);
        let _ = ctx.run(raw, |_| {});
        assert!(ctx.input(|i| i.pointer.primary_down()));
        let mut raw = input();
        raw.focused = disconnected;
        pad.update(
            &ctx,
            &mut raw,
            if disconnected { None } else { connected },
            0.01,
        );
        let _ = ctx.run(raw, |_| {});
        assert!(ctx.input(|i| !i.pointer.any_down() && !i.pointer.any_click()));
        assert!(!pad.active);
    }
}

#[test]
fn pan_zoom_scroll_and_hand_back_to_mouse() {
    let mut device = Gamepad::default();
    let mut pad = Pad::default();
    let ctx = egui::Context::default();
    device.analog_mut().set(RightStickY, 1.);
    device.analog_mut().set(RightTrigger2, 0.5);
    let connected = Some((Entity::PLACEHOLDER, &device));
    pad.update(&ctx, &mut input(), connected, 0.01);
    assert!(matches!(pad.actions[..], [PadAction::Zoom(z), PadAction::Pan(_,y)] if z>1. && y<0.));
    pad.canvas = Some(Rect::NOTHING);
    let mut raw = input();
    pad.update(&ctx, &mut raw, connected, 0.01);
    assert!(matches!(raw.events.last(),Some(Event::MouseWheel{delta,..}) if delta.y>0.));
    let mouse = pos2(5., 7.);
    let mut raw = input();
    raw.events.push(Event::PointerMoved(mouse));
    pad.update(&ctx, &mut raw, connected, 0.01);
    let _ = ctx.run(raw, |_| {});
    assert!(!pad.active);
    assert_eq!(ctx.pointer_hover_pos(), Some(mouse));
}

#[test]
fn plugin_injects_before_egui_and_restores_the_window_cursor() {
    let mut app = App::new();
    app.init_resource::<Time<Real>>()
        .add_message::<bevy::input::keyboard::KeyboardInput>()
        .add_message::<bevy::input::keyboard::KeyboardFocusLost>()
        .add_plugins(ControllerPlugin)
        .add_systems(
            PreUpdate,
            bevy_egui::begin_pass_system.in_set(EguiPreUpdateSet::BeginPass),
        )
        .add_systems(PostUpdate, bevy_egui::end_pass_system);
    let window = app
        .world_mut()
        .spawn((PrimaryWindow, CursorOptions::default()))
        .id();
    let view = app
        .world_mut()
        .spawn((PrimaryEguiContext, EguiInput(input())))
        .id();
    let mut device = Gamepad::default();
    device.digital_mut().press(South);
    let id = app.world_mut().spawn(device).id();
    app.update();
    assert!(app.world().resource::<Pad>().connected);
    assert!(!app.world().get::<CursorOptions>(window).unwrap().visible);
    let mut context = app.world_mut().get_mut::<EguiContext>(view).unwrap();
    assert!(context.get_mut().input(|i| i.pointer.primary_down()));
    app.world_mut().despawn(id);
    app.update();
    assert!(!app.world().resource::<Pad>().connected);
    assert!(app.world().get::<CursorOptions>(window).unwrap().visible);
    let mut context = app.world_mut().get_mut::<EguiContext>(view).unwrap();
    assert!(
        !context
            .get_mut()
            .input(|i| i.pointer.any_down() || i.pointer.any_click())
    );
}

#[test]
fn typing_keeps_text_focus_and_cannot_escape_into_canvas_shortcuts() {
    let ctx = egui::Context::default();
    let field = egui::Id::new("notes");
    let mut pad = Pad::default();
    let mut value = String::new();
    pad.canvas = input().screen_rect;
    let show = |pad: &Pad, value: &mut String, raw: RawInput, focus: bool| {
        let _ = ctx.run(raw, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let response = ui.add(egui::TextEdit::singleline(value).id(field));
                if focus {
                    response.request_focus();
                }
            });
            if let Some(keyboard) = &pad.keyboard {
                keyboard.draw(ctx);
            }
        });
    };
    show(&pad, &mut value, input(), true);
    let mut press = |button: Button| {
        let mut device = Gamepad::default();
        device.digital_mut().press(button);
        for _ in 0..2 {
            let mut raw = input();
            pad.update(&ctx, &mut raw, Some((Entity::PLACEHOLDER, &device)), 0.01);
            show(&pad, &mut value, raw, false);
            device.digital_mut().reset_all();
        }
    };
    for b in [
        North,
        LeftTrigger,
        South,
        DPadRight,
        South,
        West,
        LeftTrigger,
        South,
        LeftTrigger2,
        RightTrigger,
        South,
        East,
    ] {
        press(b);
    }
    assert_eq!(value, "Q]w");
    assert!(!pad.keyboard_open());
    assert!(pad.actions.is_empty());
    assert!(pad.dial.is_empty());
    assert!(ctx.memory(|m| m.has_focus(field)));
}

#[test]
fn a_frame_stall_preserves_an_adjacent_controller_tap_but_not_a_hold() {
    for held in [false, true] {
        let mut device = Gamepad::default();
        let mut pad = Pad::default();
        let ctx = egui::Context::default();
        let timeout = ctx.options(|o| o.input_options.max_click_duration);
        let mut tick = |at: f64, pressed: bool| {
            if pressed {
                device.digital_mut().press(South)
            } else {
                device.digital_mut().release(South)
            }
            let mut raw = input();
            raw.time = Some(at);
            pad.update(&ctx, &mut raw, Some((Entity::PLACEHOLDER, &device)), 0.066);
            device.digital_mut().clear();
            let _ = ctx.run(raw, |_| {});
        };
        tick(1., true);
        if held {
            tick(1.2, true);
        }
        tick(3., false);
        assert_eq!(ctx.input(|i| i.pointer.primary_clicked()), !held);
        tick(3.1, false);
        assert_eq!(ctx.options(|o| o.input_options.max_click_duration), timeout);
    }
}

#[test]
fn focus_mode_does_not_generate_pointer_clicks_or_drag_the_station() {
    let ctx = egui::Context::default();
    let mut p = Gamepad::default();
    let mut pad = Pad {
        station: Some(pos2(140., 198.)),
        canvas: Some(Rect::NOTHING),
        ..Pad::default()
    };
    p.analog_mut().set(LeftStickX, 0.32);
    frame(&ctx, &mut pad, &mut p);
    assert!(pad.actions.is_empty());
    p.analog_mut().set(LeftStickX, 1.);
    frame(&ctx, &mut pad, &mut p);
    assert_eq!(pad.actions, [PadAction::Step(vec2(1., 0.))]);
    p.analog_mut().set(LeftStickY, 0.44);
    frame(&ctx, &mut pad, &mut p);
    assert!(pad.actions.is_empty());
    p.analog_mut().set(LeftStickY, 0.88);
    frame(&ctx, &mut pad, &mut p);
    assert_eq!(pad.actions, [PadAction::Step(vec2(1., -1.))]);
    p = Gamepad::default();
    for (button, action) in [
        (South, PadAction::Activate),
        (East, PadAction::Back),
        (RightTrigger, PadAction::Next),
        (West, PadAction::Orders(false)),
    ] {
        p.digital_mut().press(button);
        frame(&ctx, &mut pad, &mut p);
        assert_eq!(pad.actions, [action]);
        assert!(pad.reticle().is_none() && pad.dial.is_empty());
        assert!(!ctx.input(|i| i.pointer.any_down() || i.pointer.any_click()));
        p.digital_mut().release(button);
        frame(&ctx, &mut pad, &mut p);
    }
}

#[test]
fn grid_taps_are_single_steps_but_holding_covers_more_ground() {
    for rate in [30, 60, 120] {
        let count = |positioning, frames| {
            let mut p = Gamepad::default();
            p.digital_mut().press(DPadRight);
            let mut pad = Pad {
                positioning,
                ..Pad::default()
            };
            for _ in 0..frames {
                pad.navigate(&p, 1. / rate as f32);
                p.digital_mut().clear();
            }
            pad.actions.len()
        };
        assert_eq!(count(true, rate / 5), 1);
        assert!(count(true, rate) >= count(false, rate) + 3);
    }
}

#[test]
fn new_button_press_after_flick_does_not_require_releasing_stick_first() {
    let ctx = egui::Context::default();
    let mut p = Gamepad::default();
    let mut pad = Pad {
        station: Some(pos2(10., 10.)),
        wait_for_neutral: true,
        ..Pad::default()
    };
    p.analog_mut().set(LeftStickX, 1.);
    frame(&ctx, &mut pad, &mut p);
    assert!(pad.actions.is_empty());
    for (button, action) in [(RightTrigger, PadAction::Next), (East, PadAction::Back)] {
        p.digital_mut().press(button);
        frame(&ctx, &mut pad, &mut p);
        assert_eq!(pad.actions, [action]);
        p.digital_mut().release(button);
        frame(&ctx, &mut pad, &mut p);
        assert!(pad.actions.is_empty());
    }
}

#[test]
fn thumb_click_enters_free_motion_at_selected_ship_and_returns_to_snapping() {
    let ctx = egui::Context::default();
    let mut device = Gamepad::default();
    let anchor = pos2(152., 77.);
    let mut pad = Pad {
        station: Some(anchor),
        canvas: input().screen_rect,
        ..Pad::default()
    };
    for free in [true, false] {
        device.digital_mut().press(LeftThumb);
        frame(&ctx, &mut pad, &mut device);
        assert_eq!(pad.actions, [PadAction::Pointer(free)]);
        assert_eq!(pad.reticle(), free.then_some(anchor));
        device.digital_mut().release(LeftThumb);
        frame(&ctx, &mut pad, &mut device);
        device.analog_mut().set(LeftStickX, 1.);
        frame(&ctx, &mut pad, &mut device);
        assert_eq!(pad.actions.is_empty(), free);
        assert_eq!(pad.reticle().is_some_and(|q| q.x > anchor.x), free);
        device.analog_mut().set(LeftStickX, 0.);
    }
}

#[test]
fn voice_buttons_are_independent_of_mouse_capture_but_require_focus() {
    let ctx = egui::Context::default();
    let mut pad = Pad::default();
    let mut device = Gamepad::default();
    let mut raw = input();
    let pos = pos2(54., 53.);
    raw.events.push(Event::PointerMoved(pos));
    raw.events.push(Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: Default::default(),
    });
    device.digital_mut().press(Select);
    pad.update(&ctx, &mut raw, Some((Entity::PLACEHOLDER, &device)), 0.02);
    assert_eq!(pad.actions, [PadAction::Emma]);
    assert!(!pad.active);
    let _ = ctx.run(raw, |_| {});
    device.digital_mut().reset_all();
    device.digital_mut().press(RightThumb);
    frame(&ctx, &mut pad, &mut device);
    assert_eq!(pad.actions, [PadAction::Dictate]);
    assert!(ctx.input(|i| i.pointer.primary_down()));
    assert!(!pad.active);
    let mut unfocused = input();
    unfocused.focused = false;
    device.digital_mut().press(Select);
    pad.actions.clear();
    pad.update(
        &ctx,
        &mut unfocused,
        Some((Entity::PLACEHOLDER, &device)),
        0.02,
    );
    assert!(pad.actions.is_empty());
}

#[test]
fn physical_keys_return_control_without_eating_the_first_direction() {
    let ctx = egui::Context::default();
    let mut pad = Pad {
        station: Some(pos2(10., 10.)),
        active: true,
        ..Default::default()
    };
    let device = Gamepad::default();
    let mut raw = input();
    tap(&mut raw, Key::ArrowRight);
    pad.update(&ctx, &mut raw, Some((Entity::PLACEHOLDER, &device)), 0.02);
    assert!(!pad.active);
    let _ = ctx.run(raw, |_| {});
    assert!(ctx.input(|i| i.key_pressed(Key::ArrowRight)));
}
