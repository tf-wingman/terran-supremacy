//! A route has a single software meaning even when the pressure tube bends.
mod clearance;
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

    /// Leave from a radial transfer port before changing level.
    fn approach(self, other: Vec3, normal: Vec3) -> Vec<Vec3> {
        let delta = other - self.center;
        let port = |offset: Vec3, out: Vec3| vec![self.center + offset, self.center + offset + out];
        let r = match self.kind {
            Kind::Frontend => {
                // Approach axially at a pressure node, beyond the solar sweep.
                let direction = if delta.z < 0. { -1. } else { 1. };
                return port(
                    frontend::port(self.count, delta.x.signum(), direction),
                    Vec3::Z * direction * 1.462,
                );
            }
            Kind::Database => {
                let out = if delta.z < 0. { Vec3::NEG_Z } else { Vec3::Z };
                return port(out * data::DOCK_Z, out * 1.135);
            }
            Kind::Backend => station::ring_radius(self.count),
        };
        let planar = delta.reject_from_normalized(normal);
        let dir = backend::dock_direction(self.count, planar.normalize_or(Vec3::X));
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

#[derive(PartialEq, Debug)]
pub struct Route {
    points: Vec<Vec3>,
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
        Self { points }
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
}

/// A pressure capsule on a service carriage. Its forward hatch faces
/// the dependency and both guide shoes ride the outside of the truss.
pub fn shuttle() -> Mesh {
    let mut y = Yard::default();
    y.mount(Vec3::ZERO, Quat::from_rotation_x(-FRAC_PI_2), |y| {
        y.mount(Vec3::Y * 0.087, Quat::IDENTITY, |y| {
            y.vessel(0.181, 0.285, CERAMIC)
        });
        y.mount(Vec3::Y * 0.371, Quat::IDENTITY, |y| y.hatch(0.134));
        y.lathe(
            Vec3::ZERO,
            &[
                (0.002, -0.146, STEEL),
                (0.171, -0.146, GRAPHITE),
                (0.189, -0.173, FOIL),
                (0.187, -0.33, STEEL),
                (0.161, -0.372, GRAPHITE),
                (0.002, -0.372, GRAPHITE),
            ],
            12,
        );
        for i in 0..4 {
            let a = i as f32 * FRAC_PI_2;
            y.mount(polar(0.179, -0.239, a), Quat::from_rotation_y(a), |y| {
                y.panel(Vec3::ZERO, Vec3::new(0.112, 0.225, 0.095), STEEL);
                y.panel(Vec3::Z * 0.053, Vec3::new(0.089, 0.124, 0.015), BRASS);
                y.drum(-Vec3::Y * 0.137, 0.041, 0.074, GRAPHITE);
                y.drum(-Vec3::Y * 0.176, 0.029, 0.011, SILVER);
                y.mount(
                    Vec3::new(0., 0.406, 0.),
                    Quat::from_rotation_x(FRAC_PI_2),
                    |y| {
                        y.drum(Vec3::ZERO, 0.078, 0.023, GRAPHITE);
                        y.drum(Vec3::Y * 0.015, 0.061, 0.019, GLASS);
                    },
                );
                y.panel(
                    Vec3::new(0., 0.079, 0.055),
                    Vec3::new(0.071, 0.034, 0.027),
                    [RED, WARM, ICE, WARM][i],
                );
            });
        }
    });
    for z in [-0.203, 0.214] {
        let p = Vec3::new(0., -0.21, z);
        y.panel(p, Vec3::new(0.285, 0.112, 0.143), STEEL);
        for side in [-1., 1.] {
            y.panel(
                p + Vec3::new(side * 0.064, -0.066, 0.),
                Vec3::new(0.042, 0.054, 0.153),
                BRASS,
            );
        }
    }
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
                    assert!(route.points[0].distance(a.center) > 1.);
                    assert!(route.points.last().unwrap().distance(b.center) > 1.);
                    assert!(route.spans().all(|(p, q)| p.distance(q) > 0.009));
                }
            }
        }
    }

    #[test]
    fn starter_corridors_clear_the_pressure_ring() {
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
    fn a_vertical_connection_rises_outside_the_ports() {
        let q = Quat::from_rotation_x(station::RING_TILT);
        let a = Dock::new(Vec3::ZERO, Kind::Backend, 4);
        for height in [-12., 12.] {
            let b = Dock::new(q * Vec3::Y * height, Kind::Database, 1);
            let route = Route::new(a, b);
            for (start, end) in route.spans() {
                for i in 0..=100 {
                    let p = q.inverse() * start.lerp(end, i as f32 / 100.);
                    assert!(
                        p.y.abs() > 2.8 || p.x.hypot(p.z) > station::ring_radius(a.count) + 0.8
                    );
                }
            }
        }
    }
    #[test]
    fn a_transfer_truss_connects_the_two_ring_ports() {
        let a = Dock::new(Vec3::ZERO, Kind::Backend, 3);
        let b = Dock::new(Vec3::X * 17., Kind::Backend, 8);
        let r = Route::new(a, b);
        assert_eq!(r.joints().count(), 2);
        let dock = Vec3::Y * backend::DOCK_HEIGHT;
        let q = Quat::from_rotation_x(station::RING_TILT);
        for (end, at, dir) in [(a, 0, Vec3::X), (b, r.points.len() - 1, Vec3::NEG_X)] {
            let p = end.center
                + q * dock
                + backend::dock_direction(end.count, dir)
                    * (station::ring_radius(end.count) + backend::DOCK_RADIUS);
            assert!(r.points[at].distance(p) < 0.001);
        }
        let segments = r.spans().collect::<Vec<_>>();
        assert!(segments.windows(2).all(|pair| pair[0].1 == pair[1].0));
    }
}
