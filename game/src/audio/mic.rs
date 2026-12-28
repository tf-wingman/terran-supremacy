//! Capture Web Audio in short mono packets. An outstanding permission dialog
//! never owns the microphone after the operator has turned voice off.
use super::signal::Capture;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
use wasm_bindgen::{JsCast, JsValue, closure::Closure};
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{
    AudioContext, AudioProcessingEvent, MediaStream, MediaStreamAudioSourceNode,
    MediaStreamConstraints, MediaStreamTrack, MediaTrackConstraints, ScriptProcessorNode,
};

struct Tracks(MediaStream);

impl Drop for Tracks {
    fn drop(&mut self) {
        for track in self.0.get_tracks().iter() {
            if let Ok(track) = track.dyn_into::<MediaStreamTrack>() {
                track.set_onended(None);
                track.stop();
            }
        }
    }
}

struct Recording {
    _tracks: Tracks,
    source: MediaStreamAudioSourceNode,
    processor: ScriptProcessorNode,
    _capture: Closure<dyn FnMut(AudioProcessingEvent)>,
    _ended: Closure<dyn FnMut()>,
}

impl Drop for Recording {
    fn drop(&mut self) {
        self.processor.set_onaudioprocess(None);
        let _ = self.source.disconnect();
        let _ = self.processor.disconnect();
    }
}

fn record(context: &AudioContext, tracks: Tracks, input: &Input) -> Result<Recording, JsValue> {
    let source = context.create_media_stream_source(&tracks.0)?;
    // 21 ms at 48 kHz. The processor's output stays silent, so capture never
    // plays back to the same speaker. Dialogue is scheduled independently.
    let processor = context.create_script_processor_with_buffer_size_and_number_of_input_channels_and_number_of_output_channels(1024,1,1)?;
    source.connect_with_audio_node(&processor)?;
    processor.connect_with_audio_node(&context.destination())?;
    let failed = input.failed.clone();
    let ended = Closure::<dyn FnMut()>::new(move || failed.set(true));
    let samples = input.samples.clone();
    let failed = input.failed.clone();
    let mut mono = [0.; 1024];
    let capture =
        Closure::<dyn FnMut(AudioProcessingEvent)>::new(move |event: AudioProcessingEvent| {
            if event
                .input_buffer()
                .and_then(|b| b.copy_from_channel(&mut mono, 0))
                .is_err()
            {
                failed.set(true);
                return;
            }
            let mut buffer = samples.borrow_mut();
            for &sample in &mono {
                buffer.push(sample);
            }
        });
    for track in tracks.0.get_audio_tracks().iter() {
        if let Ok(track) = track.dyn_into::<MediaStreamTrack>() {
            track.set_onended(Some(ended.as_ref().unchecked_ref()));
        }
    }
    processor.set_onaudioprocess(Some(capture.as_ref().unchecked_ref()));
    Ok(Recording {
        _tracks: tracks,
        source,
        processor,
        _capture: capture,
        _ended: ended,
    })
}

pub struct Input {
    active: RefCell<Option<Recording>>,
    samples: Rc<RefCell<Capture>>,
    pub failed: Rc<Cell<bool>>,
}

impl Input {
    pub fn open(context: &AudioContext) -> Result<Rc<Self>, JsValue> {
        let audio = MediaTrackConstraints::new();
        audio.set_echo_cancellation_bool(true);
        audio.set_noise_suppression_bool(true);
        audio.set_auto_gain_control_bool(true);
        audio.set_channel_count_i32(1);
        let constraints = MediaStreamConstraints::new();
        constraints.set_audio_media_track_constraints(&audio);
        let permission = web_sys::window()
            .ok_or(JsValue::UNDEFINED)?
            .navigator()
            .media_devices()?
            .get_user_media_with_constraints(&constraints)?;
        let input = Rc::new(Self {
            active: RefCell::new(None),
            samples: Rc::new(RefCell::new(Capture::new(context.sample_rate() as u32))),
            failed: Rc::new(Cell::new(false)),
        });
        let holder = Rc::downgrade(&input);
        let context = context.clone();
        spawn_local(async move {
            let result = JsFuture::from(permission)
                .await
                .and_then(|v| v.dyn_into::<MediaStream>())
                .map(Tracks);
            // A late grant after cancellation falls through Tracks::drop.
            let Some(input) = holder.upgrade() else {
                return;
            };
            match result.and_then(|tracks| record(&context, tracks, &input)) {
                Ok(recording) => *input.active.borrow_mut() = Some(recording),
                Err(_) => input.failed.set(true),
            }
        });
        Ok(input)
    }

    pub fn drain(&self) -> Vec<u8> {
        self.samples.borrow_mut().drain()
    }

    pub fn active(&self) -> bool {
        self.active.borrow().is_some() && !self.failed.get()
    }
}
