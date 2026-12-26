//! Map keyboard shortcuts only while the drawing surface owns the keyboard.
//! Clipboard events also cover the native Edit menu and browser paste.
use super::*;

fn shortcut(i: &InputState) -> Option<Act> {
    use Act::*;
    use editor::gesture::Tool as T;
    let key = |k| i.key_pressed(k);
    for ev in &i.events {
        match ev {
            Event::Key {
                key: Key::Z,
                pressed: true,
                repeat: false,
                modifiers,
                ..
            } if !modifiers.any() && !i.modifiers.any() => return Some(Focus),
            Event::Copy => return Some(Copy),
            Event::Cut => return Some(Cut),
            Event::Paste(_) => return Some(Paste),
            _ => {}
        }
    }
    if i.modifiers.alt {
        return None;
    }
    if i.modifiers.command {
        let shift = i.modifiers.shift;
        for (k, act) in [
            (Key::Z, if shift { Redo } else { Undo }),
            (Key::Y, Redo),
            (Key::A, SelectAll),
            (Key::C, Copy),
            (Key::X, Cut),
            (Key::V, Paste),
            (Key::D, Duplicate),
            (Key::K, Inventory),
            (Key::O, Import),
            (Key::S, Export(Format::Drawio)),
            (Key::Num0, Fit),
            (Key::L, if shift { LockPage } else { Lock }),
            (Key::N, if shift { NewProject } else { NewPage }),
            (Key::G, Grid),
        ] {
            if key(k) {
                return Some(act);
            }
        }
    } else {
        for (k, act) in [
            (Key::Delete, Delete),
            (Key::Backspace, Delete),
            (Key::Enter, Rename),
            (Key::F2, Rename),
            (Key::F1, Help),
            (Key::F, Fit),
            (Key::B, Left),
            (Key::V, Tool(T::Select)),
            (Key::H, Tool(T::Hand)),
            (Key::C, Tool(T::Connect)),
            (Key::T, Tool(T::Place(Kind::Text))),
            (Key::N, Tool(T::Place(Kind::Note))),
        ] {
            if key(k) {
                return Some(act);
            }
        }
    }
    if key(Key::Plus) || key(Key::Equals) {
        Some(Zoom(1.2))
    } else if key(Key::Minus) {
        Some(Zoom(1. / 1.2))
    } else {
        None
    }
}

impl Desk {
    pub(super) fn keys(&mut self, ctx: &Context) {
        if self.dialog.is_some()
            || self.menu.is_some()
            || self.wheel.open()
            || self.gesture.active()
            || ctx.wants_keyboard_input()
        {
            return;
        }
        if ctx.input(|i| !i.modifiers.any() && i.key_pressed(Key::Q)) {
            self.launch_wheel(
                true,
                ctx.pointer_hover_pos()
                    .filter(|p| !self.panels.blocks(*p))
                    .unwrap_or(ctx.content_rect().center()),
            );
            return;
        }
        if ctx.input(|i| !i.modifiers.any() && i.key_pressed(Key::E)) {
            self.toggle_dossier(Panel::Properties);
            return;
        }
        if ctx.input(|i| !i.modifiers.any() && i.key_pressed(Key::M)) {
            self.act(if self.view.flat {
                Act::Orbit
            } else {
                Act::Diagram
            });
            return;
        }
        if ctx.input(|i| i.key_pressed(Key::F10)) {
            self.panels.close();
            self.panels.quiet ^= true;
            self.audio.cue(Cue::Servo);
            return;
        }
        if let Some(action) = ctx.input(shortcut) {
            self.act(action);
            self.audio.cue(Cue::Select);
            return;
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            if self.panels.quiet {
                self.panels.quiet = false
            } else if self.tool != Tool::Select {
                self.act(Act::Tool(Tool::Select));
            } else if !self.panels.close() {
                if self.book.selection.is_empty() {
                    self.toggle_menu(Menu::Command, pos2(4., 70.));
                } else {
                    self.book.selection.clear();
                }
            }
            return;
        }
        let (delta, big) = ctx.input(|i| {
            let step = |k| i.num_presses(k) as f32;
            (
                vec2(
                    step(Key::ArrowRight) - step(Key::ArrowLeft),
                    step(Key::ArrowDown) - step(Key::ArrowUp),
                ),
                i.modifiers.shift,
            )
        });
        if delta == Vec2::ZERO {
            return;
        }
        if self.book.selection.is_empty() {
            self.view.center += delta * if big { 160. } else { 42. } / self.view.scale;
        } else {
            let d = delta * if big { 10. } else { 1. };
            let result = self.book.edit(|b| b.move_selection(d.x, d.y));
            self.done(result);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn key(key: Key, modifiers: Modifiers) -> Option<Act> {
        let mut out = None;
        let _ = Context::default().run(
            RawInput {
                modifiers,
                events: vec![Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers,
                }],
                ..RawInput::default()
            },
            |ctx| out = ctx.input(shortcut),
        );
        out
    }
    #[test]
    fn command_chords_are_distinct_from_tools() {
        assert_eq!(key(Key::C, Modifiers::NONE), Some(Act::Tool(Tool::Connect)));
        assert_eq!(key(Key::C, Modifiers::COMMAND), Some(Act::Copy));
        assert_eq!(key(Key::L, Modifiers::COMMAND), Some(Act::Lock));
        assert_eq!(
            key(Key::L, Modifiers::COMMAND | Modifiers::SHIFT),
            Some(Act::LockPage)
        );
        assert_eq!(
            key(Key::Z, Modifiers::COMMAND | Modifiers::SHIFT),
            Some(Act::Redo)
        );
        assert_eq!(key(Key::Z, Modifiers::NONE), Some(Act::Focus));
        assert_eq!(key(Key::Z, Modifiers::SHIFT), None);
        assert_eq!(key(Key::Z, Modifiers::COMMAND), Some(Act::Undo));
        assert_eq!(key(Key::F, Modifiers::ALT), None);
    }
}
