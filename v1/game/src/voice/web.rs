use super::{Signal, pcm};
use std::{cell::RefCell, rc::Rc, sync::mpsc::Sender};
use wasm_bindgen::{JsCast, JsValue, closure::Closure};
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{
    AudioBuffer, AudioContext, Blob, BlobEvent, MediaRecorder, MediaStream, MediaStreamConstraints,
    MediaStreamTrack,
};

struct Tracks(MediaStream);
impl Drop for Tracks {
    fn drop(&mut self) {
        for track in self.0.get_tracks().iter() {
            if let Ok(t) = track.dyn_into::<MediaStreamTrack>() {
                t.stop();
            }
        }
    }
}

struct Recording {
    recorder: MediaRecorder,
    _tracks: Tracks,
    _on_audio: Closure<dyn FnMut(BlobEvent)>,
    _on_error: Closure<dyn FnMut()>,
}

impl Drop for Recording {
    fn drop(&mut self) {
        self.recorder.set_ondataavailable(None);
        self.recorder.set_onerror(None);
        let _ = self.recorder.stop();
    }
}

async fn decode(blob: Blob) -> Result<Vec<u8>, JsValue> {
    let bytes = JsFuture::from(blob.array_buffer()).await?.dyn_into()?;
    let context = AudioContext::new()?;
    let result = async {
        let audio: AudioBuffer = JsFuture::from(context.decode_audio_data(&bytes)?)
            .await?
            .dyn_into()?;
        Ok(pcm(&audio.get_channel_data(0)?, audio.sample_rate() as u32))
    }
    .await;
    let _ = context.close();
    result
}

fn start(tracks: Tracks, tx: Sender<Signal>) -> Result<Recording, JsValue> {
    let recorder = MediaRecorder::new_with_media_stream(&tracks.0)?;
    let error_tx = tx.clone();
    let on_error = Closure::<dyn FnMut()>::new(move || {
        let _ = error_tx.send(Signal::Error("Microphone interrupted".into()));
    });
    let on_audio = Closure::<dyn FnMut(BlobEvent)>::new(move |event: BlobEvent| {
        let tx = tx.clone();
        let Some(data) = event.data() else {
            let _ = tx.send(Signal::Error("Empty recording".into()));
            return;
        };
        spawn_local(async move {
            let _ = tx.send(match decode(data).await {
                Ok(bytes) => Signal::Audio(bytes),
                Err(_) => Signal::Error("Could not decode microphone audio".into()),
            });
        });
    });
    let recording = Recording {
        recorder,
        _tracks: tracks,
        _on_audio: on_audio,
        _on_error: on_error,
    };
    recording
        .recorder
        .set_ondataavailable(Some(recording._on_audio.as_ref().unchecked_ref()));
    recording
        .recorder
        .set_onerror(Some(recording._on_error.as_ref().unchecked_ref()));
    recording.recorder.start()?;
    Ok(recording)
}

pub struct Input(Rc<RefCell<Option<Recording>>>);
impl Input {
    pub fn open(tx: Sender<Signal>) -> Result<Self, String> {
        let active = Rc::new(RefCell::new(None));
        let holder = Rc::downgrade(&active);
        let constraints = MediaStreamConstraints::new();
        constraints.set_audio_bool(true);
        let promise = web_sys::window()
            .ok_or("Microphone unavailable")?
            .navigator()
            .media_devices()
            .and_then(|device| device.get_user_media_with_constraints(&constraints))
            .map_err(|_| "Voice requires microphone permission on localhost or HTTPS")?;
        spawn_local(async move {
            let result = JsFuture::from(promise)
                .await
                .and_then(|v| v.dyn_into::<MediaStream>())
                .map(Tracks);
            // Even a permission grant after cancellation must release every track.
            let Some(slot) = holder.upgrade() else {
                return;
            };
            match result.and_then(|tracks| start(tracks, tx.clone())) {
                Ok(capture) => {
                    *slot.borrow_mut() = Some(capture);
                    let _ = tx.send(Signal::Live);
                }
                Err(_) => {
                    let _ = tx.send(Signal::Error("Allow microphone access and retry".into()));
                }
            }
        });
        Ok(Self(active))
    }

    pub fn finish(&mut self) -> Result<(), String> {
        self.0
            .borrow()
            .as_ref()
            .ok_or("No active microphone")?
            .recorder
            .stop()
            .map_err(|_| "Could not stop recording".into())
    }
}
