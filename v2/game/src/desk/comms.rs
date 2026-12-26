//! One Realtime connection for the entire editor. Dictation has no command
//! channel. A model cannot enter the human approval path.
mod dictation;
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
    targets: dictation::Destinations,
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

impl Desk {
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
            self.comms.voice.start(mode, &mut self.audio);
            if mode == Mode::Dictate {
                self.set_voice_target(ctx);
            }
            self.audio.cue(Cue::Confirm)
        }
    }

    pub(super) fn send_message(&mut self) {
        let message = std::mem::take(&mut self.comms.entry);
        let message = message.trim();
        if message.is_empty() {
            return;
        }
        self.comms.targets.draft += 1;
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
            self.set_voice_target(ctx);
        }
        let context = self.editor_context();
        for event in self.comms.voice.poll(&mut self.audio, &context) {
            match event {
                voice::Event::User(s) => self.comms.push(Speaker::You, s),
                voice::Event::Emma(s) => self.comms.push(Speaker::Emma, s),
                voice::Event::Dictation(s) => {
                    self.comms.push(Speaker::Transcript, &s.text);
                    if let Err(error) = self.dictate(ctx, s.target, &s.text) {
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
        let layout = name == "edit" && args["action"] == "layout";
        let effect = commands::apply(&mut self.book, &self.net.runs, name, args)?;
        if page != self.book.page().id {
            self.tool = Tool::Select;
            self.menu = None;
            self.dialog = None;
            self.audio.cue(Cue::Servo)
        }
        if self.book.serial != serial {
            if name == "add_node"
                && let Some(n) = self.book.page().nodes.last()
            {
                self.reveal(self.view.rect(n));
            }
            self.cameras.explicit |= layout;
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
