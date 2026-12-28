//! CPAL streams are owned by the editor. Dropping an input also discards its
//! private queue, so an old turn cannot leak into a new voice session.
use super::{
    Cue, EFFECTS, SCORES,
    mix::{Clip, Mixer},
    signal::{Capture, Speech},
};
use cpal::{
    BufferSize, Device, ErrorKind, FromSample, SampleFormat, SizedSample, Stream, StreamConfig,
    SupportedBufferSize, SupportedStreamConfig,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use std::{
    sync::{
        Arc, Mutex, Weak,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

type Shared<T> = Arc<Mutex<T>>;

struct DeviceStream<T> {
    _stream: Stream,
    data: Shared<T>,
    failed: Arc<AtomicBool>,
}

fn report(failed: Arc<AtomicBool>) -> impl FnMut(cpal::Error) {
    move |e| {
        if !matches!(
            e.kind(),
            ErrorKind::Xrun | ErrorKind::RealtimeDenied | ErrorKind::DeviceChanged
        ) {
            failed.store(true, Ordering::Relaxed);
        }
    }
}

/// Prefer 10 ms callbacks. Some devices only allow specific sizes inside
/// the reported range. In that case let the host choose its own buffer.
fn open<T>(
    settings: SupportedStreamConfig,
    mut build: impl FnMut(StreamConfig) -> Result<T, cpal::Error>,
) -> Option<T> {
    let mut config = settings.config();
    if let SupportedBufferSize::Range { min, max } = *settings.buffer_size() {
        config.buffer_size = BufferSize::Fixed((config.sample_rate / 100).clamp(min, max));
        match build(config) {
            Ok(stream) => return Some(stream),
            Err(err)
                if matches!(
                    err.kind(),
                    ErrorKind::UnsupportedConfig
                        | ErrorKind::UnsupportedOperation
                        | ErrorKind::InvalidInput
                ) => {}
            Err(_) => return None,
        }
    }
    build(settings.config()).ok()
}

fn microphone<T: SizedSample + Send + 'static>(
    device: &Device,
    config: StreamConfig,
) -> Result<DeviceStream<Capture>, cpal::Error>
where
    f32: FromSample<T>,
{
    let channels = config.channels as usize;
    let data = Arc::new(Mutex::new(Capture::new(config.sample_rate)));
    let recording = data.clone();
    let failed = Arc::new(AtomicBool::new(false));
    let stream = device.build_input_stream(
        config,
        move |input: &[T], _| {
            if let Ok(mut capture) = recording.try_lock() {
                for frame in input.chunks_exact(channels) {
                    capture.push(
                        frame.iter().map(|&s| s.to_sample::<f32>()).sum::<f32>() / channels as f32,
                    );
                }
            }
        },
        report(failed.clone()),
        None,
    )?;
    stream.play()?;
    Ok(DeviceStream {
        _stream: stream,
        data,
        failed,
    })
}

fn speakers<T: SizedSample + FromSample<f32> + Send + 'static>(
    device: &Device,
    config: StreamConfig,
    data: Shared<Mixer>,
) -> Result<DeviceStream<Mixer>, cpal::Error> {
    let channels = config.channels as usize;
    let playing = data.clone();
    let failed = Arc::new(AtomicBool::new(false));
    let stream = device.build_output_stream(
        config,
        move |output: &mut [T], _| {
            // CPAL pre-silences the buffer. Never block the device waiting for the UI.
            if let Ok(mut mixer) = playing.try_lock() {
                for frame in output.chunks_exact_mut(channels) {
                    let [left, right] = mixer.frame(config.sample_rate);
                    if channels == 1 {
                        frame[0] = T::from_sample((left + right) * 0.5);
                    } else {
                        frame[0] = T::from_sample(left);
                        frame[1] = T::from_sample(right);
                    }
                }
            }
        },
        report(failed.clone()),
        None,
    )?;
    stream.play()?;
    Ok(DeviceStream {
        _stream: stream,
        data,
        failed,
    })
}

fn open_input() -> Option<DeviceStream<Capture>> {
    let device = cpal::default_host().default_input_device()?;
    let settings = device.default_input_config().ok()?;
    let build = match settings.sample_format() {
        SampleFormat::F32 => microphone::<f32>,
        SampleFormat::I16 => microphone::<i16>,
        SampleFormat::U16 => microphone::<u16>,
        SampleFormat::I32 => microphone::<i32>,
        SampleFormat::F64 => microphone::<f64>,
        _ => return None,
    };
    open(settings, |config| build(&device, config))
}

fn open_output(data: Shared<Mixer>) -> Option<DeviceStream<Mixer>> {
    let device = cpal::default_host().default_output_device()?;
    let settings = device.default_output_config().ok()?;
    let build = match settings.sample_format() {
        SampleFormat::F32 => speakers::<f32>,
        SampleFormat::I16 => speakers::<i16>,
        SampleFormat::U16 => speakers::<u16>,
        SampleFormat::I32 => speakers::<i32>,
        SampleFormat::F64 => speakers::<f64>,
        _ => return None,
    };
    open(settings, |config| build(&device, config, data.clone()))
}

pub struct Audio {
    input: Option<DeviceStream<Capture>>,
    output: Option<DeviceStream<Mixer>>,
    mixer: Shared<Mixer>,
    requested: [bool; SCORES.len()],
    last_attempt: Option<Instant>,
    speech: Speech,
    error: Option<&'static str>,
    reported: bool,
}

fn decode_score(decoder: Weak<Mutex<Mixer>>, index: usize) {
    let done = Clip::decode(SCORES[index], 24_000, |chunk| {
        let Some(shared) = decoder.upgrade() else {
            return false;
        };
        shared.lock().unwrap().scores[index].chunks.push(chunk);
        true
    });
    if done.is_some()
        && let Some(shared) = decoder.upgrade()
    {
        shared.lock().unwrap().scores[index].complete = true;
    }
}

impl Default for Audio {
    fn default() -> Self {
        let mut mixer = Mixer::default();
        mixer.volume = super::DEFAULT_VOLUME;
        let shared = Arc::new(Mutex::new(mixer));
        let decoder = Arc::downgrade(&shared);
        std::thread::spawn(move || {
            for (index, bytes) in EFFECTS.iter().enumerate() {
                Clip::decode(bytes, usize::MAX, |clip| {
                    let Some(shared) = decoder.upgrade() else {
                        return false;
                    };
                    shared.lock().unwrap().effects[index] = Some(clip);
                    true
                });
            }
            decode_score(decoder, 0);
        });
        Self {
            input: None,
            output: None,
            mixer: shared,
            requested: [true, false],
            last_attempt: None,
            speech: Speech::default(),
            error: None,
            reported: false,
        }
    }
}

impl Audio {
    pub fn unlock(&mut self) {
        if self
            .output
            .as_ref()
            .is_some_and(|d| d.failed.load(Ordering::Relaxed))
        {
            self.output = None;
            self.interrupt();
            self.last_attempt = None;
        }
        if self.output.is_none()
            && self
                .last_attempt
                .is_none_or(|t| t.elapsed() > Duration::from_secs(5))
        {
            self.last_attempt = Some(Instant::now());
            self.output = open_output(self.mixer.clone());
            if self.output.is_some() {
                self.reported = false;
            }
        }
    }

    pub fn listen(&mut self, active: bool) {
        if active == self.input.is_some() {
            return;
        }
        self.input = if active { open_input() } else { None };
        if active && self.input.is_none() {
            self.error = Some("Microphone unavailable. Check the input device and permissions.")
        }
        self.mixer.lock().unwrap().listening = self.input.is_some();
    }

    pub fn drain(&mut self) -> Vec<u8> {
        self.active_input()
            .map(|i| i.data.lock().unwrap().drain())
            .unwrap_or_default()
    }

    fn active_input(&self) -> Option<&DeviceStream<Capture>> {
        self.input
            .as_ref()
            .filter(|d| !d.failed.load(Ordering::Relaxed))
    }

    pub fn listening(&self) -> bool {
        self.active_input().is_some()
    }

    pub fn voice(&mut self, pcm: &[u8]) {
        self.unlock();
        if self.output.is_none() {
            if !self.reported {
                self.error = Some("No audio output available for Emma.");
                self.reported = true;
            }
            return;
        }
        let samples = self.speech.decode(pcm);
        self.mixer.lock().unwrap().voice(samples);
    }

    pub fn interrupt(&mut self) {
        self.mixer.lock().unwrap().interrupt();
        self.speech = Speech::default();
        self.reported = false;
    }

    /// Horizontal screen position, from -1 at port to +1 at starboard.
    pub fn cue_at(&mut self, cue: Cue, pan: f32) {
        self.unlock();
        if self.output.is_some() {
            self.mixer.lock().unwrap().cue(cue, pan);
        }
    }

    pub fn volume(&mut self, music: f32, effects: f32) {
        self.mixer.lock().unwrap().volume = [music.clamp(0., 1.), effects.clamp(0., 1.)];
    }

    pub fn soundtrack(&mut self, index: usize) {
        let Some(requested) = self.requested.get_mut(index) else {
            return;
        };
        self.mixer.lock().unwrap().selected = index;
        if !*requested {
            *requested = true;
            let decoder = Arc::downgrade(&self.mixer);
            std::thread::spawn(move || decode_score(decoder, index));
        }
    }

    pub fn level(&self) -> f32 {
        self.output
            .as_ref()
            .filter(|d| !d.failed.load(Ordering::Relaxed))
            .map_or(0., |d| d.data.lock().unwrap().level())
    }

    pub fn brightness(&self) -> f32 {
        self.output
            .as_ref()
            .filter(|d| !d.failed.load(Ordering::Relaxed))
            .map_or(0., |d| d.data.lock().unwrap().brightness())
    }

    pub fn error(&mut self) -> Option<String> {
        if self
            .input
            .as_ref()
            .is_some_and(|d| d.failed.load(Ordering::Relaxed))
        {
            self.listen(false);
            self.error = Some("Microphone disconnected. Select voice mode to retry.");
        }
        self.error.take().map(String::from)
    }
}

#[test]
fn unsupported_buffer_uses_device_default_but_denied_permission_never_retries() {
    let settings = SupportedStreamConfig::new(
        2,
        48_000,
        SupportedBufferSize::Range {
            min: 128,
            max: 2048,
        },
        SampleFormat::I16,
    );
    let mut attempts = vec![];
    let stream = open(settings, |config| {
        attempts.push(config.buffer_size);
        match config.buffer_size {
            BufferSize::Fixed(_) => Err(ErrorKind::UnsupportedConfig.into()),
            BufferSize::Default => Ok(()),
        }
    });
    assert!(stream.is_some());
    assert_eq!(attempts, [BufferSize::Fixed(480), BufferSize::Default]);
    attempts.clear();
    assert!(
        open::<()>(settings, |config| {
            attempts.push(config.buffer_size);
            Err(ErrorKind::PermissionDenied.into())
        })
        .is_none()
    );
    assert_eq!(attempts, [BufferSize::Fixed(480)]);
}
