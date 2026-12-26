//! Only local settings exposed by the editor. No device or voice controls.
use super::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
pub enum Track {
    #[serde(rename = "Orbital Dawn")]
    OrbitalDawn,
    Voyage,
}

impl Track {
    // Match the order of the score selector and audio::SCORES.
    pub const ALL: [Self; 2] = [Self::OrbitalDawn, Self::Voyage];
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdjustView {
    pub track: Option<Track>,
    pub mute: Option<bool>,
    pub music: Option<i16>,
    pub music_delta: Option<i16>,
    pub effects: Option<i16>,
    pub effects_delta: Option<i16>,
}

impl AdjustView {
    pub(super) fn validate(&self) -> Result<(), String> {
        for (name, level, delta) in [
            ("music", self.music, self.music_delta),
            ("effects", self.effects, self.effects_delta),
        ] {
            if level.is_some() && delta.is_some() {
                return Err(format!("Choose either {name} or {name}_delta."));
            }
            if level.is_some_and(|value| !(0..=100).contains(&value)) {
                return Err(format!("Set {name} between 0 and 100 percent."));
            }
            if delta.is_some_and(|value| !(-100..=100).contains(&value)) {
                return Err(format!("Use -100 to 100 points for {name}_delta."));
            }
        }
        Ok(())
    }
}
