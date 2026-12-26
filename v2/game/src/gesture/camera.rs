use super::{Input, Pos2, Ui, View};
use bevy_egui::egui::emath::exponential_smooth_factor;

/// A wheel notch keeps its original target even if the pointer moves during easing.
pub(super) struct Wheel {
    anchor: Pos2,
    remaining: f32,
    frame: u64,
}

pub(super) fn scroll(
    ui: &Ui,
    view: &mut View,
    point: Pos2,
    previous: Option<Wheel>,
) -> Option<Wheel> {
    // egui's smooth_scroll_delta and zoom_delta share momentum across the entire
    // window. Use only fresh input so scrolling a panel cannot move the map.
    let (delta, pinch, pressed, dt) = ui.input(|i| {
        let mut pinch = 1.;
        let mut modified = false;
        for event in &i.events {
            match event {
                Input::Zoom(factor) => pinch *= factor,
                Input::MouseWheel { modifiers, .. } => {
                    modified |= modifiers.command || modifiers.ctrl
                }
                _ => {}
            }
        }
        let wheel = i.raw_scroll_delta.y;
        let (delta, pinch) = if let Some(touch) = i.multi_touch() {
            (0., touch.zoom_delta)
        } else if modified {
            // Browsers also report trackpad pinch as Ctrl+wheel.
            (0., (wheel * 0.005).exp())
        } else {
            (wheel, pinch)
        };
        (
            delta,
            pinch,
            i.pointer.any_down() || i.pointer.any_released(),
            i.stable_dt,
        )
    });
    if pinch != 1. {
        view.zoom(pinch, point);
        ui.ctx().request_repaint();
        return None;
    }
    if pressed {
        return None;
    }
    let frame = ui.ctx().cumulative_frame_nr();
    // The host may skip the canvas entirely while a dialog is up.
    let mut wheel = previous.filter(|w| w.frame + 1 == frame).unwrap_or(Wheel {
        anchor: point,
        remaining: 0.,
        frame,
    });
    if delta != 0. {
        wheel.anchor = point;
        wheel.remaining += delta;
    }
    if wheel.remaining == 0. {
        return None;
    }
    // Leave small trackpad steps live. A wheel notch settles 96% in 100 ms.
    let ease = view.motion && wheel.remaining.abs() >= 0.5 && (delta == 0. || delta.abs() >= 8.);
    let fraction = if ease {
        exponential_smooth_factor(0.96, 0.1, dt.max(0.))
    } else {
        1.
    };
    let applied = wheel.remaining * fraction;
    view.zoom((applied * 0.0018).exp(), wheel.anchor);
    ui.ctx().request_repaint();
    wheel.frame = frame;
    wheel.remaining -= applied;
    (wheel.remaining != 0.).then_some(wheel)
}
