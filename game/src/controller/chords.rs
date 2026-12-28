//! The Bevy adapter stamps every key with the modifiers at the end of
//! the frame. Replay modifier changes in event order before the controller
//! adds synthetic keys. A quick Ctrl+Shift+N must never place a Note.
use bevy::{
    input::keyboard::{Key, KeyboardFocusLost, KeyboardInput},
    prelude::*,
    window::PrimaryWindow,
};
use bevy_egui::{
    EguiInput, PrimaryEguiContext,
    egui::{Event, RawInput},
    helpers::{bevy_to_egui_key, bevy_to_egui_physical_key},
    input::ModifierKeysState,
};

pub(super) fn preserve(
    mut keys: MessageReader<KeyboardInput>,
    mut lost: MessageReader<KeyboardFocusLost>,
    mut held: Local<ModifierKeysState>,
    windows: Query<Entity, With<PrimaryWindow>>,
    mut contexts: Query<&mut EguiInput, With<PrimaryEguiContext>>,
) {
    if !lost.is_empty() {
        lost.clear();
        *held = ModifierKeysState::default();
    }
    if keys.is_empty() {
        return;
    }
    let (Ok(window), Ok(mut input)) = (windows.single(), contexts.single_mut()) else {
        return;
    };
    stamp(
        &mut input,
        &mut held,
        keys.read().filter(|m| m.window == window),
    );
}

fn stamp<'a>(
    input: &mut RawInput,
    held: &mut ModifierKeysState,
    keys: impl Iterator<Item = &'a KeyboardInput>,
) {
    let mut cursor = 0;
    let mut drop_text = Vec::new();
    for message in keys {
        let down = message.state.is_pressed();
        match message.logical_key {
            Key::Control => held.ctrl = down,
            Key::Shift => held.shift = down,
            Key::Alt => held.alt = down,
            Key::Super | Key::Meta => held.win = down,
            _ => {
                let physical = bevy_to_egui_physical_key(&message.key_code);
                let Some(logical) = bevy_to_egui_key(&message.logical_key).or(physical) else {
                    continue;
                };
                let Some(delta)=input.events[cursor..].iter().position(|e|{
                    matches!(e,Event::Key{key,physical_key,pressed,..} if *key==logical && *physical_key==physical && *pressed==down)
                }) else {continue;};
                let at = cursor + delta;
                cursor = at + 1;
                if let Event::Key { modifiers, .. } = &mut input.events[at] {
                    *modifiers = held.to_egui_modifiers();
                }
                // With Ctrl released before the frame ends, the adapter
                // can emit a spurious Text immediately before a shortcut.
                // Remove only that keystroke. Leave paste, IME and AltGr intact.
                if down
                    && !held.text_input_is_allowed()
                    && at > 0
                    && let Event::Text(s) = &input.events[at - 1]
                    && let Key::Character(ch) = &message.logical_key
                    && s == ch.as_str()
                {
                    drop_text.push(at - 1);
                }
            }
        }
    }
    for at in drop_text.into_iter().rev() {
        input.events.remove(at);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::input::ButtonState;
    use bevy_egui::egui::{Key as K, Modifiers};

    fn key(key_code: KeyCode, logical_key: Key, down: bool) -> KeyboardInput {
        KeyboardInput {
            key_code,
            logical_key,
            state: if down {
                ButtonState::Pressed
            } else {
                ButtonState::Released
            },
            text: None,
            repeat: false,
            window: Entity::PLACEHOLDER,
        }
    }
    fn n(pressed: bool) -> Event {
        Event::Key {
            key: K::N,
            physical_key: Some(K::N),
            pressed,
            repeat: false,
            modifiers: Modifiers::NONE,
        }
    }
    #[test]
    fn modifier_release_in_one_frame_keeps_shortcut_and_following_plain_key_distinct() {
        let events = vec![
            Event::Text("N".into()),
            n(true),
            n(false),
            Event::Text("n".into()),
            n(true),
        ];
        let mut input = RawInput {
            events,
            ..Default::default()
        };
        let keys = [
            key(KeyCode::ControlLeft, Key::Control, true),
            key(KeyCode::ShiftLeft, Key::Shift, true),
            key(KeyCode::KeyN, Key::Character("N".into()), true),
            key(KeyCode::KeyN, Key::Character("N".into()), false),
            key(KeyCode::ShiftLeft, Key::Shift, false),
            key(KeyCode::ControlLeft, Key::Control, false),
            key(KeyCode::KeyN, Key::Character("n".into()), true),
        ];
        stamp(&mut input, &mut ModifierKeysState::default(), keys.iter());
        assert_eq!(input.events.len(), 4);
        assert!(
            matches!(input.events[0],Event::Key {modifiers,..} if modifiers.ctrl && modifiers.shift)
        );
        assert_eq!(input.events[2], Event::Text("n".into()));
        assert_eq!(input.events[3], n(true));
    }
    #[test]
    fn held_modifiers_cross_frame_boundaries_without_eating_text_from_other_sources() {
        let mut state = ModifierKeysState::default();
        let mut input = RawInput::default();
        stamp(
            &mut input,
            &mut state,
            [key(KeyCode::ControlLeft, Key::Control, true)].iter(),
        );
        input
            .events
            .extend([Event::Text("input method".into()), n(true)]);
        let keys = [
            key(KeyCode::KeyN, Key::Character("n".into()), true),
            key(KeyCode::ControlLeft, Key::Control, false),
        ];
        stamp(&mut input, &mut state, keys.iter());
        assert_eq!(input.events[0], Event::Text("input method".into()));
        assert!(matches!(input.events[1],Event::Key {modifiers,..} if modifiers.ctrl));
        assert!(!state.ctrl);
    }
}
