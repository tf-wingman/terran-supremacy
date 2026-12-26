//! Typed local protocol. Keep all project data out of transcription sessions.
//! Context and keystrokes may arrive before the gateway acknowledges setup.
use super::{Event, Mode, Transcript, targets::Targets};
use bevy::platform::time::Instant;
use ewebsock::{WsEvent, WsMessage, WsReceiver, WsSender};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::HashSet, time::Duration};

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
    },
    Interrupt,
    Error {
        text: String,
        #[serde(default)]
        retryable: bool,
    },
}

#[derive(Default)]
struct Outbox {
    context: String,
    last_update: Option<Instant>,
    text: String,
    results: Vec<(String, String)>,
    pcm: Vec<u8>,
    targets: Targets,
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
    fn capture(&mut self, mode: Mode, bytes: Vec<u8>) {
        let len = bytes.len();
        self.pcm.extend(bytes);
        let dropped = self.pcm.len().saturating_sub(MAX_PRE_ROLL);
        if dropped > 0 {
            self.pcm.drain(..dropped);
        }
        if mode == Mode::Dictate {
            self.targets.capture(len, dropped);
        }
    }

    fn queue_text(&mut self, message: &str) -> bool {
        let before = self.text.len();
        if before > 0 {
            self.text.push('\n');
        }
        self.text.push_str(message);
        // A truncated instruction can reverse the operator's intent.
        if self.text.len() > MAX_FRAME || json!(self.text).to_string().len() > MAX_FRAME - 128 {
            self.text.truncate(before);
            return false;
        }
        true
    }

    fn flush(&mut self, mode: Mode, ctx: &str, finish: bool, mut send: impl FnMut(WsMessage)) {
        if mode != Mode::Dictate {
            let due = self
                .last_update
                .is_none_or(|t| t.elapsed() >= CONTEXT_INTERVAL);
            if ctx != self.context && (due || !self.text.is_empty() || !self.results.is_empty()) {
                let excerpt = &ctx[..ctx.floor_char_boundary(MAX_FRAME / 6 - 128)];
                send(text(json!({"type":"context","text":excerpt})));
                self.context = ctx.to_owned();
                self.last_update = Some(Instant::now());
            }
            for (id, output) in self.results.drain(..) {
                send(result_frame(&id, &output));
            }
            if !self.text.is_empty() {
                send(text(
                    json!({"type":"say","text":self.text,"text_only":mode==Mode::Text}),
                ));
                self.text.clear();
            }
        }
        if mode != Mode::Text && (finish || self.pcm.len() >= FRAME_BYTES) {
            for chunk in self.pcm.chunks(48_000) {
                send(WsMessage::Binary(chunk.to_vec()));
            }
            self.pcm.clear();
            if mode == Mode::Dictate {
                self.targets.flush();
            }
        }
        if finish && mode == Mode::Dictate {
            send(text(json!({"type":"finish"})));
        }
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
    calls: HashSet<String>,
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
            calls: HashSet::new(),
            outbox: Outbox::default(),
            tx,
            rx,
        })
    }

    pub fn capture(&mut self, bytes: Vec<u8>) {
        self.outbox.capture(self.mode, bytes);
    }

    pub fn set_target(&mut self, token: u64) {
        self.outbox.targets.set(token);
    }

    pub fn finish(&mut self) {
        self.draining = Some(Instant::now());
        self.flush("");
    }

    pub fn say(&mut self, message: &str) -> bool {
        self.outbox.queue_text(message)
    }

    pub fn answer(&mut self, id: String, result: Value) {
        if self.calls.remove(&id) {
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
        self.outbox.results.clear();
        self.outbox.pcm.clear();
        self.outbox.targets.discard_pending();
        self.calls.clear();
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
                self.calls.clear();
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
            } if !self.interrupted
                && self.mode != Mode::Dictate
                && self.calls.insert(call_id.clone()) =>
            {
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
        queue.capture(Mode::Dictate, vec![0, 1]);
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
        assert!(q.queue_text("First request"));
        assert!(!q.queue_text(&"\n".repeat(MAX_FRAME / 2)));
        assert_eq!(q.text, "First request");
    }

    #[test]
    fn text_session_is_silent_and_sends_only_changed_context() {
        let mut q = Outbox {
            text: "Hello".into(),
            pcm: vec![1; FRAME_BYTES],
            ..Default::default()
        };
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
