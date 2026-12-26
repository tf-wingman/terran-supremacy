//! One transport spans tabs, diagrams and project switches. Changing from
//! dictation to Emma closes the microphone immediately, then drains only the
//! old transcript. Never replay a submission or action after reconnecting.
mod targets;
mod wire;

use crate::audio::Audio;
use serde_json::Value;
use wire::Link;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Text,
    Dictate,
    Emma,
}

#[derive(Debug, PartialEq)]
pub struct Transcript {
    /// Zero means the origin could not be determined. Retain the text only.
    pub target: u64,
    pub text: String,
}

#[derive(Debug, PartialEq)]
pub enum Event {
    User(String),
    Emma(String),
    Dictation(Transcript),
    Call {
        id: String,
        name: String,
        args: Value,
    },
    Error(String),
}

/// A tool and the close/interrupt event can arrive in the same frame.
/// Keep completed transcripts, but never dispatch a newly orphaned action.
fn discard_calls(events: &mut Vec<Event>) {
    events.retain(|event| !matches!(event, Event::Call { .. }));
}

#[derive(Default)]
pub struct Voice {
    active: Option<Link>,
    draining: Vec<Link>,
    events: Vec<Event>,
    waiting_for_mic: bool,
}

impl Voice {
    /// Set a local destination token just after starting dictation and before
    /// each poll. Already stopped sessions keep their own audio timelines.
    pub fn set_target(&mut self, token: u64) {
        if let Some(link) = &mut self.active
            && link.mode == Mode::Dictate
        {
            link.set_target(token);
        }
    }

    pub fn mode(&self) -> Option<Mode> {
        self.active.as_ref().map(|link| link.mode)
    }

    pub fn status(&self) -> &str {
        match self.active.as_ref() {
            None if !self.draining.is_empty() => "Transcribing",
            None => "Off",
            Some(_) if self.waiting_for_mic => "Allow microphone",
            Some(link) if link.status == "Ready" && link.mode != Mode::Text => "Listening",
            Some(link) => &link.status,
        }
    }

    pub fn start(&mut self, mode: Mode, audio: &mut Audio) {
        if self.mode() == Some(mode) {
            return;
        }
        if mode != Mode::Dictate
            && let Some(link) = &mut self.active
            && link.mode != Mode::Dictate
        {
            // Typed and spoken Emma turns share the same conversation.
            if mode == Mode::Text {
                link.interrupt();
                audio.interrupt();
            }
            link.mode = mode;
        } else {
            self.stop(audio);
            match Link::connect(mode) {
                Ok(link) => self.active = Some(link),
                Err(error) => {
                    self.events.push(Event::Error(error));
                    return;
                }
            }
        }
        if mode != Mode::Text {
            audio.unlock();
        }
        audio.listen(mode != Mode::Text);
        self.check_mic(audio);
    }

    fn check_mic(&mut self, audio: &mut Audio) {
        self.waiting_for_mic =
            matches!(self.mode(), Some(Mode::Emma | Mode::Dictate)) && !audio.listening();
        if let Some(error) = audio.error() {
            self.events.push(Event::Error(error));
            if matches!(self.mode(), Some(Mode::Emma | Mode::Dictate)) && !audio.listening() {
                self.active = None;
                self.waiting_for_mic = false;
                audio.listen(false);
                audio.interrupt();
            }
        }
    }

    pub fn stop(&mut self, audio: &mut Audio) {
        if let Some(mut link) = self.active.take()
            && link.mode == Mode::Dictate
            && audio.listening()
        {
            link.capture(audio.drain(), "");
            link.finish();
            self.draining.push(link);
        }
        self.waiting_for_mic = false;
        audio.listen(false);
        audio.interrupt();
    }

    pub fn say(&mut self, text: String, audio: &mut Audio) {
        self.submit(text, audio, None);
    }

    /// Freeze the editor state when Enter is pressed, even while connecting.
    pub fn say_in_context(&mut self, text: String, audio: &mut Audio, context: &str) {
        self.submit(text, audio, Some(context));
    }

    fn submit(&mut self, text: String, audio: &mut Audio, context: Option<&str>) {
        if text.trim().is_empty() {
            return;
        }
        if !matches!(self.mode(), Some(Mode::Emma | Mode::Text)) {
            self.start(Mode::Text, audio);
        }
        if let Some(link) = &mut self.active {
            match link.say(&text, context) {
                Ok(()) => audio.interrupt(),
                Err(message) => self.events.push(Event::Error(message.into())),
            }
        }
    }

    /// Only live, unanswered calls have a binding. The desk checks it against
    /// the operator's current edit generation before applying an action.
    pub fn turn_stamp(&self, id: &str) -> Option<&str> {
        self.active.as_ref()?.turn_stamp(id)
    }

    pub fn interrupt(&mut self, audio: &mut Audio) {
        audio.interrupt();
        if let Some(link) = &mut self.active {
            link.interrupt();
        }
    }

    pub fn answer(&mut self, id: String, result: Value) {
        if let Some(link) = &mut self.active {
            link.answer(id, result);
        }
    }

    pub fn poll(&mut self, audio: &mut Audio, context: &str) -> Vec<Event> {
        let mut events = std::mem::take(&mut self.events);
        self.draining.retain_mut(|link| {
            if !link.poll(audio, &mut events) {
                return false;
            }
            link.flush("");
            true
        });
        self.check_mic(audio);
        events.append(&mut self.events);
        if let Some(mut link) = self.active.take() {
            if link.poll(audio, &mut events) {
                if link.mode != Mode::Text {
                    link.capture(audio.drain(), context);
                }
                link.flush(context);
                self.active = Some(link);
            } else {
                audio.interrupt();
                discard_calls(&mut events);
                // A single retry recovers a broken or expired live socket.
                // Never retry rejected credentials or a failed first handshake.
                if link.can_retry()
                    && let Ok(mut replacement) = Link::connect(link.mode)
                {
                    let _ = audio.drain();
                    replacement.retry = true;
                    replacement.status = "Reconnecting".into();
                    self.active = Some(replacement);
                    events.push(Event::Error(
                        "Reconnecting voice. Check the last change before retrying.".into(),
                    ));
                } else {
                    audio.listen(false);
                    self.waiting_for_mic = false;
                    if !link.failed {
                        events.push(Event::Error(
                            "Voice disconnected. Check the local service and reconnect.".into(),
                        ));
                    }
                }
            }
        }
        events
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disconnect_cancels_only_undispatched_actions() {
        let mut events = vec![
            Event::Dictation(Transcript {
                target: 42,
                text: "A note".into(),
            }),
            Event::Call {
                id: "c".into(),
                name: "plan".into(),
                args: Value::Null,
            },
            Event::User("Plan the diagram".into()),
        ];
        discard_calls(&mut events);
        assert_eq!(
            events,
            [
                Event::Dictation(Transcript {
                    target: 42,
                    text: "A note".into()
                }),
                Event::User("Plan the diagram".into()),
            ]
        );
    }
}
