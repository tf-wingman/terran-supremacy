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
    pub check: bool,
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

// Generic Linux controllers can expose triggers as Z axes instead of buttons.
// Ignore negative rest values and keep the analog range for flight controls.
fn triggers(p: &Gamepad) -> f32 {
    let right = p
        .get(Button::RightTrigger2)
        .unwrap_or_default()
        .max(p.get(GamepadAxis::RightZ).unwrap_or_default());
    let left = p
        .get(Button::LeftTrigger2)
        .unwrap_or_default()
        .max(p.get(GamepadAxis::LeftZ).unwrap_or_default());
    right - left
}

pub fn read_pad(pads: Query<&Gamepad>, mut pad: ResMut<Pad>) {
    use Button::*;
    let Some(p) = pads
        .iter()
        .find(|p| {
            p.get_pressed().next().is_some()
                || p.left_stick().length() > 0.18
                || p.right_stick().length() > 0.18
                || triggers(p).abs() > 0.18
        })
        .or_else(|| pads.iter().next())
    else {
        *pad = Pad::default();
        return;
    };
    let hit = |b| p.just_pressed(b);
    let pair = |a, b| hit(a) as i32 - hit(b) as i32;
    let lift = triggers(p);
    *pad = Pad {
        connected: true,
        left: axis(p.left_stick()),
        right: axis(p.right_stick()),
        lift,
        check: lift < -0.65 && pad.lift >= -0.65,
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

// An oblique starting view separates modules on the X, Y and Z docking axes.
pub const OVERVIEW_YAW: f32 = 0.77;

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
    workshop_orbit: Option<WorkshopOrbit>,
    viewing_sun: bool,
}

struct WorkshopOrbit {
    angles: Vec2,
    capacity: usize,
}

impl WorkshopOrbit {
    fn new(kind: Kind, installed: usize) -> Self {
        let yaw = match kind {
            Kind::Frontend => 0.42,
            Kind::Backend => 0.57,
            Kind::Database => -0.19,
        };
        Self {
            angles: Vec2::new(yaw, viewing_pitch(kind)),
            capacity: (installed + 1).min(station::MAX_MODULES),
        }
    }
    // Keep a fixed scale through one comparison. Reframe after repeated
    // additions or removals so a small service still fills the preview.
    fn distance(&mut self, kind: Kind, count: usize, q: Quat, aspect: f32, offset: f32) -> f32 {
        self.capacity = self.capacity.clamp(count, count + 2);
        framing(kind, self.capacity, q, aspect, offset)
    }
}

impl Default for Flight {
    fn default() -> Self {
        Self {
            selected: Some(1),
            aim: None,
            labels: true,
            yaw: OVERVIEW_YAW,
            pitch: 0.505,
            distance: 32.4,
            pivot: Vec3::Y * 0.7,
            locked: true,
            overview: true,
            workshop_orbit: None,
            viewing_sun: false,
        }
    }
}

/// Fit a service in the visible area while reserving horizontal room for a menu.
/// Use a circular bound on the ring so the view stays stable as it turns.
fn framing(kind: Kind, count: usize, rotation: Quat, aspect: f32, offset: f32) -> f32 {
    let slope = (0.77_f32 * 0.5).tan();
    let space = Vec2::new(aspect * (0.93 - offset), 0.72) * slope;
    if kind == Kind::Backend {
        let radius = station::ring_radius(count) + 1.0;
        return radius * (1. + space.min_element().recip().powi(2)).sqrt();
    }
    let size = Vec3::from(kind.clearance(count));
    let mut distance = 0.0_f32;
    for i in 0..8 {
        let signs = Vec3::new(
            if i & 1 == 0 { -1. } else { 1. },
            if i & 2 == 0 { -1. } else { 1. },
            if i & 4 == 0 { -1. } else { 1. },
        );
        let v = rotation.inverse() * (size * signs);
        let projected = Vec2::new(v.x + offset * slope * aspect * v.z, v.y);
        distance = distance.max((projected.abs() / space).max_element() + v.z);
    }
    distance
}

fn viewing_pitch(kind: Kind) -> f32 {
    match kind {
        Kind::Backend => 0.59,
        Kind::Frontend => 0.69,
        Kind::Database => 0.40,
    }
}

impl Flight {
    /// Keep the diagram in the space between the workbench, header and
    /// action card. The camera can orbit freely without losing either end.
    fn diagram_eye(
        &self,
        city: &Station,
        diagram: crate::scene::Diagram,
        left: f32,
        aspect: f32,
        fov: f32,
    ) -> Option<Vec3> {
        let slope = (fov * 0.5).tan();
        let aspect = aspect.max(0.1);
        let ui_height = (1180. / aspect).max(930.);
        let ui_width = aspect * ui_height;
        let lo = Vec2::new(
            (2. * left / ui_width - 1.) * aspect,
            2. * 246. / ui_height - 1.,
        ) * slope;
        let hi = Vec2::new(
            (1. - 2. * 54. / ui_width) * aspect,
            1. - 2. * 133. / ui_height,
        ) * slope;
        let view = self.rotation().inverse();
        let mut upper = Vec2::NEG_INFINITY;
        let mut lower = Vec2::INFINITY;
        let mut front = f32::NEG_INFINITY;
        for node in city.structures.iter().filter(|n| diagram.contains(n.id)) {
            let center = Vec3::from(node.position);
            let size = Vec3::from(node.clearance());
            for i in 0..8 {
                let sign = |mask| if i & mask == 0 { -1. } else { 1. };
                let p = view * (center + size * Vec3::new(sign(1), sign(2), sign(4)));
                lower = lower.min(p.truncate() + lo * p.z);
                upper = upper.max(p.truncate() + hi * p.z);
                front = front.max(p.z);
            }
        }
        if !front.is_finite() {
            return None;
        }
        let retreat = ((upper - lower) / (hi - lo)).max_element().max(front + 1.);
        let center = (upper + lower - (hi + lo) * retreat) * 0.5;
        Some(self.rotation() * center.extend(retreat))
    }

    // Keep the actual solar direction in view without steering a free camera.
    // Apply the change once so the player can still orbit and return to it.
    fn light_frame(&mut self, sky: station::Sky) {
        let viewing = sky == station::Sky::Sun;
        if viewing != self.viewing_sun {
            let sign = if viewing { 1. } else { -1. };
            self.yaw -= sign * 0.254;
            self.pitch = (self.pitch + sign * 0.594).clamp(-1.5, 1.5);
            self.viewing_sun = viewing;
        }
    }
    pub fn rotation(&self) -> Quat {
        Quat::from_rotation_y(self.yaw) * Quat::from_rotation_x(-self.pitch)
    }
    pub fn position(&self) -> Vec3 {
        self.pivot + self.rotation() * Vec3::Z * self.distance
    }
    pub fn movement(&self, pad: &Pad) -> Vec3 {
        Quat::from_rotation_y(self.yaw) * Vec3::new(pad.left.x, pad.lift, -pad.left.y)
    }
    /// Find the smallest camera retreat that contains all hulls inside the HUD.
    /// A corner at camera-space depth z needs an extra z units of retreat.
    /// Solve both axes together, keeping the starting pivot whenever it fits.
    fn fit(&mut self, city: &Station, aspect: f32, fov: f32) {
        if city.structures.is_empty() {
            return;
        }
        let home = Self::default();
        let slopes = Vec2::new(0.88 * aspect.max(0.15), 0.75) * (fov * 0.5).tan();
        let view = self.rotation().inverse();
        let mut far = Vec2::NEG_INFINITY;
        let mut near = Vec2::INFINITY;
        let mut low = Vec3::INFINITY;
        let mut high = Vec3::NEG_INFINITY;
        for node in &city.structures {
            let p = Vec3::from(node.position);
            low = low.min(p);
            high = high.max(p);
            let size = Vec3::from(node.clearance());
            for i in 0..8 {
                let signs = Vec3::new(
                    if i & 1 == 0 { -1. } else { 1. },
                    if i & 2 == 0 { -1. } else { 1. },
                    if i & 4 == 0 { -1. } else { 1. },
                );
                let corner = view * (p + signs * size);
                far = far.max(corner.truncate() + slopes * corner.z);
                near = near.min(corner.truncate() - slopes * corner.z);
            }
        }
        let origin = view * (Vec3::ZERO.clamp(low, high) + home.pivot);
        let depth = (0.5 * (far - near) / slopes)
            .max_element()
            .max(origin.z + home.distance);
        let center = origin
            .truncate()
            .max(far - slopes * depth)
            .min(near + slopes * depth);
        self.distance = depth - origin.z;
        self.pivot = self.rotation() * center.extend(origin.z);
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
        self.pitch = viewing_pitch(node.kind);
        self.pivot = Vec3::from(node.position);
        self.distance = framing(node.kind, node.modules.len(), self.rotation(), 1.6, 0.);
    }
    /// Include the full build site when moving a grown service. Leave more
    /// room below it for the placement status and the controller legend.
    fn move_eye(&mut self, kind: Kind, count: usize, aspect: f32) -> Vec3 {
        let r = self.rotation();
        let extent = Vec3::from(kind.clearance(count));
        let slope = (0.77_f32 * 0.5).tan();
        let lift = 0.1;
        let mut d = 18.0_f32;
        for i in 0..8 {
            let mut corner = extent;
            for j in 0..3 {
                if i & (1 << j) != 0 {
                    corner[j] *= -1.;
                }
            }
            let v = r.inverse() * corner;
            d = d.max(v.x.abs() / (0.91 * aspect * slope) + v.z);
            d = d.max((v.y / slope + 0.8 * v.z) / (0.8 - lift));
            d = d.max((-v.y / slope + 0.59 * v.z) / (0.59 + lift));
        }
        self.distance = d;
        self.pivot + r * Vec3::new(0., -lift * slope * d, d)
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
            self.distance = (self.distance * 1.25f32.powi(-pad.x)).clamp(2., 900.);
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
    preview: Res<crate::scene::Preview>,
    pad: Res<Pad>,
) {
    let (mut pose, projection) = camera.into_inner();
    let fraction = 1. - (-time.delta_secs() * 6.9).exp();
    if let Some(preview) = &preview.workshop
        && let Some(node) = city.0.get(preview.owner)
    {
        // Keep the flight camera and target untouched while editing this service.
        let orbit = rig
            .workshop_orbit
            .get_or_insert_with(|| WorkshopOrbit::new(node.kind, node.modules.len()));
        orbit.angles -= pad.right * Vec2::new(1.72, 1.18) * time.delta_secs().min(0.06);
        orbit.angles.y = orbit.angles.y.clamp(-1.5, 1.5);
        let focus = preview.focus(node.kind);
        let zoom = ((pad.lift - 0.05) / 0.95).clamp(0., 1.);
        let mut yaw = orbit.angles.x;
        if node.kind == Kind::Database
            && let Some(p) = focus
        {
            // Look at the exposed side of an alternating storage bay.
            yaw += (p.x.signum() * 1.02 + 0.19) * zoom;
        }
        let q = Quat::from_rotation_y(yaw) * Quat::from_rotation_x(-orbit.angles.y);
        let aspect = (window.width() / window.height().max(1.)).max(0.1);
        let offset = (0.51 / aspect).min(0.37);
        let distance = orbit.distance(node.kind, preview.modules.len(), q, aspect, offset);
        let detail = if focus.is_some() {
            5.4_f32.max(5.1 / aspect)
        } else {
            distance * 0.7
        };
        let distance = distance.lerp(detail, zoom);
        let right = offset * aspect * (0.77_f32 * 0.5).tan() * distance;
        let pivot = Vec3::from(node.position) + focus.unwrap_or_default() * zoom;
        let eye = pivot + q * Vec3::new(-right, 0., distance);
        pose.translation = pose.translation.lerp(eye, fraction);
        pose.rotation = pose.rotation.slerp(q, fraction);
        return;
    }
    rig.workshop_orbit = None;
    if rig.overview
        && let Projection::Perspective(lens) = projection
    {
        rig.light_frame(preview.sky.unwrap_or(city.0.sky));
        rig.fit(&city.0, window.width() / window.height().max(1.), lens.fov);
    }
    let target = if let Some(diagram) = preview.diagram
        && let Projection::Perspective(lens) = projection
        && let Some(eye) = rig.diagram_eye(
            &city.0,
            diagram,
            preview.diagram_left,
            window.width() / window.height().max(1.),
            lens.fov,
        ) {
        eye
    } else if let Some(ghost) = preview.placement
        && let Some(service) = ghost.moving.and_then(|id| city.0.get(id))
    {
        let aspect = (window.width() / window.height().max(1.)).max(0.1);
        rig.pivot = ghost.position;
        rig.move_eye(service.kind, service.modules.len(), aspect)
    } else {
        rig.position()
    };
    pose.translation = pose.translation.lerp(target, fraction);
    pose.rotation = pose.rotation.slerp(rig.rotation(), fraction);
}

pub struct FlightPlugin;
impl Plugin for FlightPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Flight>()
            .init_resource::<Pad>()
            .add_systems(PreUpdate, read_pad.after(bevy::input::InputSystems))
            .add_systems(PostUpdate, track.before(TransformSystems::Propagate));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn z_axes_and_trigger_buttons_both_control_lift() {
        let mut p = Gamepad::default();
        p.analog_mut().set(GamepadAxis::LeftZ, -1.);
        assert_eq!(triggers(&p), 0.);
        p.analog_mut().set(GamepadAxis::RightZ, 0.8);
        assert_eq!(triggers(&p), 0.8);
        p.analog_mut().set(GamepadAxis::RightZ, -1.);
        p.analog_mut().set(Button::LeftTrigger2, 1.);
        assert_eq!(triggers(&p), -1.);
    }
    #[test]
    fn solar_overview_reframes_once_and_preserves_stick_input() {
        let mut view = Flight::default();
        view.light_frame(station::Sky::Sun);
        view.yaw += 0.105;
        let adjusted = view.rotation();
        view.light_frame(station::Sky::Sun);
        assert_eq!(view.rotation(), adjusted);
        view.light_frame(station::Sky::Earth);
        assert!((view.yaw - OVERVIEW_YAW - 0.105).abs() < 0.0001);
        assert!((view.pitch - Flight::default().pitch).abs() < 0.0001);
    }
    #[test]
    fn a_workshop_preview_shows_real_growth_at_the_same_scale() {
        for kind in Kind::ALL {
            let mut view = WorkshopOrbit::new(kind, 5);
            let q = Quat::from_rotation_y(view.angles.x) * Quat::from_rotation_x(-view.angles.y);
            let distance = view.distance(kind, 5, q, 1.77, 0.27);
            for count in [4, 5, 6, 5] {
                assert_eq!(distance, view.distance(kind, count, q, 1.77, 0.27));
            }
            let later = view.distance(kind, 10, q, 1.77, 0.27);
            assert!(later > distance);
            assert!(view.distance(kind, 0, q, 1.77, 0.27) < distance);
        }
    }

    #[test]
    fn free_look_keeps_eye_stationary_and_focus_wraps() {
        let city = Station::default();
        let mut f = Flight::default();
        f.cycle(&city, -1);
        assert_eq!(f.selected, city.structures.last().map(|n| n.id));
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
    fn moving_expanded_services_keeps_their_corners_outside_the_legend() {
        for kind in Kind::ALL {
            let n = station::MAX_MODULES;
            let half = Vec3::from(kind.clearance(n));
            let mut flight = Flight::default();
            for (yaw, pitch) in [(0., 0.2), (0.77, 0.57), (-1.91, -0.84), (2.4, 1.48)] {
                flight.yaw = yaw;
                flight.pitch = pitch;
                for aspect in [1., 16. / 9., 2.34] {
                    let eye = flight.move_eye(kind, n, aspect);
                    for x in [-half.x, half.x] {
                        for y in [-half.y, half.y] {
                            for z in [-half.z, half.z] {
                                let p = flight.rotation().inverse()
                                    * (flight.pivot + Vec3::new(x, y, z) - eye);
                                let image = p.truncate() / (-p.z * (0.77_f32 * 0.5).tan());
                                assert!(p.z < 0. && image.x.abs() < 0.92 * aspect);
                                assert!((-0.6..0.81).contains(&image.y));
                            }
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn diagram_fits_connected_endpoints_during_orbit_and_resize() {
        use crate::scene::Diagram;
        let s = Station::default();
        let mut rig = Flight::default();
        assert!(
            rig.diagram_eye(&Station::workspace(), Diagram::Project, 546., 1.8, 0.77)
                .is_none()
        );
        use crate::deck::jobs::Tab;
        for left in [Tab::Brief.diagram_left(), Tab::Spec.diagram_left()] {
            for aspect in [1.3, 1.778, 2.4] {
                for yaw in [0., 1.4, -1.6, 3.4] {
                    rig.yaw = yaw;
                    for &link in &s.links {
                        let eye = rig
                            .diagram_eye(&s, Diagram::Route(link), left, aspect, 0.77)
                            .unwrap();
                        for id in [link.from, link.to] {
                            let p = rig.rotation().inverse()
                                * (Vec3::from(s.get(id).unwrap().position) - eye);
                            let screen = p.truncate() / (-p.z * (0.77_f32 * 0.5).tan());
                            assert!(p.z < 0.);
                            assert!((0.5 + screen.x / (2. * aspect)) * 930. * aspect > left - 2.);
                            assert!((100.0..700.).contains(&((0.5 - screen.y * 0.5) * 930.)));
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn focusing_a_service_accounts_for_growth() {
        let city = Station::default();
        let mut f = Flight::default();
        for n in &city.structures {
            f.focus(&city, n.id);
            assert_eq!(f.pivot, Vec3::from(n.position));
            assert!(f.distance > framing(n.kind, 0, f.rotation(), 1.6, 0.));
        }
    }

    #[test]
    fn overview_frames_remote_branches_after_orbit_and_resize() {
        let mut city = Station::default();
        let mut f = Flight::default();
        let fov = 0.77;
        for p in [[-22.75, 6.5, -23.75], [15.5, 10., -9.75], [111., -89., 42.]] {
            city.apply(station::Command {
                revision: city.revision,
                edit: station::Edit::Add(Kind::Backend, "Rust".into(), p),
            })
            .unwrap();
        }
        for aspect in [16. / 9., 1., 0.55] {
            for yaw in [-1.9, 0., 0.77, 2.2] {
                f.yaw = yaw;
                f.fit(&city, aspect, fov);
                for node in &city.structures {
                    let p = f.rotation().inverse() * (Vec3::from(node.position) - f.position());
                    let available = -p.z * (fov * 0.5).tan();
                    assert!(p.x.abs() < available * aspect * 0.88);
                    assert!(p.y.abs() < available * 0.75);
                }
                let eye = f.position();
                f.fit(&city, aspect, fov);
                assert!(f.position().distance(eye) < 0.001);
            }
        }
    }
    #[test]
    fn drift_is_ignored_and_full_diagonal_input_is_bounded() {
        assert_eq!(axis(Vec2::splat(0.09)), Vec2::ZERO);
        assert!((axis(Vec2::ONE).length() - 1.).abs() < 1e-5);
    }
}
