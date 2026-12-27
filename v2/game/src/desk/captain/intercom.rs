//! A fixed pair of switches. The same position always toggles the same
//! channel, including while a modal owns keyboard and pointer focus.
use super::*;

fn switches(
    ui: &mut Ui,
    area: Rect,
    s: f32,
    current: Option<Mode>,
    gamepad: bool,
    can_dictate: bool,
) -> Option<Mode> {
    let w = area.width() * 0.5;
    let mut choice = None;
    for (i, (mode, icon, label, key, help)) in [
        (
            Mode::Emma,
            Icon::Headset,
            "Talk",
            if gamepad { "Create" } else { "F4" },
            "Talk with Emma",
        ),
        (
            Mode::Dictate,
            Icon::Mic,
            "Dictate",
            if gamepad { "R3" } else { "F3" },
            if can_dictate {
                "Dictate to a field or note"
            } else {
                "Save a transcript in Emma's chat"
            },
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let active = current == Some(mode);
        let action = if active { "Stop microphone" } else { help };
        let hint = if gamepad && mode == Mode::Emma {
            "Create / Share"
        } else {
            key
        };
        let r = rect(area.left() + w * i as f32, area.top(), w, area.height()).shrink2(vec2(s, 0.));
        // A keyboard toggle between mouse-down and release must never
        // turn an intended Stop into a fresh microphone session.
        let hit = target(
            ui,
            r,
            ("voice", icon, active),
            format!("{action}  ·  {hint}"),
        );
        hit.widget_info(|| WidgetInfo::labeled(WidgetType::Button, ui.is_enabled(), action));
        let p = ui.painter();
        blade(p, r, 5. * s, active, hit.hovered());
        let tint = if active || hit.hovered() { WHITE } else { ICE };
        let show_label = w >= 82. * s;
        let pos = if show_label {
            r.left_center() + vec2(16., 0.) * s
        } else {
            r.center()
        };
        glyph(
            p,
            if active { Icon::Stop } else { icon },
            pos,
            16. * s,
            tint,
        );
        if show_label {
            title(
                p,
                pos + vec2(12., 0.) * s,
                A::LEFT_CENTER,
                if active { "Stop" } else { label },
                14. * s,
                WHITE,
            );
            if w >= 108. * s {
                text(
                    p,
                    r.right_center() - vec2(9., 0.) * s,
                    A::RIGHT_CENTER,
                    key,
                    11.5 * s,
                    tint,
                );
            }
        }
        if hit.clicked() {
            choice = Some(mode);
        }
    }
    choice
}

impl Desk {
    pub(in crate::desk) fn dialog_mic(&mut self, ui: &mut Ui, can_dictate: bool) {
        // Keep both buttons inside egui's modal focus boundary. Narrow
        // reports also need room for the assignment state in this row.
        let width = match ui.available_width() {
            w if w >= 486. => 222.,
            w if w >= 390. && !matches!(self.dialog, Some(Dialog::Report(_))) => 170.,
            _ => 72.,
        };
        let (r, _) = ui.allocate_exact_size(vec2(width, 30.), Sense::hover());
        self.voice_switches(ui, r, 1., can_dictate);
    }

    pub(super) fn voice_switches(&mut self, ui: &mut Ui, r: Rect, s: f32, can_dictate: bool) {
        if let Some(mode) = switches(
            ui,
            r,
            s,
            self.comms.voice.mode(),
            self.pad_active,
            can_dictate,
        ) {
            if mode == Mode::Dictate {
                self.restore_dictation_field(ui.ctx());
            }
            self.toggle_voice(mode, ui.ctx());
            if self.dialog.is_some() && self.comms.voice.mode() == Some(Mode::Dictate) {
                self.keep_dialog_caret(ui.ctx());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_voice_switch_toggles_its_own_channel_and_a_stale_stop_cannot_start_it() {
        let ctx = Context::default();
        let mut fonts = FontDefinitions::default();
        fonts.families.insert(
            FontFamily::Name("Display".into()),
            fonts.families[&FontFamily::Proportional].clone(),
        );
        ctx.set_fonts(fonts);
        let frame = |width: f32, slot: usize, active: Option<Mode>, pressed: Option<bool>| {
            let r = rect(20., 20., width, 30.);
            let point = r.left_center() + vec2(width * (0.25 + 0.5 * slot as f32), 0.);
            let mut events = vec![Event::PointerMoved(point)];
            if let Some(pressed) = pressed {
                events.push(Event::PointerButton {
                    pos: point,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                });
            }
            let mut choice = None;
            let _ = ctx.run(
                RawInput {
                    events,
                    focused: true,
                    ..Default::default()
                },
                |ctx| {
                    CentralPanel::default().show(ctx, |ui| {
                        choice = switches(ui, r, 1., active, false, true);
                    });
                },
            );
            choice
        };
        for width in [72., 170., 222.] {
            for (slot, mode) in [Mode::Emma, Mode::Dictate].into_iter().enumerate() {
                for active in [None, Some(mode)] {
                    frame(width, slot, active, None);
                    assert_eq!(frame(width, slot, active, Some(true)), None);
                    assert_eq!(frame(width, slot, active, Some(false)), Some(mode));
                }
                frame(width, slot, Some(mode), Some(true));
                assert_eq!(frame(width, slot, None, Some(false)), None);
            }
        }
    }
}
