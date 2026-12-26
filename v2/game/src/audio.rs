//! Keep one Audio value in a Bevy non-send resource across panel and page changes.
//! The device opens on a user gesture and the mic only opens on listen(true).
mod cues;
#[cfg(target_arch = "wasm32")]
mod mic;
#[cfg(not(target_arch = "wasm32"))]
mod mix;
#[cfg(not(target_arch = "wasm32"))]
mod native;
mod signal;
#[cfg(target_arch = "wasm32")]
mod web;

#[cfg(not(target_arch = "wasm32"))]
pub use native::Audio;
#[cfg(target_arch = "wasm32")]
pub use web::Audio;

pub use cues::Cue;

impl Audio {
    pub fn cue(&mut self, cue: Cue) {
        self.cue_at(cue, 0.);
    }
}

pub(crate) const DEFAULT_VOLUME: [f32; 2] = [0.66, 0.55];
const SCORES: [&[u8]; 2] = [
    include_bytes!("../assets/audio/orbital-dawn.ogg"),
    include_bytes!("../assets/audio/voyage.ogg"),
];
const MUSIC: &[u8] = SCORES[0];
const EFFECTS: [&[u8]; 6] = [
    include_bytes!("../assets/audio/select.ogg"),
    include_bytes!("../assets/audio/dock.ogg"),
    include_bytes!("../assets/audio/confirm.ogg"),
    include_bytes!("../assets/audio/servo.ogg"),
    include_bytes!("../assets/audio/cancel.ogg"),
    include_bytes!("../assets/audio/launch.ogg"),
];

#[cfg(all(test, not(target_arch = "wasm32")))]
#[test]
fn embedded_audio_starts_with_decodable_mono_or_stereo_vorbis() {
    use lewton::inside_ogg::OggStreamReader;
    use std::io::Cursor;

    for bytes in EFFECTS.into_iter().chain(SCORES) {
        let mut stream = OggStreamReader::new(Cursor::new(bytes)).unwrap();
        assert!((1..=2).contains(&stream.ident_hdr.audio_channels));
        assert!(stream.read_dec_packet_itl().unwrap().is_some());
    }
}
