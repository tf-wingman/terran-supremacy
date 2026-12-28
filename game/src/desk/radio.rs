//! Text channel and transmission history with the captain.
use super::*;
use crate::voice::Mode;
use comms::Speaker;
use editor::icons::{Icon, icon_button};

impl Desk {
    pub(super) fn chat(&mut self, ui: &mut Ui, r: Rect) {
        if r.height() < 55. {
            return;
        }
        let p = ui.painter().clone();
        let bottom = r.bottom() - 80.;
        let mut history = Rect::from_min_max(r.left_top(), pos2(r.right(), bottom));
        if let Some(mode @ (Mode::Emma | Mode::Text)) = self.comms.voice.mode()
            && history.height() >= 48.
        {
            let row = rect(r.left(), r.top(), r.width(), 44.);
            let end = rect(row.right() - 137., row.top() + 5., 125., 34.);
            let label = if mode == Mode::Emma { "Voice" } else { "Text" };
            let status = format!("{label}  ·  {}", self.comms.voice.status());
            let live = rect(row.left() + 28., row.top(), row.width() - 175., 44.);
            p.circle_filled(row.left_center() + vec2(17., 0.), 3., MINT);
            skin::nameplate(&p, live, &status, 14., skin::ICE);
            line(&p, row.left_bottom(), row.right_bottom(), LINE, 1.);
            if skin::order(ui, end, "End session", Icon::Stop, false)
                .on_hover_text("Disconnect Emma. Keep this transcript and any fleet work.")
                .clicked()
            {
                self.comms.end_session(&mut self.audio);
                self.audio.cue(Cue::Cancel);
                return;
            }
            history.min.y = row.bottom();
        }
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
                    let entry = ui.add(
                        TextEdit::multiline(&mut self.comms.entry)
                            .id(message)
                            .hint_text("Message Emma…")
                            .margin(vec2(8., 6.))
                            .desired_rows(2)
                            .desired_width(f32::INFINITY),
                    );
                    if std::mem::take(&mut self.comms.focus_entry) {
                        entry.request_focus();
                    }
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
