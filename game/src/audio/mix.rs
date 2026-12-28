//! Desktop mixer. Clip decoding runs off the device and editor threads.
use super::{
    Cue,
    cues::{Crossfade, Director, Layer},
    signal::{RATE, brightness, level},
};
use lewton::inside_ogg::OggStreamReader;
use std::{collections::VecDeque, io::Cursor};

pub struct Clip {
    frames: Vec<[i16; 2]>,
    rate: u32,
}

impl Clip {
    /// Send complete chunks to the mixer as soon as they are decoded. A false
    /// return from the receiver means the editor has closed.
    pub fn decode(bytes: &[u8], chunk: usize, mut send: impl FnMut(Self) -> bool) -> Option<()> {
        let mut reader = OggStreamReader::new(Cursor::new(bytes)).ok()?;
        let rate = reader.ident_hdr.audio_sample_rate;
        let channels = reader.ident_hdr.audio_channels as usize;
        if !(1..=2).contains(&channels) || rate == 0 {
            return None;
        }
        let mut frames = Vec::new();
        while let Some(packet) = reader.read_dec_packet_itl().ok()? {
            frames.extend(
                packet
                    .chunks_exact(channels)
                    .map(|s| [s[0], s[channels - 1]]),
            );
            if frames.len() >= chunk {
                // Hundreds of chunks live for the duration of a session.
                // Release spare decoder capacity before retaining each one.
                frames.shrink_to_fit();
                if !send(Self {
                    frames: std::mem::take(&mut frames),
                    rate,
                }) {
                    return None;
                }
            }
        }
        if !frames.is_empty() && !send(Self { frames, rate }) {
            return None;
        }
        Some(())
    }

    fn sample(&self, position: &mut f64, dt: f64) -> [f32; 2] {
        let i = *position as usize;
        let blend = position.fract() as f32;
        let a = self.frames[i];
        let b = self.frames.get(i + 1).unwrap_or(&a);
        *position += dt * self.rate as f64;
        std::array::from_fn(|c| (a[c] as f32 * (1. - blend) + b[c] as f32 * blend) / 32768.)
    }
}

#[derive(Default)]
pub struct Score {
    pub chunks: Vec<Clip>,
    pub complete: bool,
    position: f64,
    chunk: usize,
}

impl Score {
    fn add(&mut self, out: &mut [f32; 2], gain: f32, dt: f64) {
        loop {
            if self.complete && self.chunk == self.chunks.len() {
                self.chunk = 0;
            }
            let Some(clip) = self.chunks.get(self.chunk) else {
                return;
            };
            // A slow output clock can step past an entire short tail chunk.
            if self.position >= clip.frames.len() as f64 {
                self.position -= clip.frames.len() as f64;
                self.chunk += 1;
                continue;
            }
            let frame = clip.sample(&mut self.position, dt);
            out[0] += frame[0] * gain;
            out[1] += frame[1] * gain;
            return;
        }
    }
}

struct Playing {
    layer: Layer,
    age: f64,
    waiting: f64,
    pan: [f32; 2],
}

impl Playing {
    fn new(layer: Layer) -> Self {
        // Match the browser's equal-power stereo panner. The far channel
        // folds toward the near one without collapsing the stereo recording.
        let (cross, direct) = (layer.pan.abs() * std::f32::consts::FRAC_PI_2).sin_cos();
        Self {
            layer,
            age: -layer.delay,
            waiting: 0.,
            pan: [cross, direct],
        }
    }

    fn add(&mut self, clip: &Clip, out: &mut [f32; 2], volume: f32, dt: f64) -> bool {
        let age = self.age;
        self.age += dt;
        if age < 0. {
            return true;
        }
        let l = self.layer;
        let mut pos = (l.offset + age * l.speed) * clip.rate as f64;
        if age >= l.duration || pos >= clip.frames.len() as f64 {
            return false;
        }
        let fade = (age / Layer::ATTACK)
            .min(1.)
            .min((l.duration - age) / l.release());
        let gain = l.gain * volume * fade as f32;
        let [left, right] = clip.sample(&mut pos, dt * l.speed);
        let [cross, direct] = self.pan;
        if l.pan < 0. {
            out[0] += (left + right * cross) * gain;
            out[1] += right * direct * gain;
        } else {
            out[0] += left * direct * gain;
            out[1] += (right + left * cross) * gain;
        }
        true
    }
}

#[derive(Default)]
pub struct Mixer {
    pub scores: [Score; 2],
    pub selected: usize,
    crossfade: Crossfade,
    pub effects: [Option<Clip>; 6],
    pub volume: [f32; 2],
    pub listening: bool,
    voices: Vec<Playing>,
    clock: f64,
    director: Director,
    gains: [f32; 2],
    speech: VecDeque<f32>,
    phase: u32,
    power: f32,
    difference: f32,
    previous: f32,
    output_rate: u32,
}

impl Mixer {
    pub fn cue(&mut self, cue: Cue, pan: f32) {
        if self.volume[1] == 0. {
            return;
        }
        for layer in self.director.trigger(cue, pan, self.clock) {
            if self.voices.len() < 32 {
                self.voices.push(Playing::new(layer));
            }
        }
    }

    pub fn voice(&mut self, samples: Vec<f32>) {
        if self.speech.len() + samples.len() <= 120 * RATE as usize {
            self.speech.extend(samples);
        }
    }

    pub fn interrupt(&mut self) {
        self.speech.clear();
        self.phase = 0;
        self.power = 0.;
        self.difference = 0.;
        self.previous = 0.;
    }

    pub fn level(&self) -> f32 {
        level(self.power)
    }

    pub fn brightness(&self) -> f32 {
        brightness(self.power, self.difference, self.output_rate)
    }

    fn speech_sample(&mut self, rate: u32) -> f32 {
        let Some(&a) = self.speech.front() else {
            return 0.;
        };
        let b = self.speech.get(1).copied().unwrap_or(a);
        let sample = a + (b - a) * self.phase as f32 / rate as f32;
        self.phase += RATE;
        while self.phase >= rate {
            self.phase -= rate;
            self.speech.pop_front();
        }
        sample
    }

    /// The meter taps speech only. Background audio never moves Emma's lips.
    pub fn frame(&mut self, rate: u32) -> [f32; 2] {
        let dt = 1. / rate as f64;
        let mut targets = self.director.targets(
            self.volume,
            self.listening,
            !self.speech.is_empty(),
            self.clock,
        );
        // Keep the old score playing while the decoder prepares the new one.
        if !self.scores[self.selected].chunks.is_empty() {
            self.crossfade.select(self.selected, self.clock);
        }
        let weights = self.crossfade.gains(self.clock);
        if weights == [0., 0.] {
            targets[0] = 0.;
        }
        if self.clock == 0. {
            // Let the first action through even while the score fades in.
            self.gains[1] = targets[1];
        }
        for (bus, target) in targets.into_iter().enumerate() {
            let gain = &mut self.gains[bus];
            let time = Director::fade(bus, *gain, target);
            *gain += (target - *gain) * dt as f32 / time;
        }
        self.clock += dt;
        let voice = self.speech_sample(rate);
        let delta = voice - self.previous;
        let alpha = dt as f32 / 0.012;
        self.power += (voice * voice - self.power) * alpha;
        self.difference += (delta * delta - self.difference) * alpha;
        self.previous = voice;
        self.output_rate = rate;
        let mut out = [voice; 2];
        for (score, weight) in self.scores.iter_mut().zip(weights) {
            // Pause an inactive playhead, including before its first use.
            if weight > 0. {
                score.add(&mut out, self.gains[0] * weight, dt);
            }
        }
        self.voices.retain_mut(|voice| {
            let Some(clip) = &self.effects[voice.layer.sample as usize] else {
                voice.waiting += dt;
                return voice.waiting < 0.25;
            };
            voice.add(clip, &mut out, self.gains[1], dt)
        });
        out.map(|s| s.clamp(-1., 1.))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn looped(frame: [i16; 2]) -> Score {
        Score {
            chunks: vec![Clip {
                frames: vec![frame; 1024],
                rate: 48_000,
            }],
            complete: true,
            ..Score::default()
        }
    }

    #[test]
    fn changing_score_waits_for_decode_then_fades_and_pauses_the_old_playhead() {
        let mut mixer = Mixer {
            scores: [looped([16384, 0]), Score::default()],
            volume: [1., 0.],
            gains: [1., 0.],
            ..Mixer::default()
        };
        assert_eq!(mixer.frame(48_000), [0.5, 0.]);
        mixer.selected = 1;
        for _ in 0..48_000 {
            assert_eq!(mixer.frame(48_000), [0.5, 0.]);
        }
        mixer.scores[1] = looped([0, 16384]);
        for _ in 0..36_000 {
            mixer.frame(48_000);
        }
        let [old, new] = mixer.frame(48_000);
        assert!((old - new).abs() < 0.0001 && old > 0.35);
        for _ in 0..36_000 {
            mixer.frame(48_000);
        }
        assert_eq!(mixer.frame(48_000), [0., 0.5]);
        let paused = mixer.scores[0].position;
        for _ in 0..100 {
            mixer.frame(48_000);
        }
        assert_eq!(mixer.scores[0].position, paused);
        mixer.selected = 0;
        assert_eq!(mixer.frame(48_000), [0., 0.5]);
        assert!(mixer.frame(48_000)[0] > 0.);
        assert_ne!(mixer.scores[0].position, paused);
    }

    #[test]
    fn speech_uses_device_clock_and_interrupt_empties_the_queue() {
        let mut mixer = Mixer::default();
        mixer.voice(vec![0.5; RATE as usize]);
        for _ in 0..44_100 {
            assert_eq!(mixer.frame(44_100), [0.5; 2]);
        }
        assert_eq!(mixer.frame(44_100), [0.; 2]);
        assert!(mixer.level() > 0.9);
        mixer.voice(vec![0.5; 100]);
        mixer.interrupt();
        assert_eq!(mixer.level(), 0.);
        assert_eq!(mixer.frame(48_000), [0.; 2]);
    }

    #[test]
    fn score_loops_and_ducks_while_effects_play_once() {
        let mut mixer = Mixer {
            scores: [looped([0, 16384]), Score::default()],
            volume: [1., 1.],
            ..Mixer::default()
        };
        mixer.effects[0] = Some(Clip {
            frames: vec![[8192, 0]; 10000],
            rate: 48_000,
        });
        mixer.cue(Cue::Select, 0.);
        assert_eq!(mixer.frame(48_000)[0], 0.);
        for _ in 0..120 {
            mixer.frame(48_000);
        }
        assert!(mixer.frame(48_000)[0] > 0.1);
        for _ in 0..48_000 {
            mixer.frame(48_000);
        }
        let loud = mixer.frame(48_000);
        assert_eq!(loud[0], 0.);
        assert!(loud[1] > 0.48);
        mixer.listening = true;
        for _ in 0..10_000 {
            mixer.frame(48_000);
        }
        assert!((mixer.frame(48_000)[1] - 0.16).abs() < 0.001);
        mixer.voice(vec![0.; RATE as usize / 2]);
        for _ in 0..10_000 {
            mixer.frame(48_000);
        }
        assert!((mixer.frame(48_000)[1] - 0.06).abs() < 0.001);
        assert_eq!(mixer.level(), 0.);
    }

    #[test]
    fn impact_ducks_the_score_and_mute_fades_without_a_step() {
        let mut mixer = Mixer {
            scores: [looped([0; 2]), Score::default()],
            volume: [1., 1.],
            gains: [1., 1.],
            ..Mixer::default()
        };
        mixer.cue(Cue::Deploy, 0.);
        for _ in 0..9_600 {
            mixer.frame(48_000);
        }
        assert!((mixer.gains[0] - 0.68).abs() < 0.001);
        assert_eq!(mixer.gains[1], 1.);
        for _ in 0..60_000 {
            mixer.frame(48_000);
        }
        assert!(mixer.gains[0] > 0.99);
        mixer.volume = [0.; 2];
        mixer.frame(48_000);
        assert!(mixer.gains.iter().all(|&gain| gain > 0.98));
        for _ in 0..3_360 {
            mixer.frame(48_000);
        }
        assert!(mixer.gains.iter().all(|&gain| gain < 0.0001));
    }

    #[test]
    fn late_score_decode_still_fades_in_and_never_restarts_on_loop() {
        let mut mixer = Mixer {
            volume: [1., 0.],
            ..Mixer::default()
        };
        for _ in 0..48_000 {
            mixer.frame(48_000);
        }
        mixer.scores[0] = looped([16384; 2]);
        assert!(mixer.frame(48_000)[0] < 0.001);
        for _ in 0..48_000 {
            mixer.frame(48_000);
        }
        assert!(mixer.frame(48_000)[0] > 0.49);
    }

    #[test]
    fn changing_speech_is_brighter_than_sustained_speech() {
        let mut mixer = Mixer::default();
        mixer.voice(vec![0.2; 2400]);
        mixer.voice([0.2, -0.2].repeat(1200));
        for _ in 0..4800 {
            mixer.frame(48_000);
        }
        assert!(mixer.brightness() < 0.05);
        for _ in 0..4800 {
            mixer.frame(48_000);
        }
        assert!(mixer.brightness() > 0.95);
        mixer.interrupt();
        assert_eq!(mixer.brightness(), 0.);
    }

    #[test]
    fn stereo_steps_follow_the_object_without_driving_the_mouth() {
        let mut mixer = Mixer {
            volume: [0., 0.55],
            ..Mixer::default()
        };
        mixer.effects[0] = Some(Clip {
            frames: vec![[12000, 12000]; 8192],
            rate: 48_000,
        });
        for side in [-1., 1.] {
            mixer.cue(Cue::Step, side);
            let mut power = [0., 0.];
            for _ in 0..4800 {
                let [l, r] = mixer.frame(48_000);
                power[0] += l * l;
                power[1] += r * r;
            }
            if side < 0. {
                power.reverse();
            }
            assert!(power[0] > 0. && power[1] > power[0] * 4.);
            assert!(mixer.voices.is_empty());
            assert_eq!(mixer.level(), 0.);
        }
    }

    #[test]
    fn partial_score_waits_for_the_next_chunk_before_looping() {
        let clip = |sample| Clip {
            frames: vec![[sample, 0]],
            rate: 48_000,
        };
        let mut mixer = Mixer {
            volume: [1., 0.],
            gains: [1., 0.],
            ..Mixer::default()
        };
        mixer.scores[0].chunks.push(clip(8192));
        assert_eq!(mixer.frame(48_000), [0.25, 0.]);
        assert_eq!(mixer.frame(48_000), [0., 0.]);
        mixer.scores[0].chunks.push(clip(16384));
        mixer.scores[0].complete = true;
        assert_eq!(mixer.frame(48_000), [0.5, 0.]);
        assert_eq!(mixer.frame(48_000), [0.25, 0.]);
        assert_eq!(mixer.frame(8_000), [0.5, 0.]);
        assert_eq!(mixer.frame(8_000), [0.5, 0.]);
    }
}
