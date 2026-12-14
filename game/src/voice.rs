//! Capture a single utterance. Transcription never mutates the station.
#[cfg(not(target_arch = "wasm32"))]
mod native;
#[cfg(not(target_arch = "wasm32"))]
use native::Input;
#[cfg(target_arch = "wasm32")]
mod web;
#[cfg(target_arch = "wasm32")]
use web::Input;

use std::sync::mpsc::{self, Receiver, Sender};

enum Signal {
    Live,
    Audio(Vec<u8>),
    Error(String),
    Text(String),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Phase {
    #[default]
    Idle,
    Opening,
    Live,
    Decoding,
    Transcribing,
}

#[derive(Default)]
pub struct Microphone {
    input: Option<Input>,
    channel: Option<(Sender<Signal>, Receiver<Signal>)>,
    pub phase: Phase,
    pub elapsed: f32,
}

impl Microphone {
    pub fn open(&mut self) -> Result<(), String> {
        self.cancel();
        let (tx, rx) = mpsc::channel();
        self.input = Some(Input::open(tx.clone())?);
        self.channel = Some((tx, rx));
        self.transition(Phase::Opening);
        Ok(())
    }

    pub fn cancel(&mut self) {
        *self = Self::default();
    }

    fn transition(&mut self, phase: Phase) {
        self.phase = phase;
        self.elapsed = 0.;
    }

    pub fn finish(&mut self) -> Result<(), String> {
        if self.phase == Phase::Live
            && let Some(input) = &mut self.input
        {
            if let Err(e) = input.finish() {
                self.cancel();
                return Err(e);
            }
            self.transition(Phase::Decoding);
        }
        Ok(())
    }

    pub fn tick(&mut self, dt: f32) -> Option<Result<String, String>> {
        let (_, rx) = self.channel.as_ref()?;
        self.elapsed += dt;
        match rx.try_recv().ok() {
            Some(Signal::Live) => self.transition(Phase::Live),
            Some(Signal::Audio(data)) => {
                self.input = None;
                self.transition(Phase::Transcribing);
                let tx = self.channel.as_ref()?.0.clone();
                let mut request =
                    ehttp::Request::post(format!("{}/api/voice", crate::link::base()), data);
                request.headers =
                    ehttp::Headers::new(&[("Content-Type", "application/octet-stream")]);
                ehttp::fetch(request, move |r| {
                    let response = match &r {
                        Ok(r)
                            if r.ok
                                && let Some(t) =
                                    r.text().filter(|t| station::valid_text(t, 500)) =>
                        {
                            Signal::Text(t.to_string())
                        }
                        Ok(r) => Signal::Error(
                            station::notice::operator(r.text(), "Could not transcribe").to_string(),
                        ),
                        Err(_) => Signal::Error("Voice service unreachable".into()),
                    };
                    let _ = tx.send(response);
                });
            }
            Some(Signal::Error(e)) => {
                self.cancel();
                return Some(Err(e));
            }
            Some(Signal::Text(t)) => {
                self.cancel();
                return Some(Ok(t));
            }
            None if self.phase == Phase::Live && self.elapsed >= 26. => {
                if let Err(e) = self.finish() {
                    return Some(Err(e));
                }
            }
            None if self.elapsed >= 60. => {
                self.cancel();
                return Some(Err("Voice timed out".into()));
            }
            None => {}
        }
        None
    }
}

/// Average each source interval into a mono, signed, 16 kHz little-endian sample.
fn pcm(samples: &[f32], rate: u32) -> Vec<u8> {
    if rate == 0 {
        return Vec::new();
    }
    let length = (samples.len() as u64 * 16000 / rate as u64).min(30 * 16000) as usize;
    let boundary = |i: usize| (i as u64 * rate as u64 / 16000) as usize;
    let mut bytes = Vec::with_capacity(length * 2);
    for i in 0..length {
        let start = boundary(i);
        let end = boundary(i + 1).max(start + 1);
        let window = &samples[start..end];
        let average = window.iter().sum::<f32>() / window.len() as f32;
        bytes.extend_from_slice(&((average * 32768.) as i16).to_le_bytes());
    }
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn converts_common_rates_and_limits_voice_duration() {
        assert_eq!(pcm(&[-1., -1., -1., 1., 0., 0.5], 48000), [0, 128, 0, 64]);
        assert_eq!(pcm(&[0.5], 8000), [0, 64, 0, 64]);
        assert_eq!(pcm(&vec![0.; 44100], 44100).len(), 32000);
        assert_eq!(pcm(&vec![1.; 31 * 16000], 16000).len(), 30 * 32000);
    }

    #[test]
    fn canceled_drafts_cannot_reappear_after_permission_or_network_delay() {
        let (tx, rx) = mpsc::channel();
        let mut mic = Microphone {
            channel: Some((tx.clone(), rx)),
            phase: Phase::Opening,
            ..Default::default()
        };
        tx.send(Signal::Live).unwrap();
        assert!(mic.tick(0.1).is_none());
        assert_eq!(mic.phase, Phase::Live);
        mic.cancel();
        assert!(tx.send(Signal::Text("stale".into())).is_err());
        assert!(mic.tick(1.).is_none());
    }
}
