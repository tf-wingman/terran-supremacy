//! Speech can arrive after the operator changes selection, opens a dialog,
//! or starts a fresh recording. Bind each audio segment to a stable recipient.
//! Unknown or expired bindings remain copyable in the conversation.
use super::*;
use egui::text::{CCursor, CCursorRange};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Target {
    Property(KeyId, Property),
    Note(KeyId),
    Entry(u64),
    Name(u64),
    Direction(u64),
    Search,
    Inventory(u64),
    History,
}

#[derive(Default)]
pub(super) struct Destinations {
    serial: u64,
    bindings: VecDeque<(u64, Target)>,
    dialog: u64,
    after_header: Option<(Target, Id)>,
    pub(super) draft: u64,
}

impl Destinations {
    fn bind(&mut self, target: Target) -> u64 {
        if let Some(&(token, current)) = self.bindings.back()
            && target == current
        {
            return token;
        }
        self.serial += 1;
        self.bindings.push_back((self.serial, target));
        if self.bindings.len() > 256 {
            self.bindings.pop_front();
        }
        self.serial
    }

    fn lookup(&self, token: u64) -> Option<Target> {
        self.bindings
            .iter()
            .rev()
            .find(|(id, _)| *id == token)
            .map(|(_, t)| *t)
    }
}

impl Desk {
    pub(in crate::desk) fn new_voice_form(&mut self) {
        self.comms.targets.dialog += 1;
        self.comms.targets.after_header = None;
    }

    // Clicking a microphone counts as clicking outside the text field.
    // Restore the caret before selecting where the first phrase belongs.
    pub(in crate::desk) fn restore_dictation_field(&self, ctx: &Context) {
        if self.dialog.is_some() {
            return;
        }
        let fields = [Property::Label, Property::Stack, Property::Notes];
        let item = self.book.single();
        ctx.memory_mut(|m| {
            if m.focused().is_some() {
                return;
            }
            let properties = item
                .into_iter()
                .flat_map(|id| fields.map(|p| Id::new((id, p))));
            let mut targets = [Id::new("message"), Id::new("shape search")]
                .into_iter()
                .chain(properties);
            if let Some(id) = targets.find(|id| m.had_focus_last_frame(*id)) {
                m.request_focus(id);
            }
        });
    }

    // Modal fields render *after* the switches. Wait until the next pass
    // and restore only if the same form is still receiving speech.
    pub(in crate::desk) fn keep_dialog_caret(&mut self, ctx: &Context) {
        let target = self.target(ctx);
        let field = match target {
            Target::Name(_) => Id::new("name field"),
            Target::Direction(_) => Id::new("direction"),
            Target::Inventory(_) => Id::new("inventory search"),
            _ => return,
        };
        self.comms.targets.after_header = ctx
            .memory(|m| m.has_focus(field))
            .then_some((target, field));
    }

    fn target(&self, ctx: &Context) -> Target {
        let form = self.comms.targets.dialog;
        match self.dialog {
            Some(Dialog::Name(_)) => return Target::Name(form),
            Some(Dialog::Plan) => return Target::Direction(form),
            Some(Dialog::Inventory) => return Target::Inventory(form),
            Some(_) => return Target::History,
            None => {}
        }
        let focused = ctx.memory(|m| m.focused());
        if focused == Some(Id::new("shape search")) {
            return Target::Search;
        }
        if focused == Some(Id::new("message")) {
            return Target::Entry(self.comms.targets.draft);
        }
        if let Some((id, _)) = self.draft_subject() {
            return Target::Property(id, Property::Notes);
        }
        if let Some(id) = self.book.single() {
            if self.book.page().locked(id) {
                return Target::History;
            }
            for p in [Property::Label, Property::Stack, Property::Notes] {
                if focused == Some(Id::new((id, p))) {
                    return Target::Property(id, p);
                }
            }
            if let Some((_, Target::Property(previous, p))) = self.comms.targets.bindings.back()
                && *previous == id
                && self.comms.voice.mode() == Some(Mode::Dictate)
            {
                return Target::Property(id, *p);
            }
            return Target::Property(id, Property::Notes);
        }
        if self.book.page().locked {
            return Target::History;
        }
        Target::Note(self.book.page().id)
    }

    pub(super) fn set_voice_target(&mut self, ctx: &Context) {
        let target = self.target(ctx);
        if let Some((form, field)) = self.comms.targets.after_header.take()
            && form == target
            && ctx.memory(|m| m.focused().is_none())
        {
            ctx.memory_mut(|m| m.request_focus(field));
        }
        let token = self.comms.targets.bind(target);
        self.comms.voice.set_target(token);
    }

    pub(in crate::desk) fn dictation_label(&self) -> String {
        match self
            .comms
            .targets
            .bindings
            .back()
            .map(|(_, target)| *target)
        {
            Some(Target::Property(id, property)) => {
                if let Some((_, kind)) = self.draft_subject().filter(|(draft, _)| *draft == id) {
                    return format!("New {kind} · Notes");
                }
                let d = self.book.page();
                let label = d
                    .node(id)
                    .map(|n| n.label.as_str())
                    .or_else(|| d.link(id).map(|e| e.label.as_str()))
                    .filter(|s| !s.is_empty())
                    .unwrap_or("Selection");
                let field = match property {
                    Property::Label => "Label",
                    Property::Notes => "Notes",
                    Property::Stack => "Tech",
                };
                format!("{} · {field}", shorten(label, 13))
            }
            Some(Target::Entry(_)) => "Message Emma".into(),
            Some(Target::Name(_)) => "Name".into(),
            Some(Target::Direction(_)) => "Plan instructions".into(),
            Some(Target::Inventory(_)) => "Project search".into(),
            Some(Target::Search) => "Shape search".into(),
            Some(Target::Note(_)) => "New canvas note".into(),
            _ => "Transcript only".into(),
        }
    }

    pub(super) fn dictate(&mut self, ctx: &Context, token: u64, words: &str) -> Result<(), String> {
        let old = "The dictation target changed.";
        let target = self.comms.targets.lookup(token).ok_or(old)?;
        if words.trim().is_empty() {
            return Ok(());
        }
        if self.gesture.active() {
            return Err("Finish dragging before dictating.".into());
        }
        let form = self.comms.targets.dialog;
        match target {
            Target::Property(id, p) => {
                if p == Property::Notes
                    && let Some(buffer) = self.draft_notes(id)
                {
                    insert(ctx, Id::new((id, p)), buffer, words);
                    self.show_notice("Note on preview. Confirm to save.");
                    return Ok(());
                }
                let before = self.book.serial;
                note(&mut self.book, ctx, id, p, words)?;
                self.property_dictated(before);
            }
            Target::Note(page) if self.book.page().id == page && self.book.single().is_none() => {
                let mut n = Node::new(Kind::Note, self.view.center.x, self.view.center.y);
                n.note = words.trim().into();
                let id = n.id;
                self.book.add(n)?;
                // Consecutive phrases started before the first result arrived
                // belong in a single free note.
                if let Some((_, destination)) = self
                    .comms
                    .targets
                    .bindings
                    .iter_mut()
                    .find(|(t, _)| *t == token)
                {
                    *destination = Target::Property(id, Property::Notes);
                }
            }
            Target::Name(epoch)
                if epoch == form && matches!(self.dialog, Some(Dialog::Name(_))) =>
            {
                insert(ctx, Id::new("name field"), &mut self.field, words)
            }
            Target::Inventory(epoch) if epoch == form && self.dialog == Some(Dialog::Inventory) => {
                insert(ctx, Id::new("inventory search"), &mut self.field, words)
            }
            Target::Direction(epoch) if epoch == form && self.dialog == Some(Dialog::Plan) => {
                insert(ctx, Id::new("direction"), &mut self.review.direction, words)
            }
            Target::Entry(draft) if draft == self.comms.targets.draft => {
                insert(ctx, Id::new("message"), &mut self.comms.entry, words)
            }
            Target::Search => insert(ctx, Id::new("shape search"), &mut self.search, words),
            Target::History => return Err("No editable field.".into()),
            _ => return Err(old.into()),
        }
        Ok(())
    }
}

// Edit the bound buffer directly. A global text event could reach a different
// widget if a click, Tab or dialog change is processed in this same frame.
fn insert(ctx: &Context, widget: Id, buffer: &mut String, words: &str) {
    let mut state = ctx
        .memory(|m| m.has_focus(widget))
        .then(|| TextEdit::load_state(ctx, widget))
        .flatten();
    let count = buffer.chars().count();
    let range = state
        .as_ref()
        .and_then(|s| s.cursor.char_range())
        .map(|r| r.as_sorted_char_range())
        .unwrap_or(count..count);
    let offset = |i: usize| {
        buffer
            .char_indices()
            .nth(i)
            .map_or(buffer.len(), |(n, _)| n)
    };
    let start = offset(range.start);
    let end = offset(range.end);
    let mut text = String::new();
    if start > 0
        && !buffer[..start].ends_with(char::is_whitespace)
        && !words.trim().starts_with([',', '.', '?', '!'])
    {
        text.push(' ');
    }
    text.push_str(words.trim());
    if end < buffer.len() && buffer[end..].starts_with(char::is_alphanumeric) {
        text.push(' ');
    }
    buffer.replace_range(start..end, &text);
    if let Some(mut state) = state.take() {
        let caret = range.start.min(count) + text.chars().count();
        state
            .cursor
            .set_char_range(Some(CCursorRange::one(CCursor::new(caret))));
        state.store(ctx, widget);
    }
}

fn note(
    book: &mut Book,
    ctx: &Context,
    id: KeyId,
    kind: Property,
    transcript: &str,
) -> Result<(), String> {
    let d = book.page();
    if d.locked(id) {
        return Err("This item is locked.".into());
    }
    if d.node(id).is_none() && d.link(id).is_none() {
        return Err("The dictation target changed.".into());
    }
    let widget = Id::new((id, kind));
    book.edit(|b| {
        if let Some(n) = b.page_mut().nodes.iter_mut().find(|n| n.id == id) {
            insert(
                ctx,
                widget,
                match kind {
                    Property::Label => &mut n.label,
                    Property::Stack => &mut n.stack,
                    Property::Notes => &mut n.note,
                },
                transcript,
            );
        } else if let Some(l) = b.page_mut().links.iter_mut().find(|l| l.id == id) {
            insert(
                ctx,
                widget,
                if kind == Property::Label {
                    &mut l.label
                } else {
                    &mut l.note
                },
                transcript,
            );
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_click_on_dictate_keeps_the_label_instead_of_rerouting_to_notes() {
        let ctx = Context::default();
        let mut desk = Desk::default();
        let id = desk.book.single().unwrap();
        let field = Id::new((id, Property::Label));
        let notes = desk.book.page().node(id).unwrap().note.clone();
        let _ = ctx.run(RawInput::default(), |ctx| {
            ctx.memory_mut(|m| m.request_focus(field));
        });
        let _ = ctx.run(RawInput::default(), |ctx| {
            ctx.memory_mut(|m| m.surrender_focus(field));
            desk.restore_dictation_field(ctx);
            desk.set_voice_target(ctx);
            assert_eq!(desk.target(ctx), Target::Property(id, Property::Label));
            desk.dictate(ctx, desk.comms.targets.serial, "Spoken")
                .unwrap();
        });
        let node = desk.book.page().node(id).unwrap();
        assert!(node.label.ends_with("Spoken"));
        assert_eq!(node.note, notes);
    }

    #[test]
    fn a_modal_voice_click_restores_its_field_only_in_the_same_form() {
        let ctx = Context::default();
        let mut desk = Desk::default();
        let field = Id::new("name field");
        for reopen in [false, true] {
            desk.dialog(Dialog::Name(Name::NewPage));
            ctx.memory_mut(|m| m.request_focus(field));
            desk.keep_dialog_caret(&ctx);
            ctx.memory_mut(|m| m.surrender_focus(field));
            if reopen {
                desk.dialog(Dialog::Name(Name::NewPage));
            }
            desk.set_voice_target(&ctx);
            assert_eq!(ctx.memory(|m| m.has_focus(field)), !reopen);
        }
    }

    #[test]
    fn dictating_during_a_move_keeps_the_cell_and_undoes_the_move_separately() {
        let ctx = Context::default();
        let mut d = Desk::default();
        d.frame_page(rect(0., 0., 1280., 720.));
        let original = d.book.page().clone();
        let id = d.book.single().unwrap();
        d.start_move();
        d.order_command(PadAction::Step(Vec2::UP));
        let point = d.station_focus();
        d.set_voice_target(&ctx);
        d.dictate(&ctx, d.comms.targets.serial, "Keep this note")
            .unwrap();
        let _ = ctx.run(
            RawInput {
                focused: true,
                ..Default::default()
            },
            |ctx| {
                d.check_order(ctx, &Pad::default());
            },
        );
        assert!(d.ordering());
        assert_eq!(d.station_focus(), point);
        assert!(
            d.helm
                .moving_preview()
                .unwrap()
                .node(id)
                .unwrap()
                .note
                .ends_with("Keep this note")
        );
        let with_note = d.book.page().clone();
        d.order_command(PadAction::Activate);
        assert!(!d.ordering());
        d.book.undo(false).unwrap();
        assert_eq!(d.book.page(), &with_note);
        d.book.undo(false).unwrap();
        assert_eq!(d.book.page(), &original);
    }

    #[test]
    fn construction_dictation_stays_with_its_preview_until_confirmation_or_cancel() {
        let ctx = Context::default();
        for tool in [Tool::Connect, Tool::Place(Kind::Server)] {
            let mut d = Desk::default();
            d.frame_page(rect(0., 0., 1280., 720.));
            let before = d.book.page().clone();
            d.start_order(tool, station::LinkKind::Bridge);
            d.set_voice_target(&ctx);
            let discarded = d.comms.targets.serial;
            d.dictate(&ctx, discarded, "Canceled").unwrap();
            d.order_command(PadAction::Back);
            assert_eq!(&before, d.book.page());
            assert!(!d.book.can_undo());
            d.start_order(tool, station::LinkKind::Bridge);
            if tool == Tool::Connect {
                d.order_command(PadAction::Next);
            }
            let (id, _) = d.draft_subject().unwrap();
            d.set_voice_target(&ctx);
            assert!(d.dictation_label().starts_with("New "));
            let current = d.comms.targets.serial;
            assert!(d.dictate(&ctx, discarded, "Expired").is_err());
            d.dictate(&ctx, current, "Use a").unwrap();
            d.dictate(&ctx, current, "queue").unwrap();
            assert_eq!(&before, d.book.page());
            assert!(!d.book.can_undo());
            d.order_command(PadAction::Activate);
            assert_eq!(d.book.single(), Some(id));
            assert!(d.notice.contains("with notes"));
            let note_of = |d: &Desk| {
                let p = d.book.page();
                p.node(id)
                    .map(|n| n.note.clone())
                    .unwrap_or_else(|| p.link(id).unwrap().note.clone())
            };
            assert_eq!(note_of(&d), "Use a queue");
            d.dictate(&ctx, current, "for jobs").unwrap();
            assert_eq!(note_of(&d), "Use a queue for jobs");
            for _ in 0..2 {
                d.book.undo(false).unwrap();
            }
            assert_eq!(d.book.page(), &before);
        }
    }

    #[test]
    fn a_late_transcript_never_follows_selection_to_another_item() {
        let ctx = Context::default();
        let mut desk = Desk::default();
        let origin = desk.book.single().unwrap();
        let next = desk.book.page().links[0].clone();
        desk.set_voice_target(&ctx);
        let first = desk.comms.targets.serial;
        desk.set_voice_target(&ctx);
        assert_eq!(desk.comms.targets.serial, first);
        desk.book.select(next.id, false);
        desk.set_voice_target(&ctx);
        let second = desk.comms.targets.serial;
        desk.dictate(&ctx, second, "HTTPS").unwrap();
        desk.dictate(&ctx, first, "Validate requests").unwrap();
        let page = desk.book.page();
        assert!(
            page.node(origin)
                .unwrap()
                .note
                .ends_with("Validate requests")
        );
        assert!(page.link(next.id).unwrap().note.ends_with("HTTPS"));
        desk.book.lock(false, true).unwrap();
        assert!(desk.dictate(&ctx, second, "no").is_err());
        assert!(desk.dictate(&ctx, 0, "ambiguous").is_err());
        assert!(
            desk.book
                .page()
                .link(next.id)
                .unwrap()
                .note
                .ends_with("HTTPS")
        );
    }

    #[test]
    fn reopened_dialog_rejects_late_results_from_previous_form() {
        let ctx = Context::default();
        let mut desk = Desk::default();
        desk.dialog(Dialog::Name(Name::NewPage));
        desk.set_voice_target(&ctx);
        let first = desk.comms.targets.serial;
        desk.dialog(Dialog::Name(Name::NewPage));
        assert!(desk.dictate(&ctx, first, "Wrong name").is_err());
        assert!(desk.field.is_empty());
    }

    #[test]
    fn consecutive_phrases_create_just_one_canvas_note() {
        let ctx = Context::default();
        let mut desk = Desk::default();
        desk.book.selection.clear();
        let before = desk.book.page().nodes.len();
        desk.set_voice_target(&ctx);
        let token = desk.comms.targets.serial;
        desk.dictate(&ctx, token, "Use Rust.").unwrap();
        desk.dictate(&ctx, token, "Use Axum.").unwrap();
        assert_eq!(desk.book.page().nodes.len(), before + 1);
        assert_eq!(
            desk.book.page().nodes.last().unwrap().note,
            "Use Rust. Use Axum."
        );
    }

    #[test]
    fn voice_replaces_selected_characters_and_advances_the_caret() {
        let ctx = Context::default();
        let id = Id::new("unicode");
        let mut text = String::from("Đơn hàng");
        let _ = ctx.run(RawInput::default(), |ctx| {
            ctx.memory_mut(|m| m.request_focus(id));
            let mut state = egui::text_edit::TextEditState::default();
            state
                .cursor
                .set_char_range(Some(CCursorRange::two(CCursor::new(4), CCursor::new(8))));
            state.store(ctx, id);
            insert(ctx, id, &mut text, "vị");
            insert(ctx, id, &mut text, "mới");
        });
        assert_eq!(text, "Đơn vị mới");
    }
}
