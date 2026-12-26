//! One Realtime connection for the entire editor. Dictation has no command
//! channel. A model cannot enter the human approval path.
use super::*;
use crate::voice::{self, Mode, Voice};
use editor::commands::{self, Effect};
use inspector::Property;
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Speaker {
    You,
    Emma,
    Transcript,
    Sources,
    Activity,
    Error,
}

#[derive(Default)]
pub(super) struct Comms {
    pub voice: Voice,
    pub log: VecDeque<(Speaker, String)>,
    pub entry: String,
    tools: HashMap<String, (String, &'static str)>,
    destination: Option<Target>,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Target {
    Property(KeyId, Property),
    Note(KeyId),
    Entry,
    Name,
    Direction,
    Search,
    Inventory,
}

impl Comms {
    fn push(&mut self, speaker: Speaker, text: impl Into<String>) {
        let text = text.into();
        // A browser session can generate dozens of calls in a single turn.
        if speaker == Speaker::Activity
            && self
                .log
                .back()
                .is_some_and(|(who, message)| *who == speaker && message == &text)
        {
            return;
        }
        if self.log.len() == 100 {
            self.log.pop_front();
        }
        self.log.push_back((speaker, text));
    }
}

fn append(s: &mut String, words: &str) {
    if !s.is_empty() && !s.ends_with(char::is_whitespace) {
        s.push(' ')
    }
    s.push_str(words.trim());
}
fn note(book: &mut Book, id: KeyId, kind: Property, transcript: &str) -> Result<(), String> {
    let d = book.page();
    if d.locked(id) {
        return Err("This item is locked.".into());
    }
    if d.node(id).is_none() && d.link(id).is_none() {
        return Err("The dictation target changed.".into());
    }
    book.edit(|b| {
        if let Some(n) = b.page_mut().nodes.iter_mut().find(|n| n.id == id) {
            append(
                match kind {
                    Property::Label => &mut n.label,
                    Property::Stack => &mut n.stack,
                    Property::Notes => &mut n.note,
                },
                transcript,
            );
        } else if let Some(l) = b.page_mut().links.iter_mut().find(|l| l.id == id) {
            append(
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

impl Desk {
    fn target(&self, ctx: &Context) -> Target {
        match self.dialog {
            Some(Dialog::Name(_)) => return Target::Name,
            Some(Dialog::Plan) => return Target::Direction,
            Some(Dialog::Inventory) => return Target::Inventory,
            _ => {}
        }
        let focused = ctx.memory(|m| m.focused());
        if focused == Some(Id::new("shape search")) {
            return Target::Search;
        }
        if focused == Some(Id::new("message")) {
            return Target::Entry;
        }
        if let Some(id) = self.book.single() {
            for property in [Property::Label, Property::Stack, Property::Notes] {
                if focused == Some(Id::new((id, property))) {
                    return Target::Property(id, property);
                }
            }
            if let Some(Target::Property(previous, p)) = self.comms.destination
                && previous == id
                && self.comms.voice.mode() == Some(Mode::Dictate)
            {
                return Target::Property(id, p);
            }
            return Target::Property(id, Property::Notes);
        }
        Target::Note(self.book.page().id)
    }

    fn dictate(&mut self, ctx: &Context, s: &str) -> Result<(), String> {
        let target = self.comms.destination.unwrap_or_else(|| self.target(ctx));
        if self.gesture.active() {
            return Err("Finish dragging before dictating.".into());
        }
        let widget = match target {
            Target::Property(id, p) => Some(Id::new((id, p))),
            Target::Entry => Some(Id::new("message")),
            Target::Direction => Some(Id::new("direction")),
            Target::Search => Some(Id::new("shape search")),
            Target::Name => Some(Id::new("name field")),
            Target::Inventory => Some(Id::new("inventory search")),
            Target::Note(_) => None,
        };
        if let Some(id) = widget
            && ctx.memory(|m| m.has_focus(id))
        {
            ctx.input_mut(|input| input.events.push(Event::Text(format!("{} ", s.trim()))));
            return Ok(());
        }
        match target {
            Target::Property(id, p) => note(&mut self.book, id, p, s)?,
            Target::Note(page) if self.book.page().id == page => {
                let mut n = Node::new(Kind::Note, self.view.center.x, self.view.center.y);
                n.note = s.trim().into();
                let id = n.id;
                self.book.add(n)?;
                self.comms.destination = Some(Target::Property(id, Property::Notes));
            }
            Target::Name if matches!(self.dialog, Some(Dialog::Name(_))) => {
                append(&mut self.field, s)
            }
            Target::Inventory if self.dialog == Some(Dialog::Inventory) => {
                append(&mut self.field, s)
            }
            Target::Direction if self.dialog == Some(Dialog::Plan) => {
                append(&mut self.review.direction, s)
            }
            Target::Entry => append(&mut self.comms.entry, s),
            Target::Search => append(&mut self.search, s),
            _ => return Err("The dictation target changed.".into()),
        }
        Ok(())
    }

    pub(super) fn toggle_voice(&mut self, mode: Mode, ctx: &Context) {
        let current = self.comms.voice.mode();
        if current == Some(mode) {
            if mode == Mode::Emma {
                // Stop microphone capture and preserve this text conversation.
                self.comms.voice.start(Mode::Text, &mut self.audio);
            } else {
                self.comms.voice.stop(&mut self.audio)
            }
            self.audio.cue(Cue::Cancel)
        } else {
            if mode == Mode::Dictate {
                self.comms.destination = Some(self.target(ctx));
            }
            self.comms.voice.start(mode, &mut self.audio);
            self.audio.cue(Cue::Confirm)
        }
    }

    pub(super) fn send_message(&mut self) {
        let message = std::mem::take(&mut self.comms.entry);
        let message = message.trim();
        if message.is_empty() {
            return;
        }
        self.comms.push(Speaker::You, message);
        self.comms.voice.say(message.to_owned(), &mut self.audio);
        self.audio.cue(Cue::Servo)
    }

    fn editor_context(&self) -> String {
        if !matches!(self.comms.voice.mode(), Some(Mode::Emma | Mode::Text)) {
            return String::new();
        }
        let page = self.book.page();
        let selection = self
            .book
            .selection
            .iter()
            .take(16)
            .map(|&id| {
                let label = page
                    .node(id)
                    .map(|n| &n.label)
                    .or_else(|| page.link(id).map(|l| &l.label));
                json!({"id":id,"label":label})
            })
            .collect::<Vec<_>>();
        json!({
            "project":self.book.project().name,"diagram":page.name,
            "diagram_id":page.id,"locked":page.locked,"revision":self.book.data.revision,
            "selection":selection,"selected_count":self.book.selection.len(),
            "panel":format!("{:?}",self.panel),"nodes":page.nodes.len(),"links":page.links.len(),
            "view":if self.view.flat{"flat"}else{"orbit"},
            "editing":self.book.serial,"save":self.net.status()
        })
        .to_string()
    }

    pub(super) fn poll_voice(&mut self, ctx: &Context) {
        if self.comms.voice.mode() == Some(Mode::Dictate) {
            let target = self.target(ctx);
            if ctx.wants_keyboard_input()
                || !matches!(self.comms.destination, Some(Target::Entry | Target::Search))
                || self.dialog.is_some()
            {
                self.comms.destination = Some(target);
            }
        }
        let context = self.editor_context();
        for event in self.comms.voice.poll(&mut self.audio, &context) {
            match event {
                voice::Event::User(s) => self.comms.push(Speaker::You, s),
                voice::Event::Emma(s) => self.comms.push(Speaker::Emma, s),
                voice::Event::Dictation(s) => {
                    self.comms.push(Speaker::Transcript, &s);
                    if let Err(error) = self.dictate(ctx, &s) {
                        self.show_notice(format!("{error} Transcript saved in Emma."));
                    }
                }
                voice::Event::Call { id, name, args } => {
                    let result = self.command(&id, &name, args);
                    match result {
                        Ok(None) => (),
                        Ok(Some(value)) => self.comms.voice.answer(id, value),
                        Err(error) => {
                            self.comms.push(Speaker::Error, &error);
                            self.comms.voice.answer(id, json!({"error":error}));
                        }
                    }
                }
                voice::Event::Error(e) => {
                    self.comms.push(Speaker::Error, &e);
                    self.show_notice(e)
                }
            }
        }
    }

    fn command(&mut self, id: &str, name: &str, args: Value) -> Result<Option<Value>, String> {
        if self.gesture.active()
            || matches!(
                self.dialog,
                Some(Dialog::Delete(_) | Dialog::Discard | Dialog::Name(_) | Dialog::Plan)
            )
        {
            return Err("The operator is editing. Wait until they finish.".into());
        }
        let page = self.book.page().id;
        let serial = self.book.serial;
        let effect = commands::apply(&mut self.book, &self.net.runs, name, args)?;
        if page != self.book.page().id {
            self.fit = true;
            self.tool = Tool::Select;
            self.menu = None;
            self.dialog = None;
            self.audio.cue(Cue::Servo)
        }
        if self.book.serial != serial {
            self.fit |= matches!(name, "add_node" | "update" | "edit");
            self.audio.cue(Cue::Dock)
        }
        let result = match effect {
            Effect::Reply(value) => value,
            Effect::Navigate(target) => {
                self.menu = None;
                self.dialog = None;
                match target.as_str() {
                    "properties" => self.inspect(Panel::Properties),
                    "emma" => self.inspect(Panel::Emma),
                    "fleet" => self.inspect(Panel::Fleet),
                    "fit" => self.execute(Act::Fit)?,
                    "orbit" => self.execute(Act::Orbit)?,
                    "flat" => self.execute(Act::Diagram)?,
                    "reload" if self.net.synced(&self.book) => self.net.reload(),
                    "reload" => return Err("Wait for edits to save before reloading.".into()),
                    "help" => self.execute(Act::Help)?,
                    _ => return Err("Unknown editor view.".into()),
                }
                json!({"opened":target})
            }
            Effect::Plan {
                provider,
                all,
                instruction,
            } => {
                self.start_plan(provider, all, instruction)?;
                self.comms
                    .push(Speaker::Activity, format!("Requested a {provider:?} plan"));
                json!({"queued":true,"state":"Waiting for host. Check Fleet for status. Human approval required."})
            }
            Effect::Show(id) => {
                self.show_run(id);
                json!({"displayed":id})
            }
            Effect::Cancel(id) => {
                self.net.cancel(id);
                self.audio.cue(Cue::Cancel);
                json!({"cancellation_requested":id})
            }
            Effect::Tool { path, args } => {
                let token = KeyId::now_v7().to_string();
                self.comms.tools.insert(token.clone(), (id.into(), path));
                let action = match path {
                    "/api/file" => "Reading release code",
                    "/api/browser" => "Testing the local preview",
                    _ => "Searching public sources",
                };
                self.comms.push(Speaker::Activity, action);
                self.net.tool(token, path, args);
                return Ok(None);
            }
        };
        Ok(Some(result))
    }

    pub(super) fn tool_reply(&mut self, token: String, result: Result<String, String>) {
        let Some((call, path)) = self.comms.tools.remove(&token) else {
            return;
        };
        let value = match result {
            Ok(text) => {
                if path == "/api/search" {
                    self.comms.push(Speaker::Sources, &text)
                }
                json!({"result":text})
            }
            Err(message) => {
                self.comms.push(Speaker::Error, &message);
                json!({"error":message})
            }
        };
        self.comms.voice.answer(call, value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn repeated_activity_has_one_line_per_turn() {
        let mut c = Comms::default();
        for _ in 0..10 {
            c.push(Speaker::Activity, "Testing the local preview");
        }
        c.push(Speaker::Emma, "All checks passed.");
        c.push(Speaker::You, "Try again");
        c.push(Speaker::Activity, "Testing the local preview");
        c.push(Speaker::Activity, "Reading release code");
        assert_eq!(c.log.len(), 5);
    }

    #[test]
    fn attaching_dictation_respects_locks_and_link_notes() {
        let mut book = Book::new(station::examples::library());
        let link = book.page().links[0].clone();
        note(
            &mut book,
            link.id,
            Property::Notes,
            "Recheck authentication",
        )
        .unwrap();
        assert!(
            book.page()
                .link(link.id)
                .unwrap()
                .note
                .ends_with("Recheck authentication")
        );
        book.selection = vec![link.id];
        book.lock(false, true).unwrap();
        assert!(note(&mut book, link.id, Property::Label, "no").is_err());
        assert_eq!(book.page().links[0].label, link.label);
    }
    #[test]
    fn a_voice_action_can_edit_but_never_approve_or_interrupt_a_confirmation() {
        let mut desk = Desk::default();
        let n = desk.book.page().nodes.len();
        desk.command(
            "a",
            "add_node",
            json!({"kind":"Worker","label":"New worker"}),
        )
        .unwrap();
        assert_eq!(desk.book.page().nodes.len(), n + 1);
        desk.command("b", "navigate", json!({"target":"flat"}))
            .unwrap();
        assert!(desk.view.flat);
        assert!(desk.command("c", "approve", json!({})).is_err());
        desk.dialog(Dialog::Delete(false));
        assert!(
            desk.command("d", "edit", json!({"action":"delete"}))
                .is_err()
        );
        assert_eq!(desk.book.page().nodes.len(), n + 1);
    }
}
