//! Voice controls stay on the desk while drawing, inspecting or reviewing.
use super::*;
use crate::voice::Mode;
use comms::Speaker;
use editor::icons::{Icon, action_button, glyph, icon_button};

impl Desk {
    pub(super) fn voice_icons(&mut self, ui: &mut Ui, start: Pos2) {
        for (i, (mode, icon, tip)) in [
            (Mode::Dictate, Icon::Mic, "Dictate  ·  F3"),
            (Mode::Emma, Icon::Headset, "Talk to Emma  ·  F4"),
        ]
        .into_iter()
        .enumerate()
        {
            let r = rect(start.x + 35. * i as f32, start.y, 31., 29.);
            let active = self.comms.voice.mode() == Some(mode);
            if active {
                let tint = if mode == Mode::Dictate { AMBER } else { MINT };
                outline(ui.painter(), r, tint, 5.);
            }
            if icon_button(
                ui,
                r,
                if active { Icon::Stop } else { icon },
                if active { "Stop microphone" } else { tip },
                active,
                true,
            )
            .clicked()
            {
                self.toggle_voice(mode, ui.ctx());
            }
        }
    }

    fn small_captain(&mut self, ui: &mut Ui, r: Rect) {
        let p = ui.painter().clone();
        p.rect_filled(r.shrink(1.), 0., C::from_rgb(15, 25, 38));
        line(&p, r.left_top(), r.right_top(), LINE, 1.);
        let x = r.left() + 12.;
        let y = r.top() + 10.;
        let picture = rect(x, y, 62., 62.);
        self.avatar.set_brightness(self.audio.brightness());
        self.avatar.paint(
            &p,
            picture,
            self.time as f32,
            self.audio.level(),
            self.audio.listening(),
        );
        let open = ui
            .interact(
                picture,
                ui.make_persistent_id("emma compact"),
                Sense::click(),
            )
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text("Message Emma");
        outline(&p, picture, if open.hovered() { BLUE } else { LINE }, 5.);
        if open.clicked() {
            self.inspect(Panel::Emma)
        }
        let x = x + 73.;
        match self.comms.voice.mode() {
            Some(Mode::Dictate) => text(
                &p,
                pos2(x, y + 11.),
                A::LEFT_CENTER,
                self.dictation_label(),
                13.,
                AMBER,
            ),
            Some(Mode::Emma) => text(
                &p,
                pos2(x, y + 11.),
                A::LEFT_CENTER,
                format!("Emma  ·  {}", self.comms.voice.status()),
                13.,
                MINT,
            ),
            _ => title(
                &p,
                pos2(x, y + 11.),
                A::LEFT_CENTER,
                "Captain Emma",
                16.,
                FG,
            ),
        }
        self.mic_buttons(
            ui,
            Rect::from_min_max(pos2(x - 14., r.top()), r.right_bottom()),
            true,
        )
    }

    pub(super) fn captain(&mut self, ui: &mut Ui, r: Rect) {
        if r.height() < 120. {
            return self.small_captain(ui, r);
        }
        let p = ui.painter().clone();
        let x = r.left() + 14.;
        let top = r.top() + 13.;
        let picture = rect(x, top, 76., 76.);
        let current = self.comms.voice.mode();
        let active = matches!(current, Some(Mode::Dictate | Mode::Emma));
        let tint = if current == Some(Mode::Dictate) {
            AMBER
        } else if active {
            MINT
        } else {
            BLUE
        };
        p.rect_filled(r.shrink(1.), 0., C::from_rgb(15, 25, 38));
        line(&p, r.left_top(), r.right_top(), LINE, 1.);
        let click = ui
            .interact(
                rect(x, top, r.width() - 28., 76.),
                ui.make_persistent_id("open channel"),
                Sense::click(),
            )
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text("Message Emma");
        if click.clicked() {
            self.inspect(Panel::Emma)
        }
        self.avatar.set_brightness(self.audio.brightness());
        self.avatar.paint(
            &p,
            picture,
            self.time as f32,
            self.audio.level(),
            self.audio.listening(),
        );
        outline(
            &p,
            picture,
            if click.hovered() || active {
                tint
            } else {
                LINE
            },
            5.,
        );
        let a = x + 89.;
        title(
            &p,
            pos2(a, top + 12.),
            A::LEFT_CENTER,
            "Captain Emma",
            17.,
            FG,
        );
        glyph(
            &p,
            Icon::Chat,
            pos2(r.right() - 25., top + 12.),
            16.,
            if click.hovered() { FG } else { MUTED },
        );
        let status = if current.is_none() && self.comms.voice.status() == "Off" {
            "Fleet coordinator"
        } else {
            self.comms.voice.status()
        };
        p.circle_filled(
            pos2(a + 3., top + 36.),
            3.,
            if active { tint } else { MUTED },
        );
        text(
            &p,
            pos2(a + 13., top + 36.),
            A::LEFT_CENTER,
            shorten(status, 22),
            13.,
            if active { tint } else { MUTED },
        );
        let intensity = (self.audio.level() * 3.8).clamp(0., 1.);
        let bars = ((r.right() - a - 17.) / 4.).floor() as i32;
        if current == Some(Mode::Dictate) {
            text(
                &p,
                pos2(a, top + 61.),
                A::LEFT_CENTER,
                self.dictation_label(),
                13.,
                AMBER,
            );
        }
        for i in 0..if current == Some(Mode::Dictate) {
            0
        } else {
            bars
        } {
            let wave = if active || intensity > 0. {
                self.time as f32 * 5.
            } else {
                0.
            };
            let amplitude = (0.52 + 0.48 * (i as f32 * 0.37 + wave).sin())
                * (0.7 + (i as f32 * 1.57 - wave * 0.5).cos() * 0.3);
            let h = 1.25 + (4.5 + 10. * intensity) * amplitude;
            let mid = pos2(a + i as f32 * 4., top + 61.);
            line(
                &p,
                mid - vec2(0., h),
                mid + vec2(0., h),
                tint.gamma_multiply(if active { 0.95 } else { 0.52 }),
                1.8,
            );
        }
        self.mic_buttons(ui, r, false)
    }

    fn mic_buttons(&mut self, ui: &mut Ui, r: Rect, small: bool) {
        let x = r.left() + 14.;
        let current = self.comms.voice.mode();
        let tint = if current == Some(Mode::Dictate) {
            AMBER
        } else {
            MINT
        };
        let width = (r.width() - 36.) / 2.;
        for (i, (mode, icon, label, tip)) in [
            (
                Mode::Dictate,
                Icon::Mic,
                "Dictate",
                "Speech to text in the active field or a note  ·  F3",
            ),
            (
                Mode::Emma,
                Icon::Headset,
                if small { "Talk" } else { "Talk to Emma" },
                "Live conversation and editor control  ·  F4",
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let on = current == Some(mode);
            let rect = rect(
                x + (width + 8.) * i as f32,
                r.bottom() - if small { 42. } else { 46. },
                width,
                33.,
            );
            let response = action_button(
                ui,
                rect,
                if on { "Stop" } else { label },
                if on { Icon::Stop } else { icon },
                on.then_some(tint),
            );
            if response.on_hover_text(tip).clicked() {
                self.toggle_voice(mode, ui.ctx())
            }
        }
    }
    pub(super) fn chat(&mut self, ui: &mut Ui, r: Rect) {
        if r.height() < 55. {
            return;
        }
        let p = ui.painter().clone();
        let bottom = r.bottom() - 80.;
        let history = Rect::from_min_max(r.left_top(), pos2(r.right(), bottom));
        ui.scope_builder(
            UiBuilder::new()
                .id_salt("chat")
                .max_rect(history)
                .layout(Layout::top_down(Align::Min)),
            |ui| {
                ui.set_clip_rect(history.intersect(ui.clip_rect()));
                ScrollArea::vertical()
                    .stick_to_bottom(true)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        Frame::NONE
                            .inner_margin(15)
                            .show(ui, |ui| self.chat_history(ui));
                    });
            },
        );
        line(
            &p,
            pos2(r.left(), bottom),
            pos2(r.right(), bottom),
            LINE,
            1.,
        );
        let message = Id::new("message");
        let submit = ui.memory(|m| m.has_focus(message))
            && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
        let start = r.left() + 12.;
        let field = rect(start, bottom + 10., r.width() - 65., 58.);
        ui.scope_builder(UiBuilder::new().max_rect(field), |ui| {
            ui.set_clip_rect(field);
            ScrollArea::vertical()
                .id_salt("draft")
                .max_height(field.height())
                .show(ui, |ui| {
                    ui.add(
                        TextEdit::multiline(&mut self.comms.entry)
                            .id(message)
                            .hint_text("Message Emma…")
                            .margin(vec2(8., 6.))
                            .desired_rows(2)
                            .desired_width(f32::INFINITY),
                    );
                });
        });
        if icon_button(
            ui,
            rect(r.right() - 44., bottom + 8., 32., 31.),
            Icon::Send,
            "Send  ·  Enter",
            true,
            !self.comms.entry.trim().is_empty(),
        )
        .clicked()
            || submit
        {
            self.send_message()
        }
        if icon_button(
            ui,
            rect(r.right() - 44., bottom + 42., 32., 30.),
            Icon::Stop,
            "Interrupt reply",
            false,
            matches!(self.comms.voice.mode(), Some(Mode::Emma | Mode::Text)),
        )
        .clicked()
        {
            self.comms.voice.interrupt(&mut self.audio);
        }
    }

    fn chat_history(&mut self, ui: &mut Ui) {
        ui.set_width(ui.available_width());
        if self.comms.log.is_empty() {
            ui.label(RichText::new("What are we building?").font(font(20.)));
            ui.add_space(4.);
            ui.label("Ask Emma to edit the diagram, research a decision or direct a coding agent.");
            ui.add_space(10.);
            for suggestion in [
                "Explain this diagram",
                "List the technologies in this project",
                "Review the selected items for gaps",
            ] {
                if ui
                    .selectable_label(false, RichText::new(suggestion).color(BLUE))
                    .clicked()
                {
                    self.comms.entry = suggestion.into();
                }
            }
        }
        for (who, s) in &self.comms.log {
            let (label, c) = match who {
                Speaker::You => ("You", FG),
                Speaker::Emma => ("Emma", BLUE),
                Speaker::Transcript => ("Dictation", AMBER),
                Speaker::Sources => ("Web search", MINT),
                Speaker::Error => ("Notice", RED),
                Speaker::Activity => {
                    ui.label(RichText::new(s).size(13.).color(MINT));
                    ui.add_space(6.);
                    continue;
                }
            };
            ui.horizontal(|ui| {
                ui.label(RichText::new(label).font(font(14.)).color(c));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.small_button("Copy").clicked() {
                        ui.ctx().copy_text(s.clone());
                    }
                });
            });
            ui.add(Label::new(s).wrap().selectable(true));
            ui.add_space(9.);
        }
    }
}
