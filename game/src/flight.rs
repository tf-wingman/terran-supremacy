//! PS4 conventions. Selecting a structure locks the camera, translating releases it.
use crate::scene::City;
use bevy::{input::gamepad::GamepadButton as Button, prelude::*};
use station::{Id, Kind, Station};

#[derive(Resource, Default, Clone, Copy)]
pub struct Pad {
    pub connected: bool,
    pub left: Vec2,
    pub right: Vec2,
    pub lift: f32,
    pub cross: bool,
    pub circle: bool,
    pub square: bool,
    pub triangle: bool,
    pub triangle_released: bool,
    pub options: bool,
    pub cycle: i32,
    pub x: i32,
    pub y: i32,
    pub center: bool,
    pub detail: bool,
}

fn axis(value: Vec2) -> Vec2 {
    let r = value.length();
    value.normalize_or_zero() * ((r - 0.15) / 0.85).clamp(0., 1.).powf(1.5)
}

pub fn read_pad(pads: Query<&Gamepad>, mut pad: ResMut<Pad>) {
    use Button::*;
    let Some(p) = pads
        .iter()
        .find(|p| {
            p.get_pressed().next().is_some()
                || p.left_stick().length() > 0.18
                || p.right_stick().length() > 0.18
        })
        .or_else(|| pads.iter().next())
    else {
        *pad = Pad::default();
        return;
    };
    let hit = |b| p.just_pressed(b);
    let pair = |a, b| hit(a) as i32 - hit(b) as i32;
    *pad = Pad {
        connected: true,
        left: axis(p.left_stick()),
        right: axis(p.right_stick()),
        lift: p.get(RightTrigger2).unwrap_or(0.) - p.get(LeftTrigger2).unwrap_or(0.),
        cross: hit(South),
        circle: hit(East),
        square: hit(West),
        triangle: hit(North),
        triangle_released: p.just_released(North),
        options: hit(Start),
        cycle: pair(RightTrigger, LeftTrigger),
        x: pair(DPadRight, DPadLeft),
        y: pair(DPadDown, DPadUp),
        center: hit(LeftThumb),
        detail: hit(RightThumb),
    };
}

#[derive(Resource)]
pub struct Flight {
    pub selected: Option<Id>,
    pub aim: Option<Id>,
    pub labels: bool,
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
    pub pivot: Vec3,
    pub locked: bool,
    pub overview: bool,
}

impl Default for Flight {
    fn default() -> Self {
        Self {
            selected: Some(1),
            aim: None,
            labels: true,
            yaw: 0.,
            pitch: 0.35,
            distance: 29.2,
            pivot: Vec3::Y * 1.6,
            locked: true,
            overview: true,
        }
    }
}

impl Flight {
    pub fn rotation(&self) -> Quat {
        Quat::from_rotation_y(self.yaw) * Quat::from_rotation_x(-self.pitch)
    }
    pub fn position(&self) -> Vec3 {
        self.pivot + self.rotation() * Vec3::Z * self.distance
    }
    pub fn movement(&self, pad: &Pad) -> Vec3 {
        Quat::from_rotation_y(self.yaw) * Vec3::new(pad.left.x, pad.lift, -pad.left.y)
    }
    pub fn home(&mut self) {
        *self = Self {
            labels: self.labels,
            selected: self.selected,
            ..default()
        };
    }
    pub fn focus(&mut self, city: &Station, id: Id) {
        let Some(node) = city.get(id) else { return };
        self.selected = Some(id);
        self.overview = false;
        self.locked = true;
        self.distance = node.kind.radius() * 2.7 + 3.2;
        self.pitch = 0.3;
        self.pivot = Vec3::from(node.position)
            + Vec3::Y
                * if node.kind == Kind::Backend {
                    1.75
                } else {
                    0.45
                };
    }
    pub fn cycle(&mut self, city: &Station, step: i32) {
        let n = city.structures.len() as i32;
        if n == 0 {
            self.selected = None;
            return;
        }
        let idx = city
            .structures
            .iter()
            .position(|s| Some(s.id) == self.selected)
            .map_or(0, |i| (i as i32 + step).rem_euclid(n)) as usize;
        self.focus(city, city.structures[idx].id);
    }
    fn look(&mut self, stick: Vec2, dt: f32) {
        let eye = self.position();
        self.yaw -= stick.x * dt * 1.72;
        self.pitch = (self.pitch - stick.y * dt * 1.18).clamp(-1.5, 1.5);
        if !self.locked {
            self.pivot = eye - self.rotation() * Vec3::Z * self.distance
        }
    }
    pub fn orbit(&mut self, stick: Vec2, dt: f32) {
        self.locked = true;
        self.overview = false;
        self.look(stick, dt);
    }
    pub fn fly(&mut self, city: &Station, pad: &Pad, dt: f32) {
        if pad.circle {
            self.home();
            return;
        }
        if pad.cycle != 0 {
            self.cycle(city, pad.cycle);
        }
        if pad.center
            && let Some(id) = self.aim.or(self.selected)
        {
            self.focus(city, id)
        }
        if pad.y < 0 {
            self.home()
        }
        if pad.y > 0 {
            self.labels = !self.labels
        }
        if pad.x != 0 {
            self.distance = (self.distance * 1.25f32.powi(-pad.x)).clamp(2., 150.);
            self.overview = false;
        }
        self.look(pad.right, dt);
        if pad.left.length_squared() > 0. || pad.lift.abs() > 0.04 {
            self.overview = false;
            self.locked = false;
            let v = self.rotation() * Vec3::new(pad.left.x, 0., -pad.left.y) + Vec3::Y * pad.lift;
            self.pivot = (self.pivot + v * dt * 11.).clamp(Vec3::splat(-175.), Vec3::splat(175.));
        }
    }
}

pub fn track(
    time: Res<Time>,
    mut rig: ResMut<Flight>,
    city: Res<City>,
    camera: Single<(&mut Transform, &Projection), With<Camera3d>>,
    window: Single<&Window>,
) {
    let (mut pose, _) = camera.into_inner();
    let extra = if rig.overview {
        (1.53 * window.height() / window.width().max(1.)).max(1.)
    } else {
        1.
    };
    let target = rig.pivot + rig.rotation() * Vec3::Z * rig.distance * extra;
    let fraction = 1. - (-time.delta_secs() * 6.9).exp();
    pose.translation = pose.translation.lerp(target, fraction);
    pose.rotation = pose.rotation.slerp(rig.rotation(), fraction);
    let mut closest = 0.0f32;
    rig.aim = None;
    for s in &city.0.structures {
        let p = Vec3::from(s.position) - pose.translation;
        let offset = p.reject_from_normalized(*pose.forward()).length();
        if p.dot(*pose.forward()) > 0. && offset < s.kind.radius().max(p.length() * 0.037) {
            let score = 1. / (offset + 0.03 * p.length() + 0.1);
            if score > closest {
                rig.aim = Some(s.id);
                closest = score
            }
        }
    }
    if !rig.locked {
        rig.selected = rig.aim
    }
}

pub struct FlightPlugin;
impl Plugin for FlightPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Flight>()
            .init_resource::<Pad>()
            .add_systems(PreUpdate, read_pad.after(bevy::input::InputSystems))
            .add_systems(Update, navigate)
            .add_systems(PostUpdate, track.before(TransformSystems::Propagate));
    }
}

fn navigate(mut rig: ResMut<Flight>, city: Res<City>, pad: Res<Pad>, time: Res<Time>) {
    rig.fly(&city.0, &pad, time.delta_secs().min(0.06));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn free_look_keeps_eye_stationary_and_focus_wraps() {
        let city = Station::default();
        let mut f = Flight::default();
        f.cycle(&city, -1);
        assert_eq!(f.selected, Some(5));
        f.fly(
            &city,
            &Pad {
                left: Vec2::Y,
                ..default()
            },
            0.05,
        );
        let eye = f.position();
        f.look(Vec2::ONE, 0.1);
        assert!(eye.distance(f.position()) < 0.0001);
        assert!(!f.locked);
        f.fly(
            &city,
            &Pad {
                center: true,
                ..default()
            },
            0.05,
        );
        assert!(f.locked);
    }
    #[test]
    fn drift_is_ignored_and_full_diagonal_input_is_bounded() {
        assert_eq!(axis(Vec2::splat(0.09)), Vec2::ZERO);
        assert!((axis(Vec2::ONE).length() - 1.).abs() < 1e-5);
    }
}
