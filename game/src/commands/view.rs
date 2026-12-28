//! Only local settings exposed by the editor. No device or voice controls.
use super::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
pub enum Track {
    #[serde(rename = "Orbital Dawn")]
    OrbitalDawn,
    Voyage,
}

impl Track {
    // Match the order of the score selector and audio::SCORES.
    pub const ALL: [Self; 2] = [Self::OrbitalDawn, Self::Voyage];
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Backdrop {
    BlackHole,
    WhiteHole,
    Gravastar,
    Stars,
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
    pub zoom: Option<i16>,
    pub zoom_delta: Option<i16>,
    pub sky: Option<Backdrop>,
    pub motion: Option<bool>,
    pub grid: Option<bool>,
    pub snap: Option<bool>,
    pub labels: Option<bool>,
}

impl AdjustView {
    pub(super) fn validate(&self) -> Result<(), String> {
        for (name, level, delta, low, high) in [
            ("music", self.music, self.music_delta, 0, 100),
            ("effects", self.effects, self.effects_delta, 0, 100),
            ("zoom", self.zoom, self.zoom_delta, 8, 400),
        ] {
            if level.is_some() && delta.is_some() {
                return Err(format!("Choose either {name} or {name}_delta."));
            }
            if level.is_some_and(|value| !(low..=high).contains(&value)) {
                return Err(format!("Set {name} between {low} and {high} percent."));
            }
            if delta.is_some_and(|value| !(-100..=100).contains(&value)) {
                return Err(format!("Use -100 to 100 points for {name}_delta."));
            }
        }
        Ok(())
    }
}
