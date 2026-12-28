//! One Realtime connection for the entire editor. Dictation has no command
//! channel. A model cannot enter the human approval path.
mod dictation;
mod view;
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
    pub focus_entry: bool,
    pub unread: bool,
    tools: HashMap<String, (String, &'static str)>,
    targets: dictation::Destinations,
    turn: Option<Turn>,
}

// A turn is allowed to follow its own edits, including creating and then
// populating a project. Any independent edit or navigation breaks the chain.
struct Turn {
    stamp: String,
    page: KeyId,
    serial: u64,
    selection: Vec<KeyId>,
}

impl Turn {
    fn new(book: &Book) -> Self {
        Self {
            stamp: KeyId::now_v7().to_string(),
            page: book.page().id,
            serial: book.serial,
            selection: book.selection.clone(),
        }
    }
    fn current(&self, book: &Book) -> bool {
        self.page == book.page().id
            && self.serial == book.serial
            && self.selection == book.selection
    }
    fn advance(&mut self, book: &Book) {
        self.page = book.page().id;
        self.serial = book.serial;
        self.selection.clone_from(&book.selection);
    }
}

impl Comms {
    pub(super) fn reloaded(&mut self) {
        self.turn = None;
    }

    pub(super) fn end_session(&mut self, audio: &mut crate::audio::Audio) {
        self.voice.stop(audio);
        // A late tool result belongs only to the session that requested it.
        // Keep the local transcript, draft and any independent fleet work.
        self.tools.clear();
        self.turn = None;
        self.push(
            Speaker::Activity,
            "Session ended. Your next message starts a new conversation.",
        );
    }

    fn stamp(&mut self, book: &Book) -> &str {
        if self.turn.as_ref().is_none_or(|turn| !turn.current(book)) {
            self.turn = Some(Turn::new(book));
        }
        &self.turn.as_ref().unwrap().stamp
    }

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
        self.ask_emma(message);
    }

    pub(super) fn ask_emma(&mut self, message: &str) {
        self.comms.push(Speaker::You, message);
        let context = self.editor_context();
        self.comms
            .voice
            .say_in_context(message.to_owned(), &mut self.audio, &context);
        self.audio.cue(Cue::Servo)
    }

    fn editor_context(&mut self) -> String {
        let (hud, panel, overlay) = self.visible_hud();
        let settings = self.view_settings();
        let stamp = self.comms.stamp(&self.book);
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
            "turn_stamp":stamp,
            "project":self.book.project().name,"diagram":page.name,
            "diagram_id":page.id,"locked":page.locked,"revision":self.book.data.revision,
            "selection":selection,"selected_count":self.book.selection.len(),
            "hud":hud,"panel":panel,"overlay":overlay,
            "settings":settings,
            "nodes":page.nodes.len(),"links":page.links.len(),
            "view":if self.view.flat{"flat"}else{"orbit"},
            "editing":self.book.serial,"save":self.net.status()
        })
        .to_string()
    }

    fn channel_visible(&self) -> bool {
        self.panel == Panel::Emma
            && self.panels.visible(Side::Inspector)
            && !self.panels.quiet
            && self.dialog.is_none()
            && self.menu.is_none()
    }

    fn receive_reply(&mut self, mode: Option<Mode>, text: String) -> bool {
        self.comms.push(Speaker::Emma, text);
        // Live voice replies are already audible. A hidden text channel needs
        // a single notification until the player returns to the transcript.
        if mode != Some(Mode::Text) || self.channel_visible() || self.comms.unread {
            return false;
        }
        self.comms.unread = true;
        true
    }

    pub(super) fn poll_voice(&mut self, ctx: &Context) {
        if self.channel_visible() {
            self.comms.unread = false;
        }
        let mode = self.comms.voice.mode();
        if mode == Some(Mode::Dictate) {
            self.set_voice_target(ctx);
        }
        let context = if matches!(mode, Some(Mode::Emma | Mode::Text)) {
            self.editor_context()
        } else {
            String::new()
        };
        for event in self.comms.voice.poll(&mut self.audio, &context) {
            match event {
                voice::Event::User(s) => self.comms.push(Speaker::You, s),
                voice::Event::Emma(s) => {
                    if self.receive_reply(mode, s) {
                        self.audio.cue(Cue::Confirm);
                    }
                }
                voice::Event::Dictation(s) => {
                    self.comms.push(Speaker::Transcript, &s.text);
                    if let Err(error) = self.dictate(ctx, s.target, &s.text) {
                        self.show_notice(format!("{error} Transcript saved in Emma."));
                    }
                }
                voice::Event::Call { id, name, args } => {
                    let stamp = self.comms.voice.turn_stamp(&id).map(str::to_owned);
                    let result = self.bound_command(stamp.as_deref(), &id, &name, args);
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

    fn bound_command(
        &mut self,
        stamp: Option<&str>,
        id: &str,
        name: &str,
        args: Value,
    ) -> Result<Option<Value>, String> {
        if Some(self.comms.stamp(&self.book)) != stamp {
            return Err("The diagram or selection changed. Stop this turn and ask the operator to confirm the target.".into());
        }
        let value = self.command(id, name, args)?;
        if let Some(turn) = &mut self.comms.turn {
            turn.advance(&self.book);
        }
        Ok(value)
    }

    fn command(&mut self, id: &str, name: &str, args: Value) -> Result<Option<Value>, String> {
        if self.gesture.active()
            || matches!(
                self.dialog,
                Some(
                    Dialog::Delete(_)
                        | Dialog::Discard
                        | Dialog::Recovery
                        | Dialog::Name(_)
                        | Dialog::Plan
                )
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
            Effect::Navigate(target) => self.navigate_view(&target)?,
            Effect::AdjustView(settings) => self.adjust_view(settings)?,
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
                    "/api/manifest" => "Listing release files",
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
    fn a_hidden_text_channel_signals_once_until_read() {
        let mut desk = Desk::default();
        let ctx = Context::default();
        let text = Some(Mode::Text);
        assert!(!desk.receive_reply(Some(Mode::Emma), "Voice".into()));
        assert!(!desk.comms.unread);
        assert!(desk.receive_reply(text, "First".into()));
        assert!(!desk.receive_reply(text, "Second".into()));
        desk.inspect(Panel::Emma);
        desk.panels.quiet = true;
        desk.poll_voice(&ctx);
        assert!(desk.comms.unread);
        desk.panels.quiet = false;
        desk.dialog = Some(Dialog::Plan);
        desk.poll_voice(&ctx);
        assert!(desk.comms.unread);
        desk.dialog = None;
        desk.poll_voice(&ctx);
        assert!(!desk.comms.unread);
        assert!(!desk.receive_reply(text, "Visible".into()));
        desk.panels.close();
        assert!(desk.receive_reply(text, "New".into()));
    }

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
    fn ending_a_session_retires_tools_and_keeps_the_local_transcript_and_draft() {
        let mut desk = Desk::default();
        let old_stamp = desk.comms.stamp(&desk.book).to_owned();
        desk.comms.entry = "Keep this draft".into();
        desk.comms
            .push(Speaker::Emma, "Message from previous session");
        desk.comms
            .tools
            .insert("token".into(), ("old call".into(), "/api/search"));
        desk.comms.end_session(&mut desk.audio);
        let next = desk.comms.stamp(&desk.book).to_owned();
        assert_ne!(old_stamp, next);
        assert_eq!(desk.comms.entry, "Keep this draft");
        assert_eq!(
            desk.comms.log.front().unwrap().1,
            "Message from previous session"
        );
        assert!(
            desk.comms
                .log
                .back()
                .unwrap()
                .1
                .starts_with("Session ended")
        );
        desk.tool_reply("token".into(), Ok("Stale answer".into()));
        assert_eq!(desk.comms.log.len(), 2);
        assert_eq!(desk.comms.voice.mode(), None);
        assert!(!desk.audio.listening());
    }

    #[test]
    fn a_delayed_live_request_cannot_edit_or_lock_a_new_selection() {
        let mut desk = Desk::default();
        let stamp = desk.comms.stamp(&desk.book).to_owned();
        let before = desk.book.page().nodes.len();
        let next = desk.book.page().nodes[0].id;
        desk.book.select(next, false);
        for (name, args) in [
            ("edit", json!({"action":"delete"})),
            (
                "plan",
                json!({"provider":"Codex","scope":"selection","instruction":"Build"}),
            ),
        ] {
            let err = desk
                .bound_command(Some(&stamp), "a", name, args)
                .unwrap_err();
            assert!(err.contains("selection changed"));
        }
        assert_eq!(desk.book.page().nodes.len(), before);
        assert!(!desk.book.page().locked(next));
        assert!(
            desk.bound_command(None, "x", "edit", json!({"action":"delete"}))
                .is_err()
        );
    }

    #[test]
    fn an_emma_turn_can_follow_its_own_edits_but_stops_on_reload_or_navigation() {
        let mut desk = Desk::default();
        let stamp = desk.comms.stamp(&desk.book).to_owned();
        desk.bound_command(
            Some(&stamp),
            "a",
            "create",
            json!({"kind":"project","name":"New"}),
        )
        .unwrap();
        let node = json!({"kind":"Server","label":"API"});
        desk.bound_command(Some(&stamp), "b", "add_node", node.clone())
            .unwrap();
        assert_eq!(desk.book.page().nodes.len(), 1);
        desk.comms.reloaded();
        assert!(
            desk.bound_command(Some(&stamp), "c", "add_node", node.clone())
                .is_err()
        );
        let stamp = desk.comms.stamp(&desk.book).to_owned();
        desk.book.open(desk.book.data.projects[0].diagrams[0].id);
        assert!(
            desk.bound_command(Some(&stamp), "d", "add_node", node)
                .is_err()
        );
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
        desk.act(Act::Recover);
        assert!(desk.dialog == Some(Dialog::Recovery));
        assert!(
            desk.command("d", "add_node", json!({"kind":"Server","label":"Another"}))
                .is_err()
        );
        desk.act(Act::Reload);
        assert!(desk.dialog == Some(Dialog::Discard));
        desk.dialog(Dialog::Delete(false));
        assert!(
            desk.command("e", "edit", json!({"action":"delete"}))
                .is_err()
        );
        assert_eq!(desk.book.page().nodes.len(), n + 1);
    }
}
