//! Speech recognition runs independently for each turn. Its final packets
//! can arrive out of order. Preserve the order in which the speaker paused.
use super::dialogue::SendTo::{self, Editor};
use super::settings::DICTATION_PREFIX_MS;
use serde_json::{Value, json};
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

struct Turn {
    id: String,
    start_ms: Option<u64>,
    committed: Instant,
    result: Option<Value>,
}

#[derive(Default)]
pub struct Transcripts {
    turns: VecDeque<Turn>,
    speaking: Option<(String, Option<u64>)>,
    finish: Option<Instant>,
}

impl Transcripts {
    pub fn finishing(&self) -> bool {
        self.finish.is_some()
    }

    pub fn finish(&mut self) {
        self.finish = Some(Instant::now());
    }

    pub fn started(&mut self, id: &str, start_ms: Option<u64>) {
        self.speaking = Some((id.to_owned(), start_ms));
    }

    pub fn commit(&mut self, id: &str) {
        // Only bind a timestamp when the VAD and committed item match.
        // An unmatched transcript still reaches the editor for manual use.
        let start_ms = self
            .speaking
            .take()
            .filter(|(item, _)| !id.is_empty() && item == id)
            .and_then(|(_, ms)| ms);
        self.turns.push_back(Turn {
            id: id.into(),
            start_ms,
            committed: Instant::now(),
            result: None,
        });
    }

    pub fn complete(&mut self, id: &str, transcript: Option<&str>, out: &mut Vec<SendTo>) {
        let Some(turn) = self.turns.iter_mut().find(|turn| turn.id == id) else {
            return;
        };
        turn.result = Some(match transcript {
            Some(text) if turn.start_ms.is_some() => json!({
                "type":"user", "text":text.trim(), "item_id":turn.id,
                "audio_start_ms":turn.start_ms, "prefix_padding_ms":DICTATION_PREFIX_MS,
            }),
            Some(text) => json!({"type":"user","text":text.trim()}),
            None => {
                json!({"type":"error","text":"Could not transcribe one utterance. Please repeat it."})
            }
        });
        while let Some(front) = self.turns.front_mut() {
            let Some(result) = front.result.take() else {
                break;
            };
            self.turns.pop_front();
            if result["text"] != "" {
                out.push(Editor(result));
            }
        }
    }

    pub fn finished(&self) -> Result<bool, &'static str> {
        if self
            .turns
            .front()
            .is_some_and(|t| t.committed.elapsed() > Duration::from_secs(30))
        {
            return Err("Transcription timed out. Restart the microphone.");
        }
        let Some(start) = self.finish else {
            return Ok(false);
        };
        let wait = start.elapsed();
        // Leave time for server VAD to detect the end of the final utterance.
        if wait > Duration::from_secs(15) {
            return Err("Could not finish dictation. Please repeat the last sentence.");
        }
        Ok(wait >= Duration::from_millis(1500) && self.speaking.is_none() && self.turns.is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn delayed_first_utterance_preserves_order_and_does_not_duplicate() {
        let mut t = Transcripts::default();
        let mut out = vec![];
        t.started("1", Some(0));
        t.commit("1");
        t.started("2", Some(1130));
        t.commit("2");
        t.complete("2", Some("Second."), &mut out);
        assert!(out.is_empty());
        t.complete("1", Some(" First. "), &mut out);
        t.complete("2", Some("Duplicate."), &mut out);
        assert!(
            matches!(&out[0], Editor(m) if m["text"]=="First." && m["item_id"]=="1" && m["audio_start_ms"] == 0)
        );
        assert!(
            matches!(&out[1], Editor(m) if m["text"]=="Second." && m["item_id"]=="2" && m["audio_start_ms"] == 1130 && m["prefix_padding_ms"] == DICTATION_PREFIX_MS)
        );
        assert_eq!(out.len(), 2);
    }

    #[test]
    fn mismatched_items_never_borrow_the_previous_timestamp() {
        let mut t = Transcripts::default();
        let mut out = vec![];
        t.started("other", Some(80));
        t.commit("1");
        t.complete("1", Some("Keep this."), &mut out);
        t.commit("other");
        t.complete("other", Some("And this."), &mut out);
        assert_eq!(out.len(), 2);
        assert!(
            out.iter()
                .all(|e| matches!(e, Editor(m) if m.get("audio_start_ms").is_none()))
        );
    }

    #[test]
    fn finish_waits_for_speech_then_transcription() {
        let mut t = Transcripts {
            finish: Some(Instant::now() - Duration::from_secs(2)),
            ..Transcripts::default()
        };
        t.started("1", Some(20));
        assert!(!t.finished().unwrap());
        t.commit("1");
        assert!(!t.finished().unwrap());
        t.complete("1", None, &mut vec![]);
        assert!(t.finished().unwrap());
    }
}
