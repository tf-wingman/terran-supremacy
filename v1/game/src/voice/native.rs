use super::{Signal, pcm};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{Device, FromSample, Sample, SampleFormat, SizedSample, Stream, StreamConfig};
use std::sync::{Arc, Mutex, mpsc::Sender};

pub struct Input {
    stream: Option<Stream>,
    rate: u32,
    data: Arc<Mutex<Vec<f32>>>,
    sender: Sender<Signal>,
}

fn capture<T: SizedSample + Sample + Send + 'static>(
    device: &Device,
    config: StreamConfig,
    samples: Arc<Mutex<Vec<f32>>>,
    sender: Sender<Signal>,
) -> Result<Stream, String>
where
    f32: FromSample<T>,
{
    let channels = config.channels as usize;
    let limit = config.sample_rate as usize * 30;
    device
        .build_input_stream(
            config,
            move |data: &[T], _| {
                if let Ok(mut v) = samples.try_lock() {
                    let left = limit.saturating_sub(v.len());
                    v.extend(
                        data.chunks(channels)
                            .take(left)
                            .map(|frame| frame[0].to_sample::<f32>()),
                    );
                }
            },
            move |e| {
                if !matches!(
                    e.kind(),
                    cpal::ErrorKind::Xrun | cpal::ErrorKind::RealtimeDenied
                ) {
                    let _ = sender.send(Signal::Error("Microphone interrupted".into()));
                }
            },
            None,
        )
        .map_err(|_| "Could not open the microphone".to_string())
}

impl Input {
    pub fn open(sender: Sender<Signal>) -> Result<Self, String> {
        let device = cpal::default_host()
            .default_input_device()
            .ok_or("No microphone detected")?;
        let settings = device
            .default_input_config()
            .map_err(|_| "Check the microphone settings")?;
        let config = settings.config();
        let rate = config.sample_rate;
        let data = Arc::new(Mutex::new(Vec::with_capacity(30 * rate as usize)));
        let build = match settings.sample_format() {
            SampleFormat::F32 => capture::<f32>,
            SampleFormat::I16 => capture::<i16>,
            SampleFormat::I32 => capture::<i32>,
            SampleFormat::U16 => capture::<u16>,
            _ => return Err("Unsupported microphone format".into()),
        };
        let stream = build(&device, config, data.clone(), sender.clone())?;
        stream.play().map_err(|_| "Could not start recording")?;
        let _ = sender.send(Signal::Live);
        Ok(Self {
            stream: Some(stream),
            data,
            rate,
            sender,
        })
    }

    pub fn finish(&mut self) -> Result<(), String> {
        self.stream.take();
        let samples = self.data.lock().map_err(|_| "Microphone unavailable")?;
        let _ = self.sender.send(Signal::Audio(pcm(&samples, self.rate)));
        Ok(())
    }
}
