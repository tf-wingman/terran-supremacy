//! The command deck takes input while leaving the live sector visible.
//! Workers and the voice link keep running while orders are open.
use super::*;
use editor::icons::{Icon, glyph};
use skin::*;

const CHOICES: [(&str, Icon, &str); 9] = [
    ("Resume", Icon::Play, "Esc"),
    ("Projects & diagrams", Icon::Pages, "Ctrl K"),
    ("Agent fleet", Icon::Fleet, ""),
    ("Captain Emma", Icon::Headset, ""),
    ("Project operations", Icon::Folder, ""),
    ("Map controls", Icon::Orbit, ""),
    ("View & sound", Icon::Gear, ""),
    ("Flight manual", Icon::Controller, "F1"),
    ("Hide instruments", Icon::Eye, "F10"),
];

impl Desk {
    pub(super) fn command_deck(&mut self, ctx: &Context) {
        let screen = ctx.content_rect();
        let s = (screen.height() / 793.)
            .min(screen.width() / 840.)
            .clamp(0.68, 1.23);
        let x = (screen.width() * 0.084).min(170.);
        let width = (391. * s).min(screen.width() - x * 2.);
        let compact = screen.height() < 475.;
        let h = if compact {
            (screen.height() - 84.) / 9.
        } else {
            47. * s
        };
        let y = if compact {
            65.
        } else {
            (screen.height() - h * 9.) * 0.51
        };
        let n = CHOICES.len();
        let mut pick = None;
        let old = self.panels.command;
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            self.menu = None;
            self.audio.cue(Cue::Cancel);
            return;
        }
        let down = ctx.input(|i| i.num_presses(Key::ArrowDown));
        let up = ctx.input(|i| i.num_presses(Key::ArrowUp));
        self.panels.command = (old + down + n - (up % n)) % n;
        Area::new(Id::new("bridge"))
            .order(Order::Foreground)
            .fade_in(false)
            .movable(false)
            .fixed_pos(screen.min)
            .constrain(false)
            .show(ctx, |ui| {
                ui.set_min_size(screen.size());
                let p = ui.painter().clone();
                let click = ui.interact(screen, ui.make_persistent_id("resume"), Sense::click());
                p.rect_filled(screen, 0., ink(1, 6, 13, 110));
                // The sloped bulkhead falls away into the actual scene.
                let high = x + width + screen.height() * 0.31;
                let line_in = pos2(high, screen.top());
                let line_out = pos2(x + width + 32. * s, screen.bottom());
                ramp(
                    &p,
                    &[screen.left_top(), line_in, line_out, screen.left_bottom()],
                    ink(9, 26, 40, 240),
                    ink(2, 10, 20, 250),
                );
                for (offset, thick, tint) in [
                    (0., 1., STEEL),
                    (8., 2., ICE.gamma_multiply(0.29)),
                    (32., 1., STEEL.gamma_multiply(0.35)),
                ] {
                    let shift = vec2(offset * s, 0.);
                    line(&p, line_in + shift, line_out + shift, tint, thick);
                }
                let size = if compact { 52. } else { 92. * s };
                let logo = Rect::from_center_size(
                    pos2(x + size * 0.5, y - size * 0.77),
                    Vec2::splat(size),
                );
                if let Some(art) = &self.art {
                    p.image(
                        art.crest.id(),
                        logo,
                        Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                        C::WHITE,
                    );
                }
                let letters = logo.right_center() + vec2(14. * s, 0.);
                let title_size = (width - size - 12. * s).min(260. * s) / 7.5;
                title(
                    &p,
                    letters - vec2(0., title_size * 0.48),
                    A::LEFT_CENTER,
                    "TERRAN",
                    title_size * 0.75,
                    GOLD,
                );
                title(
                    &p,
                    letters + vec2(0., title_size * 0.41),
                    A::LEFT_CENTER,
                    "SUPREMACY",
                    title_size,
                    WHITE,
                );
                for (i, (label, icon, key)) in CHOICES.into_iter().enumerate() {
                    let r = rect(x, y + h * i as f32, width, h - 3.);
                    let hit = ui
                        .interact(
                            r,
                            ui.make_persistent_id(("deck", i)),
                            Sense::click() - Sense::focusable_noninteractive(),
                        )
                        .on_hover_cursor(CursorIcon::PointingHand);
                    if hit.hovered() && ctx.input(|i| i.pointer.delta() != Vec2::ZERO) {
                        self.panels.command = i;
                    }
                    if hit.clicked() {
                        pick = Some(i)
                    }
                    let hot = self.panels.command == i;
                    let tint = if hot { GOLD } else { WHITE };
                    let lift = ctx.animate_bool_with_time(
                        hit.id.with("focus"),
                        hot && self.view.motion,
                        0.095,
                    );
                    let offset = vec2(lift * 8. * s, 0.);
                    if hot {
                        blade(&p, r.translate(offset), 11. * s, false, true);
                        line(
                            &p,
                            r.left_top() + vec2(11. * s, 0.) + offset,
                            r.left_bottom() + offset,
                            GOLD,
                            3.5 * s,
                        );
                    } else {
                        line(
                            &p,
                            r.left_bottom(),
                            r.right_bottom(),
                            STEEL.gamma_multiply(0.28),
                            1.,
                        );
                    }
                    let base = r.left_center() + offset;
                    glyph(&p, icon, base + vec2(29. * s, 0.), 22. * s, tint);
                    title(
                        &p,
                        base + vec2(55. * s, 0.),
                        A::LEFT_CENTER,
                        label,
                        18.5 * s,
                        tint,
                    );
                    text(
                        &p,
                        r.right_center() - vec2(16. * s, 0.),
                        A::RIGHT_CENTER,
                        if self.pad_active {
                            if hot { "Cross" } else { "" }
                        } else {
                            key
                        },
                        14. * s,
                        if hot { WHITE } else { MUTED },
                    );
                }
                self.mic_beacon(ui, screen, false);
                if click.clicked() && pick.is_none() {
                    pick = Some(0)
                }
                if !compact {
                    let project = rect(x, y + h * 9. + 22. * s, width, 27. * s);
                    nameplate(&p, project, &self.book.project().name, 17. * s, WHITE);
                    nameplate(
                        &p,
                        project.translate(vec2(0., 24. * s)),
                        &self.book.page().name,
                        15. * s,
                        ICE,
                    );
                    let info = format!(
                        "{}    /    {}",
                        self.net.status(),
                        self.net.runs.iter().filter(|r| r.phase.active()).count()
                    );
                    if self.net.runs.iter().any(|r| r.phase.active()) {
                        let orders = format!("{info} active orders");
                        text(
                            &p,
                            screen.right_bottom() - vec2(38., 34.) * s,
                            A::RIGHT_BOTTOM,
                            orders,
                            14.5 * s,
                            WHITE,
                        );
                    }
                }
            });
        if old != self.panels.command {
            self.audio.cue(Cue::Step)
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter)) {
            pick = Some(self.panels.command)
        }
        if let Some(i) = pick {
            self.menu = None;
            let anchor = pos2(x, y + 50. * s);
            match i {
                1 => self.act(Act::Inventory),
                2 => self.inspect(Panel::Fleet),
                3 => self.inspect(Panel::Emma),
                4 => self.toggle_menu(Menu::File, anchor),
                5 => self.toggle_menu(Menu::View, anchor),
                6 => self.act(Act::Settings),
                7 => self.act(Act::Help),
                8 => {
                    self.panels.close();
                    self.panels.quiet = true;
                    self.show_notice(if self.pad_active {
                        "Instruments hidden. Press Circle to restore."
                    } else {
                        "Instruments hidden. Press F10 or Esc to restore."
                    });
                }
                _ => {}
            }
            self.audio.cue(Cue::Servo);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn context() -> Context {
        let ctx = Context::default();
        let mut fonts = FontDefinitions::default();
        fonts.families.insert(
            FontFamily::Name("Display".into()),
            fonts.families[&FontFamily::Proportional].clone(),
        );
        ctx.set_fonts(fonts);
        ctx
    }
    fn input(events: Vec<Event>) -> RawInput {
        RawInput {
            screen_rect: Some(rect(0., 0., 1280., 720.)),
            events,
            ..Default::default()
        }
    }

    #[test]
    fn row_navigation_wraps_and_consumes_activation_before_the_new_dialog() {
        let ctx = context();
        let mut d = Desk::default();
        d.toggle_menu(Menu::Command, Pos2::ZERO);
        let mut press = |key| {
            // The gamepad sends a press and release in the same input pass.
            let events = [true, false].map(|pressed| Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: Modifiers::NONE,
            });
            let _ = ctx.run(input(events.to_vec()), |ctx| {
                d.popup(ctx);
                assert!(!ctx.input(|i| i.key_pressed(Key::Enter)));
            });
            d.panels.command
        };
        assert_eq!(press(Key::ArrowUp), CHOICES.len() - 1);
        assert_eq!(press(Key::ArrowDown), 0);
        assert_eq!(press(Key::ArrowDown), 1);
        press(Key::Enter);
        assert!(d.menu.is_none() && d.dialog == Some(Dialog::Inventory));
    }

    #[test]
    fn escape_opens_the_deck_for_a_full_frame_and_then_resumes() {
        let ctx = context();
        let mut d = Desk::default();
        d.book.selection.clear();
        for open in [true, false] {
            let event = |pressed| Event::Key {
                key: Key::Escape,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: Modifiers::NONE,
            };
            let _ = ctx.run(input(vec![event(true), event(false)]), |ctx| {
                d.keys(ctx);
                d.popup(ctx);
            });
            assert_eq!(matches!(d.menu, Some((Menu::Command, _))), open);
        }
    }

    #[test]
    fn a_fast_press_release_on_the_sector_name_does_not_close_its_own_menu() {
        let ctx = context();
        let mut d = Desk::default();
        let point = pos2(152., 43.);
        let press = |pressed| Event::PointerButton {
            pos: point,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        let _ = ctx.run(
            input(vec![Event::PointerMoved(point), press(true), press(false)]),
            |ctx| {
                d.toggle_menu(Menu::Pages, pos2(87., 63.));
                d.popup(ctx);
            },
        );
        assert!(matches!(d.menu, Some((Menu::Pages, _))));
        let _ = ctx.run(input(vec![press(true)]), |ctx| d.popup(ctx));
        assert!(d.menu.is_none());
    }
}
