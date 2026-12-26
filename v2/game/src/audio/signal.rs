//! PCM on the voice socket is always signed 16-bit little-endian mono.
use std::collections::VecDeque;

pub const RATE: u32 = 24_000;
const CAPACITY: usize = 2 * RATE as usize;

/// Integrate the microphone samples over each 24 kHz time interval. Integer
/// time units let us carry fractional boundaries across arbitrary callbacks.
pub struct Capture {
    rate: u32,
    phase: u32,
    sum: f32,
    samples: VecDeque<i16>,
}

impl Capture {
    pub fn new(rate: u32) -> Self {
        assert!(rate > 0);
        Self {
            rate,
            phase: 0,
            sum: 0.,
            samples: VecDeque::with_capacity(CAPACITY),
        }
    }

    pub fn push(&mut self, mono: f32) {
        let mut remaining = RATE;
        while remaining > 0 {
            let ticks = remaining.min(self.rate - self.phase);
            self.sum += mono * ticks as f32;
            remaining -= ticks;
            self.phase += ticks;
            if self.phase == self.rate {
                // Keep the live end if the editor was suspended.
                if self.samples.len() == CAPACITY {
                    self.samples.pop_front();
                }
                let value = self.sum / self.rate as f32;
                self.samples.push_back((value * 32768.).round() as i16);
                self.sum = 0.;
                self.phase = 0;
            }
        }
    }

    pub fn drain(&mut self) -> Vec<u8> {
        self.samples.drain(..).flat_map(i16::to_le_bytes).collect()
    }
}

#[derive(Default)]
pub struct Speech {
    low_byte: Option<u8>,
}

impl Speech {
    /// Transport packets can split an i16 even though the stream never does.
    pub fn decode(&mut self, pcm: &[u8]) -> Vec<f32> {
        let mut samples = Vec::with_capacity(pcm.len().div_ceil(2));
        for &byte in pcm {
            if let Some(low) = self.low_byte.take() {
                samples.push(i16::from_le_bytes([low, byte]) as f32 / 32768.);
            } else {
                self.low_byte = Some(byte);
            }
        }
        samples
    }
}

pub fn level(power: f32) -> f32 {
    // Calibrate the mouth meter to conversational speech with a small noise gate.
    ((power.sqrt() - 0.003) * 6.).clamp(0., 1.)
}

/// First-difference RMS relative to speech RMS. Shorter device sample
/// intervals give smaller differences, so normalize to the socket clock.
pub fn brightness(power: f32, difference: f32, rate: u32) -> f32 {
    if power <= 0.003 * 0.003 {
        return 0.;
    }
    ((difference / power).sqrt() * rate as f32 / RATE as f32).clamp(0., 1.)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fragmented_microphone_retains_pitch_duration_and_endianness() {
        for rate in [8_000, 16_000, 44_100, 48_000, 96_000] {
            let mut capture = Capture::new(rate);
            let mut bytes = Vec::new();
            for frame in 0..rate {
                capture.push(if frame < rate / 2 { -0.5 } else { 0.25 });
                if frame % 127 == 0 {
                    bytes.extend(capture.drain());
                }
            }
            bytes.extend(capture.drain());
            assert_eq!(bytes.len(), 2 * RATE as usize);
            assert!(
                bytes[..RATE as usize]
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .all(|p| *p == [0, 192])
            );
            assert!(
                bytes[RATE as usize..]
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .all(|p| *p == [0, 32])
            );
        }
    }

    #[test]
    fn stalls_bound_memory_and_keep_the_live_end() {
        let mut capture = Capture::new(RATE);
        for _ in 0..CAPACITY {
            capture.push(-1.);
        }
        capture.push(1.);
        let bytes = capture.drain();
        assert_eq!(bytes.len(), 2 * CAPACITY);
        assert_eq!(&bytes[bytes.len() - 2..], &[255, 127]);
        assert!(capture.drain().is_empty());
    }

    #[test]
    fn split_voice_sample_and_level() {
        let mut speech = Speech::default();
        assert!(speech.decode(&[0]).is_empty());
        assert_eq!(speech.decode(&[128, 0, 64]), [-1., 0.5]);
        assert_eq!(level(0.), 0.);
        assert_eq!(level(1.), 1.);
        assert_eq!(brightness(0., 1., RATE), 0.);
        assert_eq!(brightness(0.25, 0.0625, RATE), 0.5);
        assert_eq!(brightness(0.25, 0.015625, 48_000), 0.5);
        assert_eq!(brightness(0.25, 1., RATE), 1.);
    }
}
