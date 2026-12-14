//! A route has a single software meaning even when the pressure tube bends.
use super::*;
use station::Structure;

#[derive(Clone, Copy)]
pub struct Dock {
    center: Vec3,
    kind: Kind,
    count: usize,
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
            kind,
            count,
        }
    }

    /// Leave the stationary docking rail radially before changing level.
    /// The track is below the moving carriages, so even a steep link starts clear.
    fn approach(self, other: Vec3, normal: Vec3) -> Vec<Vec3> {
        let delta = other - self.center;
        let port = |offset: Vec3, out: Vec3| vec![self.center + offset, self.center + offset + out];
        let r = match self.kind {
            Kind::Frontend => {
                let side = delta.x.signum();
                // Use the arrival slips, the lower side terminals, or the aft transfer lock.
                if delta.x.abs() > self.kind.clearance(self.count)[0]
                    && delta.x.abs() > delta.z.abs()
                {
                    return port(
                        frontend::side_port(self.count, side),
                        Vec3::X * side * 1.021,
                    );
                }
                if delta.z > 3.5 {
                    let x = side * (self.count as f32 * station::WING_PITCH * 0.5 + 1.24);
                    return port(Vec3::new(x, -0.187, 2.3), Vec3::Z * 1.429);
                }
                return port(Vec3::new(0., -0.14, -1.675), Vec3::NEG_Z * 0.987);
            }
            Kind::Database => {
                let out = if delta.z < 0. { Vec3::NEG_Z } else { Vec3::Z };
                return port(out * 1.232, out * 1.135);
            }
            Kind::Backend => station::ring_radius(self.count),
        };
        let planar = delta.reject_from_normalized(normal);
        let dir = planar.normalize_or(Vec3::X);
        let track = self.center + normal * backend::DOCK_HEIGHT;
        let rim = track + dir * (r + backend::DOCK_RADIUS);
        let bend = track + dir * (r + 1.68);
        let mut path = vec![rim, bend];
        if planar.length() < r + 1.68 {
            // A station directly overhead needs a riser outside the whole wheel.
            path.push(bend + normal * (other - bend).dot(normal) * 0.5);
        }
        path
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
        // Aim a wheel at the actual interchange on the far station.
        let mut points = a.approach(b.center, normal);
        let destination = if b.kind == Kind::Backend && a.kind != Kind::Backend {
            *points.last().unwrap()
        } else {
            a.center
        };
        let end = b.approach(destination, normal);
        if a.kind == Kind::Backend && b.kind != Kind::Backend {
            points = a.approach(*end.last().unwrap(), normal);
        }
        points.extend(end.into_iter().rev());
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
    fn corridors_join_the_same_ports_in_both_directions() {
        for kind in Kind::ALL {
            for remote in Kind::ALL {
                let a = Dock::new(Vec3::ZERO, kind, 3);
                for axis in [
                    Vec3::X,
                    Vec3::Y,
                    Vec3::Z,
                    Vec3::NEG_X,
                    Vec3::NEG_Y,
                    Vec3::NEG_Z,
                ] {
                    let b = Dock::new(axis * 18., remote, 4);
                    let route = Route::new(a, b);
                    let reversed = Route::new(b, a);
                    assert_eq!(
                        route.points,
                        reversed.points.into_iter().rev().collect::<Vec<_>>()
                    );
                    assert!(route.at(0.).distance(a.center) > 1.);
                    assert!(route.at(1.).distance(b.center) > 1.);
                    assert!(route.spans().all(|(p, q)| p.distance(q) > 0.009));
                }
            }
        }
    }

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
                        let radial = p.x.hypot(p.z) - station::ring_radius(n);
                        assert!(
                            radial >= backend::DOCK_RADIUS - 0.001,
                            "{} at {p}",
                            other.name
                        );
                        assert!(radial > 1.35 || p.y < -0.78);
                    }
                }
            }
        }
    }

    #[test]
    fn a_vertical_connection_rises_outside_the_carriages() {
        let q = Quat::from_rotation_x(station::RING_TILT);
        let a = Dock::new(Vec3::ZERO, Kind::Backend, 4);
        for height in [-12., 12.] {
            let b = Dock::new(q * Vec3::Y * height, Kind::Database, 1);
            let route = Route::new(a, b);
            for i in 0..=100 {
                let p = q.inverse() * route.at(i as f32 / 100.);
                assert!(p.y.abs() > 2.8 || p.x.hypot(p.z) > station::ring_radius(a.count) + 0.8);
            }
        }
    }
    #[test]
    fn a_shuttle_traverses_one_continuous_route_between_two_rings() {
        let a = Dock::new(Vec3::ZERO, Kind::Backend, 3);
        let b = Dock::new(Vec3::X * 17., Kind::Backend, 8);
        let r = Route::new(a, b);
        assert_eq!(r.joints().count(), 2);
        let dock = Vec3::Y * backend::DOCK_HEIGHT;
        let q = Quat::from_rotation_x(station::RING_TILT);
        for (end, at, dir) in [(a, 0., Vec3::X), (b, 1., Vec3::NEG_X)] {
            let p = end.center
                + q * dock
                + dir * (station::ring_radius(end.count) + backend::DOCK_RADIUS);
            assert!(r.at(at).distance(p) < 0.001);
        }
        for i in 0..100 {
            let u = i as f32 / 100.;
            assert!(r.at(u).distance(r.at(u + 0.01)) < 0.3);
        }
    }
}
