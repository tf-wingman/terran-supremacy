//! Web Audio owns playback timing, even if the renderer misses a frame.
use super::{
    Cue, EFFECTS, MUSIC,
    cues::{Director, Layer},
    mic::Input,
    signal::{RATE, Speech, brightness, level},
};
use std::{cell::RefCell, collections::VecDeque, rc::Rc};
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{
    AnalyserNode, AudioBuffer, AudioBufferSourceNode, AudioContext, AudioContextState, AudioNode,
    AudioScheduledSourceNode, GainNode,
};

fn play(
    context: &AudioContext,
    bus: &AudioNode,
    buffer: &AudioBuffer,
    when: f64,
    repeat: bool,
) -> Result<AudioBufferSourceNode, JsValue> {
    let source = context.create_buffer_source()?;
    source.set_buffer(Some(buffer));
    source.set_loop(repeat);
    source.connect_with_audio_node(bus)?;
    source.start_with_when(when)?;
    Ok(source)
}

fn start_score(ctx: &AudioContext, bus: &GainNode, buffer: &AudioBuffer) -> Result<(), JsValue> {
    // Fade in the start of this continuous loop exactly once, independently
    // of ducking or volume changes scheduled on the score bus.
    let intro = ctx.create_gain()?;
    intro.connect_with_audio_node(bus)?;
    intro.gain().set_value(0.);
    let start = ctx.current_time();
    intro.gain().set_target_at_time(1., start, 0.22)?;
    play(ctx, &intro, buffer, start, true)?;
    Ok(())
}

#[derive(Default)]
struct Effect {
    buffer: Option<AudioBuffer>,
    pending: Vec<(f64, Layer)>,
}

fn play_layer(
    ctx: &AudioContext,
    bus: &GainNode,
    buffer: &AudioBuffer,
    layer: Layer,
    start: f64,
) -> Result<(), JsValue> {
    let when = start + layer.delay;
    let end = when + layer.duration;
    let source = ctx.create_buffer_source()?;
    source.set_buffer(Some(buffer));
    source.playback_rate().set_value(layer.speed as f32);
    let envelope = ctx.create_gain()?;
    let gain = envelope.gain();
    gain.set_value_at_time(0., when)?;
    gain.linear_ramp_to_value_at_time(layer.gain, when + Layer::ATTACK)?;
    gain.set_value_at_time(layer.gain, end - layer.release())?;
    gain.linear_ramp_to_value_at_time(0., end)?;
    let panner = ctx.create_stereo_panner()?;
    panner.pan().set_value(layer.pan);
    source.connect_with_audio_node(&envelope)?;
    envelope.connect_with_audio_node(&panner)?;
    panner.connect_with_audio_node(bus)?;
    source.start_with_when_and_grain_offset(when, layer.offset)?;
    AudioScheduledSourceNode::stop_with_when(&source, end)?;
    Ok(())
}

struct Output {
    context: AudioContext,
    score: GainNode,
    effects: GainNode,
    bank: Rc<RefCell<[Effect; 6]>>,
    director: Director,
    meter: AnalyserNode,
    voices: VecDeque<(AudioBufferSourceNode, f64)>,
}

impl Drop for Output {
    fn drop(&mut self) {
        let _ = self.context.close();
    }
}

impl Output {
    fn new(volume: [f32; 2]) -> Result<Self, JsValue> {
        let context = AudioContext::new()?;
        let score = context.create_gain()?;
        let effects = context.create_gain()?;
        let meter = context.create_analyser()?;
        meter.set_fft_size(1024);
        score.gain().set_value(volume[0]);
        effects.gain().set_value(volume[1]);
        score.connect_with_audio_node(&context.destination())?;
        effects.connect_with_audio_node(&context.destination())?;
        meter.connect_with_audio_node(&context.destination())?;
        let output = Self {
            context,
            score,
            effects,
            bank: Default::default(),
            director: Director::default(),
            meter,
            voices: VecDeque::new(),
        };
        for (index, bytes) in EFFECTS.iter().chain([&MUSIC]).enumerate() {
            output.decode(index, bytes);
        }
        Ok(output)
    }

    fn decode(&self, index: usize, bytes: &[u8]) {
        // decodeAudioData detaches its ArrayBuffer, so never pass a view of WASM memory.
        let data = js_sys::Uint8Array::from(bytes);
        let Ok(decoding) = self.context.decode_audio_data(&data.buffer()) else {
            return;
        };
        let bank = Rc::downgrade(&self.bank);
        let ctx = self.context.clone();
        let effects = self.effects.clone();
        let score = self.score.clone();
        spawn_local(async move {
            let Ok(buffer) = JsFuture::from(decoding)
                .await
                .and_then(|v| v.dyn_into::<AudioBuffer>())
            else {
                return;
            };
            let Some(bank) = bank.upgrade() else { return };
            if let Some(effect) = bank.borrow_mut().get_mut(index) {
                let now = ctx.current_time();
                for (requested, layer) in effect.pending.drain(..) {
                    if now - requested < 0.25 {
                        let _ = play_layer(&ctx, &effects, &buffer, layer, now);
                    }
                }
                effect.buffer = Some(buffer);
            } else {
                let _ = start_score(&ctx, &score, &buffer);
            }
        });
    }

    fn queue(&mut self, samples: &[f32]) -> Result<(), JsValue> {
        if samples.is_empty() {
            return Ok(());
        }
        let now = self.context.current_time();
        while self.voices.front().is_some_and(|(_, end)| *end <= now) {
            self.voices.pop_front();
        }
        let when = self.voices.back().map_or(now + 0.045, |(_, end)| *end);
        if when - now > 120. {
            return Err(JsValue::UNDEFINED);
        }
        let buffer = self
            .context
            .create_buffer(1, samples.len() as u32, RATE as f32)?;
        buffer.copy_to_channel(samples, 0)?;
        let source = play(&self.context, &self.meter, &buffer, when, false)?;
        self.voices.push_back((source, when + buffer.duration()));
        Ok(())
    }

    fn mix(&self, volume: [f32; 2], listening: bool) {
        let now = self.context.current_time();
        let tail = self.voices.back().map_or(now, |(_, end)| *end);
        let impact = self.director.impact_until;
        // Schedule releases on the audio clock even if the game goes idle.
        // A fresh packet of speech replaces the previous release time.
        for (bus, gain) in [self.score.gain(), self.effects.gain()]
            .into_iter()
            .enumerate()
        {
            let _ = gain.cancel_scheduled_values(now);
            let mut current = gain.value();
            let mut schedule = |at| {
                let target = self.director.targets(volume, listening, at < tail, at)[bus];
                let time = Director::fade(bus, current, target);
                let _ = gain.set_target_at_time(target, at, time.into());
                current = target;
            };
            schedule(now);
            if tail > now {
                schedule(tail);
            }
            if !listening && impact > now.max(tail) {
                schedule(impact);
            }
        }
    }
}

pub struct Audio {
    input: Option<Rc<Input>>,
    output: Option<Output>,
    speech: Speech,
    volume: [f32; 2],
    error: Option<&'static str>,
}

impl Default for Audio {
    fn default() -> Self {
        Self {
            input: None,
            output: None,
            speech: Speech::default(),
            volume: super::DEFAULT_VOLUME,
            error: None,
        }
    }
}

impl Audio {
    /// Only resume in response to an operator gesture. Never open a microphone here.
    pub fn unlock(&mut self) {
        if self.output.is_none() {
            self.output = Output::new(self.volume).ok();
        }
        if let Some(output) = &self.output
            && output.context.state() == AudioContextState::Suspended
        {
            let _ = output.context.resume();
        }
    }

    pub fn listen(&mut self, active: bool) {
        if active == self.input.is_some() {
            return;
        }
        if active {
            self.unlock();
            self.input = self
                .output
                .as_ref()
                .and_then(|o| Input::open(&o.context).ok());
            if self.input.is_none() {
                self.error = Some("Voice requires microphone access on localhost or HTTPS.");
            }
        } else {
            self.input = None
        }
        if let Some(output) = &self.output {
            output.mix(self.volume, self.input.is_some())
        }
    }

    pub fn drain(&mut self) -> Vec<u8> {
        // Withhold buffered audio immediately on revocation, even if the UI
        // has not polled the error and released the stream yet.
        self.input
            .as_ref()
            .filter(|i| i.active())
            .map(|i| i.drain())
            .unwrap_or_default()
    }

    /// False while permission is pending, as well as after a stop or failure.
    pub fn listening(&self) -> bool {
        self.input.as_ref().is_some_and(|i| i.active())
    }

    pub fn voice(&mut self, pcm: &[u8]) {
        let Some(output) = &mut self.output else {
            self.error = Some("Click to enable audio for Emma.");
            return;
        };
        if output.queue(&self.speech.decode(pcm)).is_err() {
            self.error = Some("Could not play Emma’s audio.");
        }
        output.mix(self.volume, self.input.is_some());
    }

    pub fn interrupt(&mut self) {
        self.speech = Speech::default();
        if let Some(output) = &mut self.output {
            for (source, _) in output.voices.drain(..) {
                let _ = AudioScheduledSourceNode::stop(&source);
                let _ = source.disconnect();
            }
            output.mix(self.volume, self.input.is_some());
        }
    }

    fn metrics(&self) -> (f32, f32) {
        let Some(output) = &self.output else {
            return (0., 0.);
        };
        if !output
            .voices
            .back()
            .is_some_and(|(_, end)| *end > output.context.current_time())
        {
            return (0., 0.);
        }
        let mut samples = [0.; 1024];
        output.meter.get_float_time_domain_data(&mut samples);
        let rate = output.context.sample_rate() as u32;
        let count = (rate as usize * 16 / 1000).min(samples.len());
        let samples = &samples[samples.len() - count..];
        let power = samples.iter().map(|s| s * s).sum::<f32>() / count as f32;
        let differences = samples
            .array_windows::<2>()
            .map(|[a, b]| (b - a).powi(2))
            .sum::<f32>()
            / (count - 1) as f32;
        (level(power), brightness(power, differences, rate))
    }

    pub fn level(&self) -> f32 {
        self.metrics().0
    }

    pub fn brightness(&self) -> f32 {
        self.metrics().1
    }

    pub fn volume(&mut self, music: f32, effects: f32) {
        let volume = [music.clamp(0., 1.), effects.clamp(0., 1.)];
        if self.volume == volume {
            return;
        }
        self.volume = volume;
        if let Some(output) = &self.output {
            output.mix(volume, self.input.is_some());
        }
    }

    /// Horizontal screen position, from -1 at port to +1 at starboard.
    pub fn cue_at(&mut self, cue: Cue, pan: f32) {
        self.unlock();
        let Some(output) = &mut self.output else {
            return;
        };
        if self.volume[1] == 0. {
            return;
        }
        let now = output.context.current_time();
        let impact = output.director.impact_until;
        let mut bank = output.bank.borrow_mut();
        for layer in output.director.trigger(cue, pan, now) {
            let effect = &mut bank[layer.sample as usize];
            if let Some(buffer) = &effect.buffer {
                let _ = play_layer(&output.context, &output.effects, buffer, layer, now);
            } else if effect.pending.len() < 8 {
                effect.pending.push((now, layer));
            }
        }
        if output.director.impact_until > impact {
            output.mix(self.volume, self.input.is_some());
        }
    }

    pub fn error(&mut self) -> Option<String> {
        if self.input.as_ref().is_some_and(|i| i.failed.get()) {
            self.listen(false);
            self.error = Some("Check microphone permissions and try again.");
        }
        self.error.take().map(String::from)
    }
}
