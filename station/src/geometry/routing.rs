use crate::{Diagram, Kind, Link, Node, Route};
mod orbital;
pub use orbital::{orbital_path, orbital_span};
mod ports;
mod trace;

fn obstacle(node: &Node) -> bool {
    !node.kind.backdrop() && node.kind != Kind::Lifeline
}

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
    let ends = (link.from, link.from_port, link.to, link.to_port);
    for other in &diagram.links {
        // A reconnect preview replaces its existing slot before grouping.
        // A new preview takes the same lane it will occupy when appended.
        if other.id == link.id {
            position = Some(count);
            count += 1;
        } else if other.route == link.route
            && other.bend.is_none()
            && ((other.from, other.from_port, other.to, other.to_port) == ends
                || (other.to, other.to_port, other.from, other.from_port) == ends)
        {
            count += 1;
        }
    }
    position.map_or(count as f32, |i| (2 * i + 1 - count) as f32) * 15.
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
            match i {
                0 => a,
                16 => through,
                32 => b,
                _ => mix(mix(a, c, t), mix(c, b, t), t),
            }
        })
        .collect()
}

// Padded node bounds for axis-aligned paths. The bottom includes the tag
// immediately below a ship. Manual bends always take priority.
#[derive(Clone, Copy)]
struct Bounds {
    left: f32,
    right: f32,
    top: f32,
    bottom: f32,
}
impl Bounds {
    fn hull(n: &Node, padding: f32) -> Self {
        Self {
            left: n.x - n.w * 0.5 - padding,
            right: n.x + n.w * 0.5 + padding,
            top: n.y - n.h * 0.5 - padding,
            bottom: n.y + n.h * 0.5 + padding,
        }
    }
    fn around(n: &Node) -> Self {
        let mut bounds = Self::hull(n, 16.);
        bounds.bottom += super::CAPTION;
        bounds
    }
    fn include(&mut self, b: Self) {
        self.left = self.left.min(b.left);
        self.right = self.right.max(b.right);
        self.top = self.top.min(b.top);
        self.bottom = self.bottom.max(b.bottom);
    }
    fn crosses(self, points: &[Point]) -> bool {
        points.windows(2).any(|p| {
            p[0][0].max(p[1][0]) > self.left
                && p[0][0].min(p[1][0]) < self.right
                && p[0][1].max(p[1][1]) > self.top
                && p[0][1].min(p[1][1]) < self.bottom
        })
    }
}

// Shared by orthogonal and compass routes. Keep parallel centerlines inside
// both endpoint hulls until the final clipping pass.
fn centerline(a: &Node, b: &Node, horizontal: bool, lane: f32) -> (Point, Point, f32) {
    let mut s = [a.x, a.y];
    let mut t = [b.x, b.y];
    let limit = if horizontal {
        a.h.min(b.h)
    } else {
        a.w.min(b.w)
    } * 0.4;
    let axis = usize::from(horizontal);
    let offset = limit * lane / (limit + lane.abs());
    s[axis] += offset;
    t[axis] += offset;
    (s, t, offset)
}

fn elbow(d: &Diagram, a: &Node, b: &Node, bend: Option<Point>, lane: f32) -> Vec<Point> {
    let gap_x = (a.x - b.x).abs() - (a.w + b.w) * 0.5;
    let gap_y = (a.y - b.y).abs() - (a.h + b.h) * 0.5;
    let horizontal = gap_x >= gap_y;
    let (s, t, offset) = centerline(a, b, horizontal, lane);
    if let Some([x, y]) = bend {
        // Connect the two L-shaped legs across the waypoint on whichever
        // axis contains it. An anchor above a horizontal link needs a U,
        // never a path that immediately doubles back on itself.
        let between_x = (x - s[0]) * (x - t[0]) <= 0.;
        let between_y = (y - s[1]) * (y - t[1]) <= 0.;
        // Dragging a bend straight past a port would trace the same line
        // twice. Bring the farther endpoint around the outside instead.
        if !between_x && s[1] == y && t[1] == y {
            let top = y - a.h.max(b.h) * 0.5 - 24.;
            return if (a.x - x).abs() > (b.x - x).abs() {
                vec![s, [s[0], top], [x, top], [x, y], t]
            } else {
                vec![s, [x, y], [x, top], [t[0], top], t]
            };
        }
        if !between_y && s[0] == x && t[0] == x {
            let left = x - a.w.max(b.w) * 0.5 - 24.;
            return if (a.y - y).abs() > (b.y - y).abs() {
                vec![s, [left, s[1]], [left, y], [x, y], t]
            } else {
                vec![s, [x, y], [left, y], [left, t[1]], t]
            };
        }
        let mut result = match (between_x, between_y) {
            (true, false) => vec![s, [s[0], y], [x, y], [t[0], y], t],
            (false, true) => vec![s, [x, s[1]], [x, y], [x, t[1]], t],
            _ if horizontal => vec![s, [x, s[1]], [x, y], [t[0], y], t],
            _ => vec![s, [s[0], y], [x, y], [x, t[1]], t],
        };
        result.dedup();
        return result;
    }
    // Center the trunk in the actual gap between faces of differently sized shapes.
    let nudge = |space: f32| {
        let margin = space.max(0.) * 0.3;
        offset.clamp(-margin, margin)
    };
    let x = (s[0] + t[0]) * 0.5 + (t[0] - s[0]).signum() * (a.w - b.w) * 0.25 + nudge(gap_x);
    let y = (s[1] + t[1]) * 0.5 + (t[1] - s[1]).signum() * (a.h - b.h) * 0.25 + nudge(gap_y);
    let via_x = |x| vec![s, [x, s[1]], [x, t[1]], t];
    let via_y = |y| vec![s, [s[0], y], [t[0], y], t];
    let mut best = if s[0] == t[0] || s[1] == t[1] {
        vec![s, t]
    } else if horizontal {
        via_x(x)
    } else {
        via_y(y)
    };
    let obstacles = || {
        d.nodes
            .iter()
            .filter(|n| n.id != a.id && n.id != b.id && obstacle(n))
            .map(Bounds::around)
    };
    let mut blocked = false;
    let mut span = Bounds::around(a);
    span.include(Bounds::around(b));
    for bounds in obstacles() {
        if bounds.crosses(&best) {
            span.include(bounds);
            blocked = true;
        }
    }
    if !blocked {
        return best;
    }

    // Try a fixed number of channels instead of a full visibility grid on
    // every frame. Prefer short routes with few elbows, keep the original
    // when every route is blocked (e.g. overlapping user-placed shapes).
    let mut cost = f32::INFINITY;
    let mut consider = |mut points: Vec<Point>| {
        points.dedup();
        let length: f32 = points
            .windows(2)
            .map(|p| (p[1][0] - p[0][0]).abs() + (p[1][1] - p[0][1]).abs())
            .sum();
        let score = length + 24. * points.len() as f32;
        if score < cost && !obstacles().any(|b| b.crosses(&points)) {
            cost = score;
            best = points;
        }
    };
    if gap_x > 0. && gap_y > 0. {
        consider(if horizontal { via_y(y) } else { via_x(x) });
        consider(vec![s, [s[0], t[1]], t]);
        consider(vec![s, [t[0], s[1]], t]);
    }
    let extra = if lane == 0. {
        0.
    } else {
        20. + 20. * lane / (20. + lane.abs())
    };
    if gap_x > 0. {
        for y in [span.top - extra, span.bottom + extra] {
            consider(via_y(y));
            if gap_x > 48. {
                let dir = (b.x - a.x).signum();
                let start_x = a.x + dir * (a.w * 0.5 + 20.);
                let end_x = b.x - dir * (b.w * 0.5 + 20.);
                consider(vec![
                    s,
                    [start_x, s[1]],
                    [start_x, y],
                    [end_x, y],
                    [end_x, t[1]],
                    t,
                ]);
            }
        }
    }
    if gap_y > 0. {
        for x in [span.left - extra, span.right + extra] {
            consider(via_x(x));
            if gap_y > 48. {
                let dir = (b.y - a.y).signum();
                let start_y = a.y + dir * (a.h * 0.5 + 20.);
                let end_y = b.y - dir * (b.h * 0.5 + 20.);
                consider(vec![
                    s,
                    [s[0], start_y],
                    [x, start_y],
                    [x, end_y],
                    [t[0], end_y],
                    t,
                ]);
            }
        }
    }
    best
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
    let lane = lane(diagram, edge);
    if let Some(points) = trace::route(from, to, edge, lane) {
        return points;
    }
    if edge.from_port.is_some() || edge.to_port.is_some() {
        let mut points = ports::route(diagram, edge, a, b, lane, ports::Mode::Original);
        if reverse {
            points.reverse();
        }
        return points;
    }
    let s = [a.x, a.y];
    let t = [b.x, b.y];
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
    let points = match edge.route {
        Route::Curve => curve(s, bend, t),
        Route::Direct if edge.bend.is_some() || lane != 0. => vec![s, bend, t],
        Route::Direct => vec![s, t],
        Route::Orthogonal => elbow(diagram, a, b, edge.bend, lane),
    };
    clip(a, b, lane, reverse, points)
}

fn clip(a: &Node, b: &Node, lane: f32, reverse: bool, mut points: Vec<Point>) -> Vec<Point> {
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
    use crate::Port;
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

    fn check_port(n: &Node, port: Port, p: Point, q: Point) {
        let [x, y] = [p[0] - n.x, p[1] - n.y];
        let [u, v] = [q[0] - p[0], q[1] - p[1]];
        match port {
            Port::Left => assert!(x == -n.w * 0.5 && y == 0. && u < 0. && v == 0.),
            Port::Right => assert!(x == n.w * 0.5 && y == 0. && u > 0. && v == 0.),
            Port::Top => assert!(x == 0. && y == -n.h * 0.5 && u == 0. && v < 0.),
            Port::Bottom => assert!(x == 0. && y == n.h * 0.5 && u == 0. && v > 0.),
        }
    }

    #[test]
    fn side_pins_keep_exact_normals_and_bends_after_moving_or_resizing() {
        let mut d = pair();
        d.nodes[1].w = 184.;
        for [x, y] in [[300., 0.], [-145., 219.], [0., 0.]] {
            d.nodes[1].x = x;
            d.nodes[1].y = y;
            for route in [Route::Direct, Route::Curve, Route::Orthogonal] {
                for a in Port::ALL {
                    for b in Port::ALL {
                        for bend in [None, Some([140., -145.])] {
                            let mut e = d.links[0].clone();
                            e.from_port = Some(a);
                            e.to_port = Some(b);
                            e.route = route;
                            e.bend = bend;
                            check(&d, &e);
                            let mut p = path(&d, &e);
                            check_port(&d.nodes[0], a, p[0], p[1]);
                            p.reverse();
                            check_port(&d.nodes[1], b, p[0], p[1]);
                            if let Some(q) = bend {
                                assert!(p.contains(&q));
                            }
                            std::mem::swap(&mut e.from, &mut e.to);
                            std::mem::swap(&mut e.from_port, &mut e.to_port);
                            assert_eq!(path(&d, &e), p);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn one_pinned_side_leaves_the_other_free_and_skirts_blockers() {
        let mut d = pair();
        d.nodes[1].x = 600.;
        d.nodes.push(Node::new(Kind::Server, 300., 0.));
        let mut e = d.links[0].clone();
        e.route = Route::Orthogonal;
        e.from_port = Some(Port::Right);
        for sign in [1., -1.] {
            d.nodes[1].x = sign * 600.;
            d.nodes[2].x = sign * 300.;
            let p = path(&d, &e);
            check_port(&d.nodes[0], Port::Right, p[0], p[1]);
            let toward = if sign > 0. { Port::Left } else { Port::Right };
            check_port(&d.nodes[1], toward, p[p.len() - 1], p[p.len() - 2]);
            assert!(!Bounds::around(&d.nodes[2]).crosses(&p), "{p:?}");
        }
    }

    #[test]
    fn adjacent_ports_keep_their_axis_at_large_world_coordinates() {
        let mut d = pair();
        d.nodes[0].x = 998_000.;
        d.nodes[1].x = (d.nodes[0].x + 128.).next_up();
        let mut e = d.links[0].clone();
        e.from_port = Some(Port::Right);
        e.to_port = Some(Port::Top);
        for route in [Route::Direct, Route::Orthogonal, Route::Curve] {
            e.route = route;
            let p = path(&d, &e);
            check_port(&d.nodes[0], Port::Right, p[0], p[1]);
        }
    }

    #[test]
    fn a_direct_dogleg_past_an_obscured_side_preserves_the_free_diagonal() {
        let mut d = pair();
        d.nodes[1].y = 54.;
        let mut e = d.links[0].clone();
        e.from_port = Some(Port::Right);
        e.to_port = Some(Port::Bottom);
        let points = path(&d, &e);
        assert!(
            points
                .windows(2)
                .any(|w| w[0][0] != w[1][0] && w[0][1] != w[1][1])
        );
        for w in points.windows(2) {
            for n in &d.nodes {
                assert!(radius(n, mix(w[0], w[1], 0.5)) > 1.);
            }
        }
    }

    #[test]
    fn a_curve_bows_outwards_even_when_the_pinned_faces_point_away() {
        let d = pair();
        let mut e = d.links[0].clone();
        e.route = Route::Curve;
        for (a, b) in [(Port::Top, Port::Top), (Port::Left, Port::Right)] {
            e.from_port = Some(a);
            e.to_port = Some(b);
            let p = path(&d, &e);
            assert!(p.len() > 12, "{p:?}");
            assert!(p.iter().any(|q| q[1] < -70.));
            for q in &p[1..p.len() - 1] {
                assert!(d.nodes.iter().all(|n| radius(n, *q) >= 1.));
            }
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

    #[test]
    fn drafts_preview_their_committed_lane_without_shifting_unrelated_ports() {
        let mut d = pair();
        let mut draft = Link::new(d.nodes[1].id, d.nodes[0].id);
        let preview = path(&d, &draft);
        d.links.push(draft.clone());
        assert_eq!(path(&d, &draft), preview);
        draft.to_port = Some(crate::Port::Right);
        let preview = path(&d, &draft);
        d.links[1] = draft.clone();
        assert_eq!(path(&d, &draft), preview);
        assert_eq!(lane(&d, &d.links[0]), 0.);
        let mut replacement = d.links[0].clone();
        replacement.from_port = Some(crate::Port::Right);
        let preview = path(&d, &replacement);
        d.links[0] = replacement;
        assert_eq!(lane(&d, &d.links[0]), -15.);
        assert_eq!(path(&d, &d.links[0]), preview);
    }

    #[test]
    fn parallel_links_with_left_ports_separate_outside_the_source() {
        let mut d = pair();
        d.links.push(Link::new(d.nodes[1].id, d.nodes[0].id));
        for route in [Route::Direct, Route::Curve, Route::Orthogonal] {
            for e in &mut d.links {
                e.route = route;
                e.from_port = Some(Port::Left);
                e.to_port = Some(Port::Left);
            }
            let first = path(&d, &d.links[0]);
            let mut second = path(&d, &d.links[1]);
            second.reverse();
            assert_ne!(first, second);
            for p in [first, second] {
                for w in p.windows(2) {
                    for n in &d.nodes {
                        for t in [0.25, 0.5, 0.75] {
                            assert!(radius(n, mix(w[0], w[1], t)) > 1., "{p:?}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn parallel_top_ports_use_separate_exterior_channels_without_extra_elbows() {
        let mut d = pair();
        d.nodes[1].h = 110.;
        d.links.push(Link::new(d.nodes[1].id, d.nodes[0].id));
        for e in &mut d.links {
            e.route = Route::Orthogonal;
            e.from_port = Some(Port::Top);
            e.to_port = Some(Port::Top);
        }
        let first = path(&d, &d.links[0]);
        let second = path(&d, &d.links[1]);
        assert_ne!(first[1][1], second[1][1]);
        for run in [first, second] {
            assert_eq!(run.len(), 4);
            assert_eq!(run[1][1], run[2][1]);
            assert!(run[1][1] < -55.);
        }
    }

    #[test]
    fn elbow_bypasses_horizontal_and_vertical_obstacles_and_their_captions() {
        let mut d = pair();
        d.links.push(Link::new(d.nodes[1].id, d.nodes[0].id));
        for link in &mut d.links {
            link.route = Route::Orthogonal;
        }
        d.nodes.push(Node::new(Kind::Server, 260., 0.));
        for [x, y] in [
            [520., 0.],
            [0., 490.],
            [-520., 0.],
            [0., -490.],
            [510., 100.],
        ] {
            d.nodes[1].x = x;
            d.nodes[1].y = y;
            d.nodes[2].x = x * 0.5;
            d.nodes[2].y = y * 0.5;
            for edge in &d.links {
                check(&d, edge);
                let points = path(&d, edge);
                assert!(!Bounds::around(&d.nodes[2]).crosses(&points), "{points:?}");
            }
            let mut reversed = path(&d, &d.links[1]);
            reversed.reverse();
            assert_ne!(path(&d, &d.links[0]), reversed);
        }
    }

    #[test]
    fn automatic_routing_does_not_replace_a_manual_anchor() {
        let mut d = pair();
        d.nodes[1].x = 600.;
        d.nodes.push(Node::new(Kind::Server, 300., 0.));
        d.links[0].route = Route::Orthogonal;
        let auto = path(&d, &d.links[0]);
        assert_eq!(auto.len(), 4);
        assert!(auto[1][1] < 0.);
        let anchor = [275., 220.];
        d.links[0].bend = Some(anchor);
        let manual = path(&d, &d.links[0]);
        assert!(manual.contains(&anchor));
        check(&d, &d.links[0]);
    }

    #[test]
    fn a_bend_past_an_aligned_port_keeps_the_return_leg_visible() {
        let mut d = pair();
        d.links[0].route = Route::Orthogonal;
        for [x, y] in [[300., 0.], [0., 300.]] {
            d.nodes[1].x = x;
            d.nodes[1].y = y;
            for factor in [-0.5, 1.5] {
                let bend = [x * factor, y * factor];
                d.links[0].bend = Some(bend);
                let p = path(&d, &d.links[0]);
                assert!(p.contains(&bend));
                assert_eq!(p.len(), 5);
                check(&d, &d.links[0]);
            }
        }
    }
}
