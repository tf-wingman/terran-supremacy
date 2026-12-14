//! A route has a single software meaning even when the pressure tube bends.
use super::*;
use station::Structure;

#[derive(Clone, Copy)]
pub struct Dock {
    pub center: Vec3,
    radius: Option<f32>,
}

impl From<&Structure> for Dock {
    fn from(n: &Structure) -> Self {
        Self::new(n.position.into(), n.kind, n.modules.len())
    }
}

impl Dock {
    pub fn new(center: Vec3, kind: Kind, count: usize) -> Self {
        Self {
            center,
            radius: (kind == Kind::Backend).then(|| station::ring_radius(count)),
        }
    }

    /// If a straight corridor cuts the swept annulus, run under its track
    /// or above its equipment until outside the rotating assembly.
    fn bypass(self, other: Vec3, normal: Vec3) -> Option<Vec3> {
        let r = self.radius?;
        let delta = other - self.center;
        let run = delta.reject_from_normalized(normal);
        let reach = run.length();
        let inner = r - 1.;
        let outer = r + 1.25;
        if reach <= outer {
            return None;
        }
        let height = delta.dot(normal) * inner / reach;
        if !(-1.2..2.52).contains(&height) {
            return None;
        }
        let level = if height > 1.0 { 2.52 } else { -1.2 };
        Some(self.center + (run / reach + normal * (level / inner)) * outer)
    }
}

pub struct Route {
    points: Vec<Vec3>,
    side: Vec3,
    length: f32,
}

impl Route {
    pub fn new(a: Dock, b: Dock) -> Self {
        let normal = Quat::from_rotation_x(station::RING_TILT) * Vec3::Y;
        let mut points = Vec::with_capacity(4);
        points.push(a.center);
        points.extend(a.bypass(b.center, normal));
        points.extend(b.bypass(a.center, normal));
        points.push(b.center);
        points.dedup_by(|a, b| a.distance_squared(*b) < 0.0001);
        let length = points.windows(2).map(|w| w[0].distance(w[1])).sum();
        let side = (b.center - a.center).cross(normal).normalize_or(Vec3::X);
        Self {
            points,
            side,
            length,
        }
    }

    pub fn spans(&self) -> impl Iterator<Item = (Vec3, Vec3)> + '_ {
        self.points.windows(2).map(|p| (p[0], p[1]))
    }

    pub fn joints(&self) -> impl Iterator<Item = Vec3> + '_ {
        self.points
            .iter()
            .copied()
            .skip(1)
            .take(self.points.len().saturating_sub(2))
    }

    fn at(&self, t: f32) -> Vec3 {
        let mut travel = t * self.length;
        let offset = self.side * (4.6 * t * (1. - t));
        for (a, b) in self.spans() {
            let len = a.distance(b);
            if travel <= len {
                return a.lerp(b, travel / len) + offset;
            }
            travel -= len;
        }
        *self.points.last().unwrap()
    }

    pub fn fly(&self, time: f32) -> Transform {
        let u = (time * 1.9 / self.length.max(0.01) + self.points[0].x * 0.125).rem_euclid(1.);
        let tangent = self.at((u + 0.012).min(1.)) - self.at((u - 0.012).max(0.));
        Transform::from_translation(self.at(u)).looking_to(tangent, Vec3::Y)
    }
}

pub fn joint() -> Mesh {
    let mut y = Yard::default();
    y.rib(Vec3::ZERO, 0.49, 0.84, STEEL);
    y.drum(Vec3::Y * 0.28, 0.49, 0.09, BRASS);
    y.drum(-Vec3::Y * 0.26, 0.48, 0.049, WARM);
    y.lock(Vec3::Y * 0.36, 0.33);
    y.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starter_corridors_clear_the_entire_rotating_ring() {
        for n in [0, 6, station::MAX_MODULES] {
            let mut city = station::Station::default();
            let hub = Dock::new(Vec3::ZERO, Kind::Backend, n);
            let tilt = Quat::from_rotation_x(-station::RING_TILT);
            for other in city.structures.drain(1..) {
                let route = Route::new(hub, Dock::from(&other));
                for (a, b) in route.spans() {
                    for i in 0..=100 {
                        let p = tilt * a.lerp(b, i as f32 / 100.);
                        if (p.x.hypot(p.z) - station::ring_radius(n)).abs() < 0.95 {
                            assert!(p.y < -1.1 || p.y > 2.4, "{} at {p}", other.name);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_shuttle_traverses_one_continuous_route_between_two_rings() {
        let a = Dock::new(Vec3::ZERO, Kind::Backend, 3);
        let b = Dock::new(Vec3::X * 17., Kind::Backend, 8);
        let r = Route::new(a, b);
        assert_eq!(r.joints().count(), 2);
        assert_eq!(r.at(0.), a.center);
        assert!(r.at(1.).distance(b.center) < 0.001);
        for i in 0..100 {
            let u = i as f32 / 100.;
            assert!(r.at(u).distance(r.at(u + 0.01)) < 0.3);
        }
    }
}
