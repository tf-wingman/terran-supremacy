//! A shared cue sheet for CPAL and Web Audio. Each layer crops a recording,
//! with its own onset, pitch, fader and location across the stereo field.

/// Equal-power transition between the two scores. Only select a track when
/// its first samples are available. Reversing a fade picks up where it was.
#[derive(Default)]
pub struct Crossfade {
    target: Option<usize>,
    start: f64,
    from: f64,
}

impl Crossfade {
    pub const SECONDS: f64 = 1.5;

    pub fn select(&mut self, index: usize, now: f64) -> bool {
        if index > 1 || self.target == Some(index) {
            return false;
        }
        self.from = self.position(now).unwrap_or(index as f64);
        self.target = Some(index);
        self.start = now;
        true
    }

    fn position(&self, now: f64) -> Option<f64> {
        let end = self.target? as f64;
        if self.from == end || now >= self.start + Self::SECONDS {
            return Some(end);
        }
        let progress = ((now - self.start) / Self::SECONDS).clamp(0., 1.);
        Some(self.from + (end - self.from) * progress)
    }

    pub fn gains(&self, now: f64) -> [f32; 2] {
        match self.position(now) {
            None => [0., 0.],
            Some(0.) => [1., 0.],
            Some(1.) => [0., 1.],
            Some(position) => {
                let (second, first) = (position * std::f64::consts::FRAC_PI_2).sin_cos();
                [first as f32, second as f32]
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cue {
    Select,
    Dock,
    Confirm,
    Servo,
    Cancel,
    Launch,
    Radial,
    Step,
    Deploy,
    Connect,
    Assign,
    Flight,
    Complete,
    Alert,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sample {
    Switch,
    Clamp,
    Ping,
    Motor,
    Chime,
    Drive,
}

#[derive(Clone, Copy, Debug)]
pub struct Layer {
    pub sample: Sample,
    pub delay: f64,
    pub offset: f64,
    pub duration: f64,
    pub speed: f64,
    pub gain: f32,
    pub pan: f32,
}

impl Layer {
    pub const ATTACK: f64 = 0.002;

    pub fn release(self) -> f64 {
        (self.duration * 0.31).min(0.23)
    }
}

// Timing fields are milliseconds. Offset and length refer to the recording,
// so changing playback speed also stretches the envelope.
const fn layer(
    sample: Sample,
    delay: u16,
    offset: u16,
    length: u16,
    speed: f64,
    gain: f32,
    pan: f32,
) -> Layer {
    Layer {
        sample,
        delay: delay as f64 / 1000.,
        offset: offset as f64 / 1000.,
        duration: length as f64 / 1000.,
        speed,
        gain,
        pan,
    }
}

impl Cue {
    fn layers(self) -> &'static [Layer] {
        use Sample::*;
        match self {
            Self::Select => const { &[layer(Switch, 0, 13, 155, 1.0, 0.58, 0.)] },
            Self::Step => const { &[layer(Switch, 0, 13, 61, 1.17, 0.38, 0.)] },
            Self::Radial => {
                const {
                    &[
                        layer(Switch, 0, 13, 70, 0.91, 0.46, 0.),
                        layer(Motor, 4, 38, 193, 1.19, 0.64, -0.15),
                        layer(Ping, 88, 90, 330, 0.86, 0.59, 0.17),
                    ]
                }
            }
            Self::Dock => {
                const {
                    &[
                        layer(Switch, 0, 14, 70, 0.8, 0.52, 0.),
                        layer(Clamp, 3, 116, 665, 1.02, 0.60, 0.),
                    ]
                }
            }
            Self::Servo => const { &[layer(Motor, 0, 37, 494, 1.04, 0.73, 0.)] },
            Self::Confirm => const { &[layer(Ping, 0, 8, 558, 1., 1., 0.)] },
            Self::Cancel => const { &[layer(Chime, 0, 77, 338, 0.92, 0.75, 0.)] },
            // The engine is wide and right-heavy. Bias the burn left and keep
            // the immediate switch and clamp on the selected object.
            Self::Launch => {
                const {
                    &[
                        layer(Switch, 0, 12, 125, 0.88, 0.68, 0.),
                        layer(Motor, 16, 44, 310, 0.9, 0.45, 0.16),
                        layer(Drive, 0, 271, 2970, 1., 1., -0.34),
                    ]
                }
            }
            Self::Deploy => {
                const {
                    &[
                        layer(Motor, 0, 39, 242, 0.93, 0.62, 0.09),
                        layer(Drive, 1, 323, 1165, 0.9, 0.57, -0.29),
                        layer(Clamp, 68, 142, 667, 0.88, 0.61, 0.),
                        layer(Ping, 345, 88, 355, 1.02, 0.88, 0.),
                    ]
                }
            }
            Self::Connect => {
                const {
                    &[
                        layer(Switch, 0, 13, 85, 0.94, 0.73, -0.18),
                        layer(Clamp, 4, 146, 240, 1.53, 0.32, 0.),
                        layer(Chime, 77, 77, 190, 1.08, 0.38, 0.08),
                        layer(Ping, 114, 86, 405, 1.15, 1.1, 0.18),
                    ]
                }
            }
            Self::Assign => {
                const {
                    &[
                        layer(Switch, 0, 13, 136, 1.04, 0.68, 0.),
                        layer(Ping, 58, 85, 321, 0.82, 0.85, -0.17),
                        layer(Drive, 28, 368, 1390, 1.19, 0.76, -0.26),
                    ]
                }
            }
            // A short burn peaks at mid-flight, then the targeting tone
            // lands as the camera settles. Keep the score at full level.
            Self::Flight => {
                const {
                    &[
                        layer(Switch, 0, 13, 83, 1.06, 0.30, 0.),
                        layer(Drive, 0, 278, 856, 1.61, 0.53, -0.33),
                        layer(Ping, 294, 89, 240, 1.18, 0.41, 0.08),
                    ]
                }
            }
            Self::Complete => {
                const {
                    &[
                        layer(Ping, 0, 8, 380, 0.95, 0.95, -0.21),
                        layer(Ping, 162, 79, 470, 1.23, 1.08, 0.21),
                    ]
                }
            }
            Self::Alert => {
                const {
                    &[
                        layer(Chime, 0, 78, 165, 1.08, 0.85, -0.1),
                        layer(Chime, 144, 78, 349, 0.73, 0.95, 0.1),
                        layer(Clamp, 91, 174, 165, 0.72, 0.31, 0.),
                    ]
                }
            }
        }
    }

    fn cooldown(self) -> f64 {
        match self {
            Self::Step => 0.037,
            Self::Select => 0.048,
            Self::Launch | Self::Assign | Self::Complete | Self::Alert => 0.36,
            Self::Deploy | Self::Dock => 0.135,
            Self::Flight => 0.29,
            _ => 0.083,
        }
    }
}

#[derive(Default)]
pub struct Director {
    next: [f64; Cue::Alert as usize + 1],
    serial: usize,
    last: f64,
    activity: f32,
    pub impact_until: f64,
}

impl Director {
    /// Mix the two beds underneath the operator, Emma and major station events.
    /// The strongest duck wins. Stacking all three would silence the score.
    pub fn targets(
        &self,
        [score, fx]: [f32; 2],
        listening: bool,
        speaking: bool,
        now: f64,
    ) -> [f32; 2] {
        if speaking {
            [score * 0.12, fx * 0.32]
        } else if listening {
            [score * 0.32, fx * 0.62]
        } else if fx > 0. && now < self.impact_until {
            [score * 0.68, fx]
        } else {
            [score, fx]
        }
    }

    /// Exponential fade time in seconds. Pull back promptly, then recover
    /// gradually so the music doesn't pump between syllables or clicks.
    pub fn fade(bus: usize, current: f32, target: f32) -> f32 {
        if target == 0. {
            0.007
        } else if target < current {
            [0.025, 0.010][bus]
        } else {
            [0.22, 0.14][bus]
        }
    }

    /// Use audio time. A click and the resulting domain action can both be
    /// reported by the editor within the same frame. Play the specific cue.
    pub fn trigger(&mut self, cue: Cue, pan: f32, now: f64) -> impl Iterator<Item = Layer> + use<> {
        let next = self.next[cue as usize];
        let mut layers: &[Layer] = &[];
        if now >= next {
            self.next[cue as usize] = now + cue.cooldown();
            self.next[Cue::Select as usize] = self.next[Cue::Select as usize].max(now + 0.032);
            self.serial = self.serial.wrapping_add(1);
            layers = cue.layers();
            // Leave headroom for overlapping impacts, even if they came
            // from different control paths. Weight short UI ticks lightly.
            self.activity *= ((self.last - now) / 0.22).exp() as f32;
            self.activity += match cue {
                Cue::Step | Cue::Select => 0.25,
                Cue::Deploy | Cue::Launch | Cue::Dock => 1.3,
                _ => 0.85,
            };
            self.last = now;
            let hold = match cue {
                Cue::Launch => 0.82,
                Cue::Assign | Cue::Deploy => 0.43,
                Cue::Complete | Cue::Alert => 0.31,
                _ => 0.,
            };
            if hold > 0. {
                self.impact_until = self.impact_until.max(now + hold);
            }
        }
        // Avoid identical transients during repeated tool or wheel movements.
        let speed = [1.018, 1., 0.972, 1.032, 0.989, 1.012, 0.98][self.serial % 7];
        let burst = if next > 0. && now - next < 0.12 {
            0.67
        } else {
            1.
        };
        let headroom = (2.25 / self.activity.max(2.25)).sqrt();
        let location = if pan.is_finite() {
            pan.clamp(-1., 1.) * 0.62
        } else {
            0.
        };
        layers.iter().copied().map(move |mut layer| {
            layer.speed *= speed;
            layer.duration /= layer.speed;
            layer.pan = (layer.pan + location).clamp(-0.81, 0.81);
            layer.gain *= burst * headroom * (1. - 0.28 * layer.pan.abs());
            layer
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn soundtrack_changes_are_equal_power_and_reversible_without_a_jump() {
        let mut fade = Crossfade::default();
        assert_eq!(fade.gains(0.), [0., 0.]);
        assert!(fade.select(1, 0.));
        assert_eq!(fade.gains(0.), [0., 1.]);
        assert!(fade.select(0, 1.));
        assert!(!fade.select(0, 1.5));
        let half = fade.gains(1.75);
        assert!((half[0] - half[1]).abs() < 1e-6);
        assert!(fade.select(1, 1.75));
        assert_eq!(fade.gains(1.75), half);
        for step in 0..=150 {
            let [left, right] = fade.gains(1.75 + step as f64 * 0.01);
            assert!((left * left + right * right - 1.).abs() < 1e-6);
        }
        assert_eq!(fade.gains(3.25), [0., 1.]);
        assert!(!fade.select(99, 4.));
        assert_eq!(fade.gains(6.), [0., 1.]);
    }

    #[test]
    fn speech_takes_priority_over_impacts_and_releases_to_the_current_bed() {
        let mut d = Director::default();
        let volume = [0.5, 0.5];
        assert!(d.trigger(Cue::Launch, 0., 1.).count() > 0);
        assert_eq!(d.targets(volume, true, true, 1.1), [0.06, 0.16]);
        assert_eq!(d.targets(volume, true, false, 1.2), [0.16, 0.31]);
        assert_eq!(d.targets(volume, false, false, 1.4), [0.34, 0.5]);
        assert_eq!(d.targets([0.5, 0.], false, false, 1.5), [0.5, 0.]);
        assert_eq!(d.targets(volume, false, false, 1.83), volume);
    }

    #[test]
    fn dense_impacts_attenuate_and_recover() {
        let mut d = Director::default();
        let first = d.trigger(Cue::Deploy, 0., 0.).next().unwrap().gain;
        assert!(d.trigger(Cue::Assign, 0., 0.01).count() > 0);
        assert!(d.trigger(Cue::Dock, 0., 0.02).count() > 0);
        let crowded = d.trigger(Cue::Deploy, 0., 0.26).next().unwrap().gain;
        let rested = d.trigger(Cue::Deploy, 0., 2.).next().unwrap().gain;
        assert!(crowded < first);
        assert_eq!(first, rested);
    }

    #[test]
    fn the_action_beats_the_fallback_click() {
        let mut d = Director::default();
        assert_eq!(d.trigger(Cue::Deploy, 0., 0.).count(), 4);
        assert_eq!(d.trigger(Cue::Select, 0., 0.).count(), 0);
        assert_eq!(d.trigger(Cue::Deploy, 0., 0.06).count(), 0);
        assert_eq!(d.trigger(Cue::Select, 0., 0.06).count(), 1);
        assert_eq!(d.trigger(Cue::Select, 0., 0.07).count(), 0);
        assert_eq!(d.impact_until, 0.43);
    }

    #[test]
    fn radial_steps_have_headroom_and_do_not_repeat_identically() {
        let mut d = Director::default();
        let first = d.trigger(Cue::Step, -1., 0.).next().unwrap();
        let second = d.trigger(Cue::Step, 1., 0.08).next().unwrap();
        assert!(first.pan < 0. && second.pan > 0.);
        assert!(second.gain < first.gain);
        assert_ne!(first.speed, second.speed);
        let center = d.trigger(Cue::Step, f32::NAN, 1.).next().unwrap();
        assert_eq!(center.pan, 0.);
    }

    #[test]
    fn flight_sounds_follow_the_camera_without_ducking_the_score() {
        let mut d = Director::default();
        let left = d.trigger(Cue::Flight, -1., 0.).collect::<Vec<_>>();
        assert_eq!(d.trigger(Cue::Select, 0., 0.).count(), 0);
        assert_eq!(d.trigger(Cue::Flight, 1., 0.2).count(), 0);
        let right = d.trigger(Cue::Flight, 1., 0.43).collect::<Vec<_>>();
        assert_eq!(left.len(), 3);
        assert_eq!(right.len(), left.len());
        for (a, b) in left.iter().zip(right) {
            assert!(a.pan < 0. && b.pan > 0.);
            assert!(a.delay + a.duration < 0.6);
        }
        assert_eq!(d.targets([0.66, 0.55], false, false, 0.51), [0.66, 0.55]);
    }

    #[test]
    fn each_action_has_an_immediate_attack_and_valid_fades() {
        use Cue::*;
        let cues = [
            Select, Dock, Confirm, Servo, Cancel, Launch, Radial, Step, Deploy, Connect, Assign,
            Flight, Complete, Alert,
        ];
        let mut d = Director::default();
        for (i, cue) in cues.into_iter().enumerate() {
            let mut layers = d.trigger(cue, 0., i as f64).peekable();
            assert_eq!(layers.peek().unwrap().delay, 0.);
            for layer in layers {
                assert!(layer.duration > Layer::ATTACK + layer.release());
                assert!(layer.offset >= 0.);
                assert!(layer.gain > 0. && layer.speed > 0.);
            }
        }
    }
}
