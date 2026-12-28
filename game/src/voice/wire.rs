//! Typed local protocol. Keep all project data out of transcription sessions.
//! Context and keystrokes may arrive before the gateway acknowledges setup.
use super::{Event, Mode, Transcript, targets::Targets};
use bevy::platform::time::Instant;
use ewebsock::{WsEvent, WsMessage, WsReceiver, WsSender};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::{HashMap, VecDeque},
    time::Duration,
};

const CONTEXT_INTERVAL: Duration = Duration::from_millis(300);
const FRAME_BYTES: usize = 2_400; // 50 ms of mono PCM16 at 24 kHz.
const MAX_PRE_ROLL: usize = 48_000 * 15;
const MAX_FRAME: usize = 256 * 1024; // Axum /api/voice message limit.

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Notice {
    Ready,
    Finished,
    Status {
        text: String,
    },
    User {
        text: String,
        item_id: Option<String>,
        audio_start_ms: Option<u64>,
        prefix_padding_ms: Option<u64>,
    },
    Emma {
        text: String,
    },
    Call {
        call_id: String,
        name: String,
        arguments: Value,
        turn_stamp: Option<String>,
        speech_start_ms: Option<u64>,
    },
    Interrupt,
    Error {
        text: String,
        #[serde(default)]
        retryable: bool,
    },
}

#[derive(Clone, Default, PartialEq)]
struct Snapshot {
    text: String,
    stamp: Option<String>,
}

impl Snapshot {
    fn new(context: &str) -> Self {
        // Extract the local binding before the size limit. It may be the
        // last property following a long list of selected objects.
        let mut value = serde_json::from_str::<Value>(context).ok();
        let stamp = value
            .as_mut()
            .and_then(Value::as_object_mut)
            .and_then(|v| v.remove("turn_stamp"))
            .and_then(|v| match v {
                Value::String(s) if !s.trim().is_empty() && s.len() <= 256 => Some(s),
                _ => None,
            });
        let mut text = value.map_or_else(|| context.to_owned(), |v| v.to_string());
        text.truncate(text.floor_char_boundary(MAX_FRAME / 6 - 512));
        Self { text, stamp }
    }
}

#[derive(Default)]
struct Outbox {
    context: String,
    current: Snapshot,
    sent: Snapshot,
    submitted: Option<Snapshot>,
    last_update: Option<Instant>,
    text: String,
    results: Vec<(String, String)>,
    pcm: Vec<u8>,
    targets: Targets,
    speech: Targets<Option<String>>,
}

fn text(value: Value) -> WsMessage {
    WsMessage::Text(value.to_string())
}

/// Tool results are JSON inside a JSON string. Account for both rounds of
/// escaping, and mark a partial result so Emma cannot mistake it for a file.
fn result_frame(id: &str, output: &str) -> WsMessage {
    let encode = |value: &str| json!({"type":"result","call_id":id,"output":value}).to_string();
    if output.len() <= MAX_FRAME {
        let frame = encode(output);
        if frame.len() <= MAX_FRAME {
            return WsMessage::Text(frame);
        }
    }
    let preview = json!({
        "truncated":true, "total_bytes":output.len(),
        "excerpt":&output[..output.floor_char_boundary(48 * 1024)],
    });
    WsMessage::Text(encode(&preview.to_string()))
}

impl Outbox {
    fn capture(&mut self, mode: Mode, bytes: Vec<u8>, context: &str) {
        let len = bytes.len();
        self.pcm.extend(bytes);
        let dropped = self.pcm.len().saturating_sub(MAX_PRE_ROLL);
        if dropped > 0 {
            self.pcm.drain(..dropped);
        }
        if mode == Mode::Dictate {
            self.targets.capture(len, dropped);
        } else if mode == Mode::Emma {
            self.observe(context);
            self.speech.set(self.current.stamp.clone());
            self.speech.capture(len, dropped);
        }
    }

    fn binding(&self, stamp: Option<String>, start_ms: Option<u64>) -> Option<String> {
        // VAD can detect a buffered utterance after the operator has moved
        // on. The stamp pinned by the gateway must also match its PCM onset.
        stamp.filter(|s| {
            !s.trim().is_empty()
                && s.len() <= 256
                && start_ms.is_none_or(|ms| self.speech.resolve(ms, 0, false).as_ref() == Some(s))
        })
    }

    fn queue_text(&mut self, message: &str, context: &str) -> Result<(), &'static str> {
        let before = self.text.len();
        let snapshot = Snapshot::new(context);
        if before > 0 {
            if self
                .submitted
                .as_ref()
                .is_none_or(|s| s.stamp != snapshot.stamp)
            {
                return Err(
                    "The first request is still connecting. Send the new request again when ready.",
                );
            }
            self.text.push('\n');
        }
        self.text.push_str(message);
        // A truncated instruction can reverse the operator's intent.
        if self.text.len() > MAX_FRAME || json!(self.text).to_string().len() > MAX_FRAME - 128 {
            self.text.truncate(before);
            return Err("Message too long. Send a shorter instruction.");
        }
        if before == 0 {
            self.submitted = Some(snapshot);
        }
        Ok(())
    }

    fn observe(&mut self, ctx: &str) {
        if ctx != self.context {
            self.context = ctx.to_owned();
            self.current = Snapshot::new(ctx);
        }
    }

    fn publish(&mut self, submitted: Option<Snapshot>, send: &mut impl FnMut(WsMessage)) {
        let snapshot = submitted.as_ref().unwrap_or(&self.current);
        if snapshot != &self.sent {
            send(text(
                json!({"type":"context","text":snapshot.text,"turn_stamp":snapshot.stamp}),
            ));
            self.sent = snapshot.clone();
            self.last_update = Some(Instant::now());
        }
    }

    fn flush(&mut self, mode: Mode, ctx: &str, finish: bool, mut send: impl FnMut(WsMessage)) {
        if mode != Mode::Dictate {
            self.observe(ctx);
            if !self.results.is_empty() {
                self.publish(None, &mut send);
            }
            for (id, output) in self.results.drain(..) {
                send(result_frame(&id, &output));
            }
            if !self.text.is_empty() {
                let submitted = self.submitted.take();
                self.publish(submitted, &mut send);
                send(text(
                    json!({"type":"say","text":self.text,"text_only":mode==Mode::Text}),
                ));
                self.text.clear();
            }
            // Stamp changes must precede any audio sent for that selection.
            if self.sent.stamp != self.current.stamp
                || self
                    .last_update
                    .is_none_or(|t| t.elapsed() >= CONTEXT_INTERVAL)
            {
                self.publish(None, &mut send);
            }
        }
        if mode != Mode::Text && (finish || self.pcm.len() >= FRAME_BYTES) {
            for chunk in self.pcm.chunks(48_000) {
                send(WsMessage::Binary(chunk.to_vec()));
            }
            self.pcm.clear();
            if mode == Mode::Dictate {
                self.targets.flush();
            } else {
                self.speech.flush();
            }
        }
        if finish && mode == Mode::Dictate {
            send(text(json!({"type":"finish"})));
        }
    }
}

/// An answer or interruption releases the binding, but a repeated call ID
/// must not acquire a different binding and execute again on the next poll.
#[derive(Default)]
struct Calls {
    pending: HashMap<String, Option<String>>,
    recent: VecDeque<String>,
}

impl Calls {
    fn accept(&mut self, id: &str, stamp: Option<String>) -> bool {
        if self.pending.contains_key(id) || self.recent.iter().any(|seen| seen == id) {
            return false;
        }
        if self.recent.len() == 256 {
            self.recent.pop_front();
        }
        self.recent.push_back(id.to_owned());
        self.pending.insert(id.to_owned(), stamp);
        true
    }
}

pub struct Link {
    pub mode: Mode,
    pub status: String,
    pub ready: bool,
    pub failed: bool,
    pub retry: bool,
    opened: Instant,
    draining: Option<Instant>,
    finish_sent: bool,
    interrupted: bool,
    calls: Calls,
    outbox: Outbox,
    tx: WsSender,
    rx: WsReceiver,
}

fn endpoint(base: &str, mode: Mode) -> String {
    let route = if mode == Mode::Dictate {
        "dictate"
    } else {
        "voice"
    };
    format!(
        "{}/api/{route}",
        base.trim_end_matches('/').replacen("http", "ws", 1)
    )
}

impl Link {
    pub fn connect(mode: Mode) -> Result<Self, String> {
        let (tx, rx) = ewebsock::connect(
            endpoint(&crate::net::base(), mode),
            ewebsock::Options {
                max_incoming_frame_size: 1024 * 1024,
                ..Default::default()
            },
        )
        .map_err(|_| "Could not open the local voice connection.".to_owned())?;
        Ok(Self {
            mode,
            ready: false,
            status: "Connecting".into(),
            failed: false,
            retry: false,
            opened: Instant::now(),
            draining: None,
            finish_sent: false,
            interrupted: false,
            calls: Calls::default(),
            outbox: Outbox::default(),
            tx,
            rx,
        })
    }

    pub fn capture(&mut self, bytes: Vec<u8>, context: &str) {
        self.outbox.capture(self.mode, bytes, context);
    }

    pub fn set_target(&mut self, token: u64) {
        self.outbox.targets.set(token);
    }

    pub fn finish(&mut self) {
        self.draining = Some(Instant::now());
        self.flush("");
    }

    pub fn say(&mut self, message: &str, context: &str) -> Result<(), &'static str> {
        self.outbox.queue_text(message, context)
    }

    pub fn turn_stamp(&self, id: &str) -> Option<&str> {
        self.calls.pending.get(id)?.as_deref()
    }

    pub fn answer(&mut self, id: String, result: Value) {
        if self.calls.pending.remove(&id).is_some() {
            self.outbox.results.push((id, result.to_string()));
        }
    }

    pub fn flush(&mut self, context: &str) {
        if self.ready && !self.finish_sent {
            self.finish_sent = self.draining.is_some();
            self.outbox
                .flush(self.mode, context, self.finish_sent, |m| self.tx.send(m));
        }
    }

    pub fn interrupt(&mut self) {
        self.outbox.text.clear();
        self.outbox.submitted = None;
        self.outbox.results.clear();
        self.outbox.pcm.clear();
        self.outbox.targets.discard_pending();
        self.outbox.speech.discard_pending();
        self.calls.pending.clear();
        if self.ready && self.mode != Mode::Dictate && !self.interrupted {
            self.interrupted = true;
            self.tx.send(text(json!({"type":"interrupt"})));
        }
    }

    pub fn can_retry(&self) -> bool {
        self.ready
            && !self.failed
            && self.draining.is_none()
            && self.mode != Mode::Text
            && (!self.retry || self.opened.elapsed() >= Duration::from_secs(60))
    }

    fn notice(&mut self, n: Notice, audio: &mut crate::audio::Audio, events: &mut Vec<Event>) {
        match n {
            Notice::Ready => {
                self.ready = true;
                self.status = "Ready".into();
            }
            Notice::Error {
                retryable: true, ..
            } if self.can_retry() => {
                // The gateway closes after this event. The next connection
                // starts with a fresh context, never a replay of a command.
                self.status = "Reconnecting".into();
            }
            Notice::Error { text, .. } => {
                self.failed = true;
                self.status = "Error".into();
                events.push(Event::Error(text));
            }
            Notice::User {
                text,
                item_id,
                audio_start_ms,
                prefix_padding_ms,
            } => events.push(if self.mode == Mode::Dictate {
                let target = match (item_id, audio_start_ms, prefix_padding_ms) {
                    (Some(id), Some(start), Some(prefix)) if !id.is_empty() => {
                        self.outbox.targets.resolve(start, prefix, self.finish_sent)
                    }
                    _ => 0,
                };
                Event::Dictation(Transcript { target, text })
            } else {
                Event::User(text)
            }),
            Notice::Interrupt if self.mode != Mode::Dictate => {
                audio.interrupt();
                self.interrupted = false;
                self.calls.pending.clear();
                super::discard_calls(events);
                self.status = "Ready".into();
            }
            Notice::Status { text } if !self.interrupted => {
                self.failed = false;
                self.status = text;
            }
            Notice::Emma { text } if !self.interrupted && self.mode != Mode::Dictate => {
                events.push(Event::Emma(text))
            }
            Notice::Call {
                call_id,
                name,
                arguments,
                turn_stamp,
                speech_start_ms,
            } if !self.interrupted && self.mode != Mode::Dictate => {
                let stamp = self.outbox.binding(turn_stamp, speech_start_ms);
                if !self.calls.accept(&call_id, stamp) {
                    return;
                }
                self.status = "Working".into();
                events.push(Event::Call {
                    id: call_id,
                    name,
                    args: arguments,
                });
            }
            _ => {}
        }
    }

    /// False retires this socket. A completed dictation retires quietly.
    pub fn poll(&mut self, audio: &mut crate::audio::Audio, events: &mut Vec<Event>) -> bool {
        while let Some(event) = self.rx.try_recv() {
            match event {
                WsEvent::Closed | WsEvent::Error(_) => {
                    if self.draining.is_some() && !self.failed {
                        events.push(Event::Error(
                            "Dictation disconnected. Check the last sentence.".into(),
                        ));
                    }
                    return false;
                }
                WsEvent::Message(WsMessage::Text(s)) => {
                    if let Ok(n) = serde_json::from_str::<Notice>(&s) {
                        if self.finish_sent && matches!(n, Notice::Finished) {
                            return false;
                        }
                        self.notice(n, audio, events);
                    } else {
                        self.failed = true;
                        events.push(Event::Error(
                            "Invalid voice response. Reconnect to continue.".into(),
                        ));
                        return false;
                    }
                }
                WsEvent::Message(WsMessage::Binary(pcm))
                    if self.mode == Mode::Emma && !self.interrupted =>
                {
                    audio.voice(&pcm);
                    self.status = "Speaking".into();
                }
                _ => {}
            }
        }
        if (!self.ready && self.opened.elapsed() > Duration::from_secs(18))
            || self
                .draining
                .is_some_and(|t| t.elapsed() > Duration::from_secs(35))
        {
            self.failed = true;
            events.push(Event::Error(
                "Voice connection timed out. Try again.".into(),
            ));
            return false;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locates_the_same_service_as_the_editor() {
        assert_eq!(
            endpoint("http://127.0.0.1:7417/", Mode::Dictate),
            "ws://127.0.0.1:7417/api/dictate"
        );
        assert_eq!(
            endpoint("https://example.org", Mode::Emma),
            "wss://example.org/api/voice"
        );
        assert_eq!(
            endpoint("https://example.org", Mode::Text),
            endpoint("https://example.org", Mode::Emma)
        );
    }

    #[test]
    fn dictation_flushes_a_partial_frame_without_editor_context() {
        let mut queue = Outbox {
            text: "sensitive".into(),
            ..Default::default()
        };
        queue.targets.set(72931);
        queue.capture(Mode::Dictate, vec![0, 1], "private notes");
        let mut frames = vec![];
        queue.flush(Mode::Dictate, "private notes", false, |m| frames.push(m));
        assert!(frames.is_empty());
        queue.flush(Mode::Dictate, "private notes", true, |m| frames.push(m));
        assert_eq!(frames.len(), 2);
        assert!(matches!(&frames[0],WsMessage::Binary(b) if b==&[0,1]));
        assert!(matches!(&frames[1],WsMessage::Text(t) if t==r#"{"type":"finish"}"#));
        assert_eq!(queue.targets.resolve(0, 320, true), 72931);
    }

    #[test]
    fn pending_text_keeps_the_submitted_context_even_when_clipped() {
        let a = json!({"diagram":"Alpha","notes":"🪐".repeat(MAX_FRAME),"turn_stamp":"stamp-a"})
            .to_string();
        let b = json!({"diagram":"Beta","turn_stamp":"stamp-b"}).to_string();
        let mut q = Outbox::default();
        q.queue_text("Remove this", &a).unwrap();
        assert!(q.queue_text("Another turn", &b).is_err());
        let mut sent = vec![];
        q.flush(Mode::Text, &b, false, |m| {
            let WsMessage::Text(s) = m else { panic!() };
            assert!(s.len() <= MAX_FRAME);
            sent.push(serde_json::from_str::<Value>(&s).unwrap());
        });
        assert_eq!(sent.len(), 3);
        assert_eq!(sent[0]["turn_stamp"], "stamp-a");
        assert!(sent[0]["text"].as_str().unwrap().contains("Alpha"));
        assert_eq!(sent[1]["type"], "say");
        assert_eq!(sent[1]["text"], "Remove this");
        assert_eq!(sent[2]["turn_stamp"], "stamp-b");
        assert!(!sent[2]["text"].as_str().unwrap().contains("turn_stamp"));
    }

    #[test]
    fn late_speech_detection_never_rebinds_buffered_audio_to_a_new_stamp() {
        let a = r#"{"turn_stamp":"A"}"#;
        let b = r#"{"turn_stamp":"B"}"#;
        let mut q = Outbox::default();
        q.capture(Mode::Emma, vec![0; 48_000], a);
        q.capture(Mode::Emma, vec![0; 480], b);
        q.capture(Mode::Emma, vec![0; 48_000], b);
        q.flush(Mode::Emma, b, false, |_| ());
        let bind = |stamp: &str, start| q.binding(Some(stamp.into()), Some(start));
        assert_eq!(bind("A", 120).as_deref(), Some("A"));
        assert_eq!(bind("B", 120), None);
        assert_eq!(bind("B", 1000), None);
        assert_eq!(bind("B", 1300).as_deref(), Some("B"));
        assert_eq!(bind("B", 3000), None);
        assert_eq!(q.binding(None, None), None);
    }

    #[test]
    fn a_repeated_call_cannot_replace_a_pending_or_released_binding() {
        let mut calls = Calls::default();
        assert!(calls.accept("one", Some("A".into())));
        assert!(!calls.accept("one", Some("B".into())));
        assert_eq!(calls.pending.remove("one"), Some(Some("A".into())));
        assert!(!calls.accept("one", Some("B".into())));
        assert!(calls.accept("two", Some("B".into())));
        calls.pending.clear();
        assert!(!calls.accept("two", Some("C".into())));
        assert!(calls.pending.is_empty());
    }

    #[test]
    fn flag_oversized_tool_results_but_never_truncate_an_instruction() {
        let output = json!({"source":"\"🚀".repeat(MAX_FRAME / 6)}).to_string();
        let WsMessage::Text(frame) = result_frame("123", &output) else {
            panic!()
        };
        assert!(frame.len() <= MAX_FRAME);
        let envelope: Value = serde_json::from_str(&frame).unwrap();
        let body: Value = serde_json::from_str(envelope["output"].as_str().unwrap()).unwrap();
        assert_eq!(body["truncated"], true);
        assert_eq!(body["total_bytes"], output.len());
        let mut q = Outbox::default();
        assert!(q.queue_text("First request", "").is_ok());
        assert!(q.queue_text(&"\n".repeat(MAX_FRAME / 2), "").is_err());
        assert_eq!(q.text, "First request");
    }

    #[test]
    fn text_session_is_silent_and_sends_only_changed_context() {
        let mut q = Outbox {
            pcm: vec![1; FRAME_BYTES],
            ..Default::default()
        };
        q.queue_text("Hello", "one").unwrap();
        let mut frames = vec![];
        for _ in 0..3 {
            q.flush(Mode::Text, "one", false, |m| frames.push(m));
        }
        assert_eq!(frames.len(), 2);
        assert!(matches!(&frames[1],WsMessage::Text(t) if t.contains(r#""text_only":true"#)));
        q.results.push(("id".into(), "ok".into()));
        q.flush(Mode::Text, "two", false, |m| frames.push(m));
        assert!(matches!(&frames[2],WsMessage::Text(t) if t.contains("two")));
        assert!(matches!(&frames[3],WsMessage::Text(t) if t.contains("result")));
    }
}
