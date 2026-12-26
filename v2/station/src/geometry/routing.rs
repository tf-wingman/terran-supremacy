use crate::{Diagram, Kind, Link, Node, Route};

type Point = [f32; 2];

fn mix(a: Point, b: Point, t: f32) -> Point {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}

// Radius in shape-relative units. A point on the hull has radius one.
fn radius(n: &Node, p: Point) -> f32 {
    let x = (p[0] - n.x).abs() * 2. / n.w;
    let y = (p[1] - n.y).abs() * 2. / n.h;
    match n.kind {
        Kind::App | Kind::Ellipse => x.hypot(y),
        Kind::Decision => x + y,
        _ => x.max(y),
    }
}

fn trim(node: &Node, points: &mut Vec<Point>) -> bool {
    let Some(i) = points.iter().position(|&p| radius(node, p) > 1.) else {
        return false;
    };
    if i == 0 {
        return false;
    }
    let mut inside = points[i - 1];
    let mut outside = points[i];
    if inside == [node.x, node.y] {
        inside = mix(inside, outside, radius(node, outside).recip());
    } else {
        // Offset lanes and sampled curves enter the shape off-axis. Intersect
        // the last inside segment rather than extending the center ray.
        for _ in 0..30 {
            let mid = mix(inside, outside, 0.5);
            if mid == inside || mid == outside {
                break;
            }
            if radius(node, mid) <= 1. {
                inside = mid;
            } else {
                outside = mid;
            }
        }
    }
    points.drain(..i - 1);
    points[0] = inside;
    true
}

fn lane(diagram: &Diagram, link: &Link) -> f32 {
    if link.bend.is_some() {
        return 0.;
    }
    let mut position = None;
    let mut count = 0;
    for other in &diagram.links {
        if other.route == link.route
            && other.bend.is_none()
            && ((other.from, other.to) == (link.from, link.to)
                || (other.to, other.from) == (link.from, link.to))
        {
            if other.id == link.id {
                position = Some(count);
            }
            count += 1;
        }
    }
    position.map_or(0., |i| (2 * i + 1 - count) as f32 * 15.)
}

fn curve(a: Point, through: Point, b: Point) -> Vec<Point> {
    // Make the dragged bend lie on the curve itself, at t = 1/2.
    let c = [
        2. * through[0] - (a[0] + b[0]) * 0.5,
        2. * through[1] - (a[1] + b[1]) * 0.5,
    ];
    (0..=32)
        .map(|i| {
            let t = i as f32 / 32.;
            if i == 16 {
                through
            } else {
                mix(mix(a, c, t), mix(c, b, t), t)
            }
        })
        .collect()
}

fn elbow(a: &Node, b: &Node, bend: Option<Point>, lane: f32) -> Vec<Point> {
    let horizontal = (a.x - b.x).abs() >= (a.y - b.y).abs();
    let mut s = [a.x, a.y];
    let mut t = [b.x, b.y];
    let limit = if horizontal {
        a.h.min(b.h)
    } else {
        a.w.min(b.w)
    } * 0.4;
    let axis = usize::from(horizontal);
    let offset = lane.clamp(-limit, limit);
    s[axis] += offset;
    t[axis] += offset;
    if let Some([x, y]) = bend {
        // Connect the two L-shaped legs across the waypoint on whichever
        // axis contains it. An anchor above a horizontal link needs a U,
        // never a path that immediately doubles back on itself.
        let between_x = (x - s[0]) * (x - t[0]) <= 0.;
        let between_y = (y - s[1]) * (y - t[1]) <= 0.;
        let mut result = match (between_x, between_y) {
            (true, false) => vec![s, [s[0], y], [x, y], [t[0], y], t],
            (false, true) => vec![s, [x, s[1]], [x, y], [x, t[1]], t],
            _ if horizontal => vec![s, [x, s[1]], [x, y], [t[0], y], t],
            _ => vec![s, [s[0], y], [x, y], [x, t[1]], t],
        };
        result.dedup();
        return result;
    }
    if s[0] == t[0] || s[1] == t[1] {
        return vec![s, t];
    }
    let [x, y] = mix(s, t, 0.5);
    let mut result = if horizontal {
        vec![s, [x, s[1]], [x, t[1]], t]
    } else {
        vec![s, [s[0], y], [t[0], y], t]
    };
    result.dedup();
    result
}

/// A single geometry for drawing, pointer hit-testing and direction arrows.
/// Endpoints follow their node outlines. Missing endpoints produce no path.
pub fn path(diagram: &Diagram, edge: &Link) -> Vec<[f32; 2]> {
    let (Some(from), Some(to)) = (diagram.node(edge.from), diagram.node(edge.to)) else {
        return vec![];
    };
    // A common orientation gives opposite directions independent lanes, and
    // reversing an arrow keeps its existing trajectory.
    let reverse = from.id > to.id;
    let (a, b) = if reverse { (to, from) } else { (from, to) };
    let s = [a.x, a.y];
    let t = [b.x, b.y];
    let lane = lane(diagram, edge);
    let dx = t[0] - s[0];
    let dy = t[1] - s[1];
    let distance = dx.hypot(dy);
    let mid = mix(s, t, 0.5);
    let offset = if edge.route == Route::Curve {
        lane + (distance * 0.18).clamp(32., 96.)
    } else {
        lane
    };
    let bend = edge.bend.unwrap_or_else(|| {
        let scale = offset / distance.max(0.001);
        [mid[0] - dy * scale, mid[1] + dx * scale]
    });
    let mut points = match edge.route {
        Route::Curve => curve(s, bend, t),
        Route::Direct if edge.bend.is_some() || lane != 0. => vec![s, bend, t],
        Route::Direct => vec![s, t],
        Route::Orthogonal => elbow(a, b, edge.bend, lane),
    };
    let from_visible = trim(a, &mut points);
    points.reverse();
    if !from_visible || !trim(b, &mut points) {
        // Overlapping or touching footprints have no direct visible span.
        // Route around the exterior instead of drawing a reversed arrow.
        let side = if a.x < b.x || a.x == b.x && lane <= 0. {
            -1.
        } else {
            1.
        };
        let up = if a.y >= b.y { -1. } else { 1. };
        let x = a.x + side * (a.w.max(b.w) * 0.5 + 24. + lane.abs());
        let y = b.y + up * (a.h.max(b.h) * 0.5 + 24. + lane.abs());
        points = vec![
            [b.x, b.y + up * b.h * 0.5],
            [b.x, y],
            [x, y],
            [x, a.y],
            [a.x + side * a.w * 0.5, a.y],
        ];
    }
    if !reverse {
        points.reverse();
    }
    points.dedup();
    points
}

#[cfg(test)]
mod tests {
    use super::*;
    fn pair() -> Diagram {
        let mut d = Diagram::new("Pair");
        d.nodes.push(Node::new(Kind::App, 0., 0.));
        d.nodes.push(Node::new(Kind::Decision, 300., 0.));
        d.links.push(Link::new(d.nodes[0].id, d.nodes[1].id));
        d
    }
    fn check(d: &Diagram, e: &Link) {
        let p = path(d, e);
        assert!(p.len() >= 2);
        assert!(p.iter().flatten().all(|x| x.is_finite()));
        assert!(p.windows(2).all(|pair| pair[0] != pair[1]));
        if e.route == Route::Orthogonal {
            assert!(
                p.windows(2)
                    .all(|pair| pair[0][0] == pair[1][0] || pair[0][1] == pair[1][1]),
                "{p:?}"
            );
        }
        assert!((radius(d.node(e.from).unwrap(), p[0]) - 1.).abs() < 0.001);
        assert!((radius(d.node(e.to).unwrap(), *p.last().unwrap()) - 1.).abs() < 0.001);
    }
    #[test]
    fn clipping_uses_node_footprints_and_link_direction() {
        let mut d = pair();
        assert_eq!(path(&d, &d.links[0]), [[64., 0.], [236., 0.]]);
        d.nodes[1].y = 150.;
        for mode in [Route::Direct, Route::Curve, Route::Orthogonal] {
            d.links[0].route = mode;
            check(&d, &d.links[0]);
            let mut reverse = d.links[0].clone();
            std::mem::swap(&mut reverse.from, &mut reverse.to);
            let mut expected = path(&d, &d.links[0]);
            expected.reverse();
            assert_eq!(expected, path(&d, &reverse));
        }
        d.nodes.clear();
        assert!(path(&d, &d.links[0]).is_empty());
    }

    #[test]
    fn explicit_anchors_lie_on_the_painted_links() {
        let mut d = pair();
        for mode in [Route::Direct, Route::Curve, Route::Orthogonal] {
            d.links[0].route = mode;
            d.links[0].bend = Some([150., -120.]);
            check(&d, &d.links[0]);
            let points = path(&d, &d.links[0]);
            assert!(points.contains(&[150., -120.]));
            assert!(points.windows(3).all(|w| w[0] != w[2]));
        }
    }

    #[test]
    fn reciprocal_links_and_coincident_centers_are_visible() {
        let mut d = pair();
        d.links.push(Link::new(d.nodes[1].id, d.nodes[0].id));
        for mode in [Route::Direct, Route::Curve, Route::Orthogonal] {
            d.nodes[1].x = 300.;
            for e in &mut d.links {
                e.route = mode;
            }
            let mut reversed = path(&d, &d.links[1]);
            reversed.reverse();
            assert_ne!(path(&d, &d.links[0]), reversed);
            for x in [300., 128., 64., 0.] {
                d.nodes[1].x = x;
                for e in &d.links {
                    check(&d, e);
                }
            }
        }
    }
}
