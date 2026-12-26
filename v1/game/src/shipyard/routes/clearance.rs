//! Keep a bridge above, below or beside unrelated services. Work only on
//! render coordinates: diverting a span never adds a dependency or port.
use super::*;
use station::{Id, Link, Station};

#[derive(Clone, Copy, PartialEq)]
struct Site {
    min: Vec3,
    max: Vec3,
}

impl Site {
    fn around(dock: Dock) -> Self {
        let p = dock.center;
        // The outer rail carries a capsule 0.516 units off the tube axis.
        let r = Vec3::from(dock.kind.clearance(dock.count)) + Vec3::splat(0.82);
        Self {
            min: p - r,
            max: p + r,
        }
    }

    fn union(self, other: Self) -> Self {
        Self {
            min: self.min.min(other.min),
            max: self.max.max(other.max),
        }
    }

    /// Clip the finite segment against the three pairs of parallel faces.
    fn crosses(self, a: Vec3, b: Vec3) -> bool {
        let (mut start, mut end) = (0.0_f32, 1.0_f32);
        for k in 0..3 {
            let d = b[k] - a[k];
            if d.abs() < 0.00001 {
                if a[k] < self.min[k] || a[k] > self.max[k] {
                    return false;
                }
                continue;
            }
            let lo = (self.min[k] - a[k]) / d;
            let hi = (self.max[k] - a[k]) / d;
            start = start.max(lo.min(hi));
            end = end.min(lo.max(hi));
            if start > end {
                return false;
            }
        }
        true
    }

    fn bend(self, a: Vec3, b: Vec3, along: usize, across: usize, positive: bool) -> [Vec3; 2] {
        let edge = if positive {
            self.max[across] + 0.06
        } else {
            self.min[across] - 0.06
        };
        [self.min[along] - 0.06, self.max[along] + 0.06].map(|plane| {
            let t = ((plane - a[along]) / (b[along] - a[along])).clamp(0., 1.);
            let mut v = a.lerp(b, t);
            v[across] = edge;
            v
        })
    }
}

fn bypass(a: Vec3, b: Vec3, sites: &[Site]) -> Option<[Vec3; 2]> {
    let barrier = sites
        .iter()
        .copied()
        .filter(|s| s.crosses(a, b))
        .reduce(Site::union)?;
    let d = (b - a).abs();
    let axis = (0..3).max_by(|&i, &j| d[i].total_cmp(&d[j]))?;
    let reverse = a[axis] > b[axis];
    let (a, b) = if reverse { (b, a) } else { (a, b) };
    // Try the four transverse faces. If a candidate hits another station,
    // include its bounds and retry. Every retry expands the group.
    let mut best = None;
    let mut length = f32::INFINITY;
    for side in (0..3).filter(|&k| k != axis) {
        for positive in [true, false] {
            let mut bounds = barrier;
            loop {
                let [p, q] = bounds.bend(a, b, axis, side, positive);
                let distance = a.distance(p) + p.distance(q) + q.distance(b);
                if distance >= length {
                    break;
                }
                let blocked = sites
                    .iter()
                    .copied()
                    .filter(|s| s.crosses(a, p) || s.crosses(p, q) || s.crosses(q, b))
                    .reduce(Site::union);
                let Some(other) = blocked else {
                    length = distance;
                    best = Some([p, q]);
                    break;
                };
                let combined = bounds.union(other);
                if combined == bounds {
                    break;
                }
                bounds = combined;
            }
        }
    }
    best.map(|[p, q]| if reverse { [q, p] } else { [p, q] })
}

impl Route {
    /// Replace a single dock during construction. It can be an endpoint
    /// of this dependency or a new obstacle for a completely different one.
    pub fn plan(city: &Station, link: Link, proposal: Option<(Id, Dock)>) -> Option<Self> {
        let endpoint = |id| match proposal {
            Some((changed, dock)) if changed == id => Some(dock),
            _ => city.get(id).map(Dock::from),
        };
        let route = Self::new(endpoint(link.from)?, endpoint(link.to)?);
        let sites = city
            .structures
            .iter()
            .filter(|n| !proposal.is_some_and(|(id, _)| n.id == id))
            .map(|n| (n.id, Dock::from(n)))
            .chain(proposal)
            .filter(|(id, _)| *id != link.from && *id != link.to)
            .map(|(_, dock)| Site::around(dock))
            .collect::<Vec<_>>();
        let mut points = Vec::with_capacity(route.points.len());
        for (a, b) in route.spans() {
            points.push(a);
            if let Some(turns) = bypass(a, b, &sites) {
                points.extend(turns);
            }
        }
        points.push(*route.points.last()?);
        points.dedup_by(|a, b| a.distance_squared(*b) < 0.0001);
        Some(Self { points })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bridge_over_a_third_station_keeps_the_same_ports_both_ways() {
        let mut city = Station::default();
        city.structures.retain(|s| [1, 3, 5].contains(&s.id));
        city.structures[1].position = [0., 0., 15.];
        city.structures[2].position = [0., 0., -15.];
        let a = Dock::from(&city.structures[1]);
        let b = Dock::from(&city.structures[2]);
        let link = Link {
            from: 3,
            to: 5,
            relation: Relation::Reads,
        };
        let ring = Site::around(Dock::from(&city.structures[0]));
        let direct = Route::new(a, b);
        let route = Route::plan(&city, link, None).unwrap();
        assert_eq!(&direct.points[..2], &route.points[..2]);
        assert_eq!(route.points.last(), direct.points.last());
        assert!(route.spans().all(|(a, b)| !ring.crosses(a, b)));
        let reverse = Route::plan(
            &city,
            Link {
                from: 5,
                to: 3,
                ..link
            },
            None,
        )
        .unwrap();
        assert!(route.points.iter().eq(reverse.points.iter().rev()));
        city.structures[0].position[0] = 12.;
        assert_eq!(
            direct.points,
            Route::plan(&city, link, None).unwrap().points
        );
    }

    #[test]
    fn crossing_an_occupied_row_works_on_each_axis() {
        for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
            let a = -axis * 14.;
            let b = axis * 14.;
            let sites = [a * 0.4, b * 0.4, Vec3::Y * 3.].map(|p| Site {
                min: p - Vec3::splat(2.),
                max: p + Vec3::splat(2.),
            });
            let [p, q] = bypass(a, b, &sites).unwrap();
            for site in sites {
                assert!(!site.crosses(a, p) && !site.crosses(p, q) && !site.crosses(q, b));
            }
        }
    }
}
