//! Map keyboard shortcuts only while the drawing surface owns the keyboard.
//! Clipboard events also cover the native Edit menu and browser paste.
use super::*;

fn shortcut(i: &InputState) -> Option<Act> {
    use Act::*;
    // A key and both modifiers can arrive and be released in one slow frame.
    // Read the chord attached to each press, even if all keys are now up.
    for ev in &i.events {
        match ev {
            Event::Key {
                key,
                pressed: true,
                repeat,
                modifiers,
                ..
            } => {
                if let Some(action) = binding(*key, *modifiers, *repeat) {
                    return Some(action);
                }
            }
            Event::Copy => return Some(Copy),
            Event::Cut => return Some(Cut),
            Event::Paste(_) => return Some(Paste),
            _ => {}
        }
    }
    None
}

fn binding(pressed: Key, modifiers: Modifiers, repeat: bool) -> Option<Act> {
    use Act::*;
    use editor::gesture::Tool as T;
    let key = |k| pressed == k;
    if !repeat && !modifiers.any() && key(Key::Z) {
        return Some(Focus);
    }
    if modifiers.alt {
        return (modifiers == Modifiers::ALT && key(Key::ArrowLeft) && !repeat).then_some(Previous);
    }
    if modifiers.command {
        let shift = modifiers.shift;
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

pub(super) fn tapped(ctx: &Context, k: Key) -> bool {
    ctx.input(|i| {
        i.events.iter().any(|event| {
            matches!(
                event, Event::Key { key, pressed: true, repeat: false, modifiers, .. }
                if *key == k && !modifiers.any()
            )
        })
    })
}

impl Desk {
    pub(super) fn keys(&mut self, ctx: &Context) {
        if self.pad_active
            || ctx.input(|i| {
                i.events.iter().any(|e| {
                    matches!(
                        e,
                        Event::PointerMoved(_) | Event::PointerButton { .. } | Event::Touch { .. }
                    )
                })
            })
        {
            self.helm.keyboard = false;
        }
        if self.dialog.is_some()
            || self.menu.is_some()
            || self.wheel.open()
            || self.gesture.active()
            || ctx.wants_keyboard_input()
        {
            return;
        }
        if self.tool == Tool::Select
            && !self.panels.visible(Side::Shapes)
            && ctx.input(|i| {
                i.events.iter().any(|e| {
                    matches!(e, Event::Key { key, pressed:true, modifiers, .. }
                        if (*key == Key::Tab && !modifiers.command && !modifiers.alt)
                        || (!modifiers.any() && matches!(key,
                          Key::ArrowUp | Key::ArrowDown | Key::ArrowLeft | Key::ArrowRight
                          | Key::Enter | Key::R | Key::OpenBracket | Key::CloseBracket | Key::G
                        ))
                    )
                })
            })
        {
            self.helm.keyboard = true;
        }
        if self.order_keys(ctx) {
            return;
        }
        // Directional focus never edits the library. Tab also reaches
        // co-located shapes, background frames and individual bridges.
        if self.tool == Tool::Select && !self.panels.visible(Side::Shapes) {
            let direction = ctx.input_mut(|i| {
                if i.consume_key(Modifiers::SHIFT, Key::Tab) {
                    -1
                } else if i.consume_key(Modifiers::NONE, Key::Tab) {
                    1
                } else {
                    0
                }
            });
            if direction != 0 {
                // egui schedules traversal before Desk sees the key event.
                ctx.memory_mut(|m| m.move_focus(FocusDirection::None));
                self.cycle_target(direction);
                return;
            }
            if tapped(ctx, Key::Enter) {
                ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
                self.activate_target();
                return;
            }
            if tapped(ctx, Key::OpenBracket) || tapped(ctx, Key::CloseBracket) {
                let delta = if tapped(ctx, Key::OpenBracket) { -1 } else { 1 };
                if self.book.single().is_some() {
                    self.cycle_bridge(delta);
                } else {
                    self.book.adjacent(delta);
                    self.audio.cue(Cue::Servo);
                }
                return;
            }
        }
        if tapped(ctx, Key::R) || (self.helm.keyboard && tapped(ctx, Key::Q)) {
            self.launch_wheel(tapped(ctx, Key::Q), self.station_focus());
            return;
        }
        if tapped(ctx, Key::Q) {
            self.launch_wheel(
                true,
                ctx.pointer_hover_pos()
                    .filter(|p| !self.panels.blocks(*p))
                    .unwrap_or(ctx.content_rect().center()),
            );
            return;
        }
        if tapped(ctx, Key::E) {
            self.toggle_dossier(Panel::Properties);
            return;
        }
        if tapped(ctx, Key::M) {
            self.act(if self.view.flat {
                Act::Orbit
            } else {
                Act::Diagram
            });
            return;
        }
        if tapped(ctx, Key::F10) {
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
            if self.helm.keyboard && self.tool == Tool::Select {
                self.pad_back(ctx);
            } else if self.panels.quiet {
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
        if ctx.input(|i| i.modifiers.alt) {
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
        if !big && self.tool == Tool::Select && !ctx.input(|i| i.modifiers.any()) {
            self.steer(delta);
        } else if self.book.selection.is_empty() {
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
    fn voice_toggles_ignore_holds_and_system_shortcuts() {
        for (key, repeat, modifiers, expected) in [
            (Key::F4, false, Modifiers::NONE, true),
            (Key::F3, false, Modifiers::NONE, true),
            (Key::F3, true, Modifiers::NONE, false),
            (Key::F4, false, Modifiers::ALT, false),
        ] {
            let event = Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat,
                modifiers,
            };
            let ctx = Context::default();
            let input = RawInput {
                events: vec![event],
                modifiers,
                ..Default::default()
            };
            // egui derives repeat from the previous frame's set of held keys.
            if repeat {
                let _ = ctx.run(input.clone(), |_| {});
            }
            let _ = ctx.run(input, |ctx| assert_eq!(tapped(ctx, key), expected));
        }
    }

    #[test]
    fn fast_project_shortcut_never_arms_a_note_when_control_is_released() {
        let mut desk = Desk::default();
        let keys = [true, false].map(|pressed| Event::Key {
            key: Key::N,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: if pressed {
                Modifiers::COMMAND | Modifiers::SHIFT
            } else {
                Modifiers::NONE
            },
        });
        let _ = Context::default().run(
            RawInput {
                modifiers: Modifiers::NONE,
                events: keys.to_vec(),
                ..Default::default()
            },
            |ctx| desk.keys(ctx),
        );
        assert!(desk.dialog == Some(Dialog::Name(Name::NewProject)));
        assert!(desk.tool == Tool::Select);
        assert!(binding(Key::Z, Modifiers::NONE, true).is_none());
    }
    #[test]
    fn cycling_on_the_map_never_leaves_keyboard_focus_on_a_hud_button() {
        let ctx = Context::default();
        let mut d = Desk::default();
        d.book.selection.clear();
        for index in [0, 1] {
            let events = [true, false].map(|pressed| Event::Key {
                key: Key::Tab,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: Modifiers::NONE,
            });
            let _ = ctx.run(
                RawInput {
                    events: events.to_vec(),
                    ..Default::default()
                },
                |ctx| {
                    d.keys(ctx);
                    CentralPanel::default().show(ctx, |ui| {
                        let _ = ui.button("HUD");
                    });
                },
            );
            assert!(!ctx.wants_keyboard_input());
            assert_eq!(d.book.single(), Some(d.book.page().nodes[index].id));
        }
    }

    #[test]
    fn keyboard_traces_links_returns_and_opens_actions_without_a_cursor() {
        let mut d = Desk::default();
        let ctx = Context::default();
        let origin = d.book.page().links[0].from;
        d.book.select(origin, false);
        d.frame_page(rect(0., 0., 1280., 720.));
        let event = |d: &mut Desk, e: Event| {
            let _ = ctx.run(
                RawInput {
                    events: vec![e],
                    ..Default::default()
                },
                |ctx| d.keys(ctx),
            );
        };
        let press = |k| Event::Key {
            key: k,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        event(&mut d, press(Key::CloseBracket));
        assert!(d.flight_mode());
        assert_eq!(d.bridge_source(), Some(origin));
        event(&mut d, press(Key::Escape));
        assert_eq!(d.book.single(), Some(origin));
        event(&mut d, press(Key::R));
        assert!(d.wheel.open());
        d.wheel.close();
        event(&mut d, Event::PointerMoved(pos2(265., 320.)));
        assert!(!d.flight_mode());
        assert!(!d.book.can_undo());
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
