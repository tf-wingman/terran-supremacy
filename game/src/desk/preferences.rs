//! Device-local display and mix settings. Keep the microphone, conversations,
//! assignments and project state out of this file, including on shared hosts.
use super::Desk;
use editor::{canvas::Sky, commands::Track};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct Settings {
    track: Track,
    music: f32,
    effects: f32,
    mute: bool,
    sky: Sky,
    motion: bool,
    labels: bool,
    grid: bool,
    snap: bool,
    #[serde(default = "vibration_default")]
    vibration: bool,
}

fn vibration_default() -> bool {
    true
}

impl Settings {
    fn read(d: &Desk) -> Self {
        Self {
            track: Track::ALL[d.soundtrack],
            music: d.music,
            effects: d.effects,
            mute: d.mute,
            sky: d.view.sky,
            motion: d.view.motion,
            labels: d.view.labels,
            grid: d.view.grid,
            snap: d.view.snap,
            vibration: d.vibration,
        }
    }

    fn apply(self, d: &mut Desk) {
        d.view.sky = self.sky;
        d.view.motion = self.motion;
        d.view.labels = self.labels;
        d.view.grid = self.grid;
        d.view.snap = self.snap;
        d.vibration = self.vibration;
        d.music = self.music.clamp(0., 1.);
        d.effects = self.effects.clamp(0., 1.);
        d.mute = self.mute;
        d.apply_mix();
        d.soundtrack = self.track as usize;
        d.audio.soundtrack(d.soundtrack);
    }
}

impl Desk {
    pub(super) fn load_settings(&mut self) {
        if let Some(value) = local::read().and_then(|s| serde_json::from_str::<Settings>(&s).ok()) {
            value.apply(self);
        }
        self.preferences = Some(Settings::read(self));
    }

    pub(super) fn save_settings(&mut self) {
        let value = Settings::read(self);
        if self.preferences == Some(value) {
            return;
        }
        // Save once per change, including while permanent storage is disabled.
        self.preferences = Some(value);
        if serde_json::to_string(&value)
            .ok()
            .and_then(local::write)
            .is_none()
        {
            self.show_notice("Could not store settings. Changes apply to this session.");
        }
    }
}

#[cfg(target_arch = "wasm32")]
mod local {
    const KEY: &str = "terran-supremacy.v2.settings";

    fn storage() -> Option<web_sys::Storage> {
        web_sys::window()?.local_storage().ok()?
    }
    pub fn read() -> Option<String> {
        storage()?.get_item(KEY).ok()?
    }
    pub fn write(json: String) -> Option<()> {
        storage()?.set_item(KEY, &json).ok()
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod local {
    use std::{
        env, fs,
        io::Write,
        path::{Path, PathBuf},
    };

    fn file() -> Option<PathBuf> {
        let config = env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .or_else(|| Some(PathBuf::from(env::var_os("HOME")?).join(".config")))?;
        Some(config.join("terran-supremacy/v2/settings.json"))
    }

    pub fn read() -> Option<String> {
        let path = file()?;
        let meta = path.metadata().ok()?;
        if !meta.is_file() || meta.len() > 4096 {
            return None;
        }
        fs::read_to_string(path).ok()
    }

    pub fn write(json: String) -> Option<()> {
        replace(&file()?, &json).ok()
    }

    fn replace(path: &Path, json: &str) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let temp = path.with_extension(format!("{}.tmp", std::process::id()));
        let mut stream = fs::File::create_new(&temp)?;
        let result = stream.write_all(json.as_bytes());
        drop(stream);
        let result = result.and_then(|_| fs::rename(&temp, path));
        if result.is_err() {
            let _ = fs::remove_file(temp);
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_saved_mix_and_sky_do_not_restore_a_session() {
        let mut d = Desk {
            mute: true,
            vibration: false,
            effects: 0.18,
            soundtrack: 1,
            ..Desk::default()
        };
        d.view.sky = Sky::WhiteHole;
        d.view.motion = false;
        d.view.scale = 3.2;
        d.comms.entry = "private".into();
        let settings = Settings::read(&d);
        let raw = serde_json::to_string(&settings).unwrap();
        assert!(!raw.contains("private"));
        let mut other = Desk::default();
        let initial = other.view.scale;
        serde_json::from_str::<Settings>(&raw)
            .unwrap()
            .apply(&mut other);
        assert_eq!(Settings::read(&other), settings);
        assert_eq!(other.view.scale, initial);
        assert!(other.comms.entry.is_empty() && other.comms.voice.mode().is_none());
    }

    #[test]
    fn names_are_stable_and_bad_volume_cannot_overdrive_speakers() {
        let mut d = Desk::default();
        let mut data = serde_json::to_value(Settings::read(&d)).unwrap();
        assert_eq!(data["track"], "Orbital Dawn");
        data.as_object_mut().unwrap().remove("vibration");
        data["music"] = 15.into();
        data["effects"] = (-8).into();
        serde_json::from_value::<Settings>(data.clone())
            .unwrap()
            .apply(&mut d);
        assert_eq!([d.music, d.effects], [1., 0.]);
        assert!(d.vibration);
        data["track"] = "Unknown".into();
        assert!(serde_json::from_value::<Settings>(data).is_err());
    }
}
