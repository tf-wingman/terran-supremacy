//! In orbit, straight links use the eight compass headings. The conventional
//! path and saved coordinates remain independent of this projection.
use super::{Bounds, Point, centerline, clip, elbow, lane, obstacle, path, ports, radius};
use crate::{Diagram, Kind, Link, Node, Route};

/// An open bridge preview or one span between two fixed waypoints.
pub fn orbital_span(start: Point, end: Point) -> Vec<Point> {
    if start == end {
        return vec![start];
    }
    let dx = (end[0] - start[0]).abs();
    let dy = (end[1] - start[1]).abs();
    if dx == 0. || dy == 0. || dx == dy {
        return vec![start, end];
    }
    // Keep the diagonal centered along the longer axis. Near a perfect
    // diagonal use a single straight lead instead of two tiny stubs.
    let axis = usize::from(dy > dx);
    let extra = (dx - dy).abs();
    let step = (end[axis] - start[axis]).signum() * extra;
    let [mut a, mut b] = [start, end];
    if extra < 24. {
        if step > 0. {
            a[axis] += step;
            return vec![start, a, end];
        }
        b[axis] -= step;
        return vec![start, b, end];
    }
    a[axis] += step * 0.5;
    b[axis] -= step * 0.5;
    vec![start, a, b, end]
}

/// Route an orbital bridge without moving the operator's anchors, even
/// when the endpoints of an imported trace move off their original axes.
pub fn orbital_path(diagram: &Diagram, edge: &Link) -> Vec<Point> {
    if edge.route == Route::Direct
        && edge.from != edge.to
        && edge.trace.start.is_none()
        && edge.trace.end.is_none()
        && edge.trace.via.is_empty()
        && let (Some(a), Some(b)) = (diagram.node(edge.from), diagram.node(edge.to))
        && a.kind != Kind::Lifeline
        && b.kind != Kind::Lifeline
    {
        if edge.from_port.is_some() || edge.to_port.is_some() {
            return pinned(diagram, a, b, edge);
        }
        if edge.bend.is_none() {
            return free(diagram, a, b, lane(diagram, edge));
        }
    }
    let mut guide = path(diagram, edge);
    if edge.route == Route::Curve || guide.len() < 2 {
        return guide;
    }
    let run = follow(&guide, edge.route);
    // Fractional anchors can be a few ulps inside a hull. A contact on
    // its own side is not an obstruction.
    if folds(&run)
        || diagram
            .nodes
            .iter()
            .any(|n| obstacle(n) && ports::crosses(Bounds::hull(n, -0.01), &run))
    {
        return detour(diagram, &mut guide);
    }
    run
}

fn follow(guide: &[Point], route: Route) -> Vec<Point> {
    let mut points = vec![guide[0]];
    for pair in guide.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        if a[0] != b[0] && a[1] != b[1] {
            if route == Route::Orthogonal {
                points.push(if a[0] < b[0] {
                    [a[0], b[1]]
                } else {
                    [b[0], a[1]]
                });
            } else {
                let span = orbital_span(a, b);
                points.extend_from_slice(&span[1..span.len() - 1]);
            }
        }
        points.push(b);
    }
    points.dedup();
    points
}

fn folds(run: &[Point]) -> bool {
    run.windows(3).any(|p| {
        (p[1][0] - p[0][0]) * (p[2][0] - p[1][0]) + (p[1][1] - p[0][1]) * (p[2][1] - p[1][1]) < 0.
    })
}

// A moved endpoint can pass a fixed waypoint and fold the bridge back
// onto itself. Route each span into the next on a compatible heading,
// preserving even collinear waypoints for subsequent editing.
fn detour(d: &Diagram, anchors: &mut [Point]) -> Vec<Point> {
    let reverse = anchors.first() > anchors.last();
    if reverse {
        anchors.reverse();
    }
    let bound = |[x, y]: Point| Bounds {
        left: x,
        right: x,
        top: y,
        bottom: y,
    };
    let mut obstacles = vec![bound(anchors[0]); 2];
    obstacles.extend(
        d.nodes
            .iter()
            .filter(|n| obstacle(n))
            .map(|n| Bounds::hull(n, 0.)),
    );
    let mut run = vec![anchors[0]];
    for (i, pair) in anchors.windows(2).enumerate() {
        let (a, b) = (pair[0], pair[1]);
        obstacles[0] = bound(a);
        obstacles[1] = bound(b);
        let prev = run[run.len().saturating_sub(2)];
        let next = anchors.get(i + 2).copied().unwrap_or(b);
        let span = ports::leg([prev, a], [next, b], &obstacles, false, 0.);
        run.extend_from_slice(&span[1..]);
    }
    if reverse {
        run.reverse();
    }
    run
}

fn blocked(d: &Diagram, a: &Node, b: &Node, run: &[Point], bounds: fn(&Node) -> Bounds) -> bool {
    d.nodes
        .iter()
        .any(|n| n.id != a.id && n.id != b.id && obstacle(n) && ports::crosses(bounds(n), run))
}

// Drop redundant collinear port leads, but keep a visible anchor on an
// operator-positioned bend. Imported trace points never pass through here.
fn simplify(points: Vec<Point>, bend: Option<Point>) -> Vec<Point> {
    let mut run: Vec<Point> = Vec::with_capacity(points.len());
    for c in points {
        if let [.., a, b] = run.as_slice()
            && Some(*b) != bend
        {
            let x = [b[0] - a[0], b[1] - a[1]];
            let y = [c[0] - b[0], c[1] - b[1]];
            if x[0] * y[1] == x[1] * y[0] && x[0] * y[0] + x[1] * y[1] > 0. {
                run.pop();
            }
        }
        run.push(c);
    }
    run
}

// Separate reciprocal links along the longest clear straight. Moving an
// interior span keeps its two right angles. At a fixed port, split and
// rejoin at 45 degrees after leaving a short straight approach.
fn split_lane(d: &Diagram, line: &[Point], lane: f32) -> Option<Vec<Point>> {
    let mut spans: Vec<_> = line
        .windows(2)
        .enumerate()
        .map(|(i, w)| {
            let len = (w[0][0] - w[1][0]).abs() + (w[0][1] - w[1][1]).abs();
            (i, len)
        })
        .collect();
    spans.sort_by(|a, b| b.1.total_cmp(&a.1));
    for limit in [64., 20., 8.] {
        let amount = lane * limit / (limit + lane.abs());
        for &(i, len) in &spans {
            let [mut p, mut q] = [line[i], line[i + 1]];
            let axis = usize::from(p[0] == q[0]);
            let side = 1 - axis;
            let sign = (q[axis] - p[axis]).signum();
            p[side] += sign * amount;
            q[side] += sign * amount;
            let mut run = line.to_vec();
            if i > 0 && i + 2 < line.len() {
                run[i] = p;
                run[i + 1] = q;
                if (run[i - 1][side] - p[side]).abs() < 6.
                    || (run[i + 2][side] - q[side]).abs() < 6.
                    || folds(&run)
                {
                    continue;
                }
            } else {
                let lead = 8.;
                let inset = lead + amount.abs();
                if len <= 2. * inset + 4. {
                    continue;
                }
                let [mut a, mut b] = [line[i], line[i + 1]];
                a[axis] += lead * sign;
                b[axis] -= lead * sign;
                p[axis] += inset * sign;
                q[axis] -= inset * sign;
                run.splice(i + 1..i + 1, [a, p, q, b]);
            }
            if !d
                .nodes
                .iter()
                .any(|n| obstacle(n) && ports::crosses(Bounds::hull(n, 0.), &run))
            {
                return Some(run);
            }
        }
    }
    None
}

fn pinned(d: &Diagram, a: &Node, b: &Node, edge: &Link) -> Vec<Point> {
    use ports::Mode;
    let reverse = a.id > b.id;
    let (a, b) = if reverse { (b, a) } else { (a, b) };
    let lane = lane(d, edge);
    let route = |mode| ports::route(d, edge, a, b, 0., mode);
    // A pair of outward-facing pins can require a long chain of tiny
    // diagonals. Prefer a wider channel when a span needs over four turns.
    let direct = (lane == 0.)
        .then(|| simplify(follow(&route(Mode::Original), Route::Direct), edge.bend))
        .filter(|p| p.len() <= 6 && !folds(p) && !blocked(d, a, b, p, Bounds::around));
    let mut run = direct.unwrap_or_else(|| {
        let mut run = simplify(route(Mode::Detour), edge.bend);
        let hits_hull = |p: &[Point]| blocked(d, a, b, p, |n| Bounds::hull(n, 0.));
        if hits_hull(&run) {
            let tight = simplify(route(Mode::Tight), edge.bend);
            if !hits_hull(&tight) {
                run = tight;
            }
        }
        run
    });
    if lane != 0. {
        run = split_lane(d, &run, lane).unwrap_or(run);
    }
    if reverse {
        run.reverse();
    }
    run
}

// If the diagonal would end less than one socket away from the hull,
// extend it straight into the hull and let clipping find the contact.
fn seat_diagonal(node: &Node, run: &mut Vec<Point>) {
    let [_, elbow, next, ..] = run.as_slice() else {
        return;
    };
    if elbow[0] == next[0] || elbow[1] == next[1] || radius(node, *elbow) <= 1. {
        return;
    }
    let inside = [0, 1].map(|i| elbow[i] - 8. * (next[i] - elbow[i]).signum());
    if radius(node, inside) < 1. {
        run.remove(0);
        run[0] = inside;
    }
}

fn free(d: &Diagram, a: &Node, b: &Node, lane: f32) -> Vec<Point> {
    let reverse = a.id > b.id;
    let (a, b) = if reverse { (b, a) } else { (a, b) };
    let horizontal = (a.x - b.x).abs() >= (a.y - b.y).abs();
    let (mut s, mut t, _) = centerline(a, b, horizontal, lane);
    // A tiny offset should not add two elbows. Slide the two unpinned
    // contacts together without moving either ship or changing its links.
    let axis = usize::from(horizontal);
    let size = if horizontal {
        a.h.min(b.h)
    } else {
        a.w.min(b.w)
    };
    if (s[axis] - t[axis]).abs() <= (size * 0.15).min(12.) {
        s[axis] = (s[axis] + t[axis]) * 0.5;
        t[axis] = s[axis];
    }
    let mut run = orbital_span(s, t);
    if blocked(d, a, b, &run, Bounds::around) {
        // Reuse the clearance channels for orthogonal links, which also
        // account for captions and reserve separate lanes for return traffic.
        run = elbow(d, a, b, None, lane);
    } else {
        seat_diagonal(a, &mut run);
        run.reverse();
        seat_diagonal(b, &mut run);
        run.reverse();
    }
    clip(a, b, lane, reverse, run)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(run: &[Point]) {
        assert!(run.len() >= 2);
        for w in run.windows(2) {
            assert_ne!(w[0], w[1]);
            let dx = (w[0][0] - w[1][0]).abs();
            let dy = (w[0][1] - w[1][1]).abs();
            assert!(dx == 0. || dy == 0. || (dx - dy).abs() < 0.001, "{run:?}");
        }
    }

    #[test]
    fn preview_keeps_a_single_aligned_span_and_reverses_in_every_octant() {
        let a = [0., 0.];
        assert_eq!(orbital_span(a, a), [a]);
        for b in [[170., 0.], [0., 100.], [80., -80.]] {
            assert_eq!(orbital_span(a, b), [a, b]);
        }
        for x in [-214., -48., 48., 214.] {
            for y in [-262., -40., 40., 262.] {
                let b = [x, y];
                let mut span = orbital_span(a, b);
                check(&span);
                span.reverse();
                assert_eq!(orbital_span(b, a), span);
            }
        }
    }

    #[test]
    fn imported_anchors_and_waypoints_survive_a_move() {
        let mut d = Diagram::new("Trace");
        d.nodes = vec![
            Node::new(Kind::Worker, 0., 0.),
            Node::new(Kind::Worker, 500., 0.),
        ];
        let mut e = Link::new(d.nodes[0].id, d.nodes[1].id);
        e.trace.start = Some([1., 0.25]);
        e.trace.end = Some([0., 0.75]);
        e.trace.via = vec![[200., -23.5], [200., 23.5]];
        assert_eq!(orbital_path(&d, &e), path(&d, &e));
        d.nodes[0].y += 50.;
        d.nodes[1].y += 124.;
        let run = orbital_path(&d, &e);
        check(&run);
        assert_eq!(run[0], [64., 26.5]);
        assert_eq!(run.last(), Some(&[436., 147.5]));
        assert!(e.trace.via.iter().all(|q| run.contains(q)));
        e.route = Route::Orthogonal;
        assert!(
            orbital_path(&d, &e)
                .windows(2)
                .all(|w| w[0][0] == w[1][0] || w[0][1] == w[1][1])
        );
        e.trace = Default::default();
        e.route = Route::Curve;
        assert_eq!(orbital_path(&d, &e), path(&d, &e));
    }

    #[test]
    fn free_links_slide_nearby_contacts_into_line_and_keep_their_lanes() {
        let mut d = Diagram::new("Aligned");
        d.nodes = vec![
            Node::new(Kind::App, 0., 0.),
            Node::new(Kind::Decision, 415., 9.),
        ];
        let e = Link::new(d.nodes[0].id, d.nodes[1].id);
        let mut back = Link::new(e.to, e.from);
        d.links = vec![e.clone(), back.clone()];
        let forward = orbital_path(&d, &e);
        let mut returning = orbital_path(&d, &back);
        for run in [&forward, &returning] {
            check(run);
            assert_eq!(run.len(), 2);
            assert_eq!(run[0][1], run[1][1]);
        }
        assert_ne!(forward[0][1], returning[0][1]);
        back.reverse();
        returning.reverse();
        assert_eq!(orbital_path(&d, &back), returning);
        d.nodes[1].y = 120.;
        let bend = orbital_path(&d, &e);
        check(&bend);
        assert_eq!(bend.len(), 4);
        assert_eq!((bend[1][0] - bend[2][0]).abs(), 120.);
    }

    #[test]
    fn automatic_bridges_avoid_a_third_ship_and_its_tag() {
        let mut d = Diagram::new("Bypass");
        let source = Node::new(Kind::App, 0., 0.);
        for [x, y] in [[500., 0.], [0., -500.], [560., 410.], [-420., 120.]] {
            let target = Node::new(Kind::Database, x, y);
            let blocker = Node::new(Kind::Worker, x * 0.5, y * 0.5);
            d.nodes = vec![source.clone(), target.clone(), blocker.clone()];
            let mut edge = Link::new(source.id, target.id);
            let mut run = orbital_path(&d, &edge);
            check(&run);
            assert!(!ports::crosses(Bounds::around(&blocker), &run), "{run:?}");
            edge.reverse();
            run.reverse();
            assert_eq!(orbital_path(&d, &edge), run);
        }
    }

    #[test]
    fn pinned_bridges_keep_an_open_lane_past_a_blocker() {
        let mut d = Diagram::new("Ports");
        d.nodes = vec![
            Node::new(Kind::App, 0., 0.),
            Node::new(Kind::Worker, 500., 0.),
        ];
        let mut e = Link::new(d.nodes[0].id, d.nodes[1].id);
        e.from_port = Some(crate::Port::Right);
        e.to_port = Some(crate::Port::Left);
        assert_eq!(orbital_path(&d, &e), [[64., 0.], [436., 0.]]);
        d.nodes.push(Node::new(Kind::Worker, 250., 0.));
        for bend in [None, Some([250., 150.])] {
            e.bend = bend;
            let run = orbital_path(&d, &e);
            check(&run);
            assert_eq!(run[0], [64., 0.]);
            assert_eq!(run[1][1], 0.);
            assert!(run[1][0] > 64.);
            assert!(
                !ports::crosses(Bounds::around(&d.nodes[2]), &run),
                "{run:?}"
            );
            if let Some(b) = bend {
                assert!(run.contains(&b));
            }
        }
    }

    #[test]
    fn short_port_leads_make_room_in_narrow_passages() {
        let mut d = Diagram::new("Narrow");
        d.nodes = vec![
            Node::new(Kind::Server, 0., 0.),
            Node::new(Kind::Worker, -350., -180.),
            Node::new(Kind::Worker, -175., -90.),
        ];
        let mut e = Link::new(d.nodes[0].id, d.nodes[1].id);
        e.from_port = Some(crate::Port::Left);
        e.to_port = Some(crate::Port::Bottom);
        let run = orbital_path(&d, &e);
        check(&run);
        for n in &d.nodes {
            assert!(!ports::crosses(Bounds::hull(n, 0.), &run), "{run:?}");
        }
    }

    #[test]
    fn dragging_past_an_imported_waypoint_never_doubles_back_on_a_bridge() {
        let mut d = Diagram::new("Fold");
        d.nodes = vec![
            Node::new(Kind::Worker, 130., 165.),
            Node::new(Kind::Worker, 460., 215.),
        ];
        let mut edge = Link::new(d.nodes[0].id, d.nodes[1].id);
        edge.trace.start = Some([0.5, 1.]);
        edge.trace.end = Some([0., 0.5]);
        edge.trace.via = vec![[28., 215.], [300., 215.]];
        let mut run = orbital_path(&d, &edge);
        check(&run);
        assert!(!folds(&run));
        assert!(edge.trace.via.iter().all(|point| run.contains(point)));
        run.reverse();
        edge.reverse();
        assert_eq!(orbital_path(&d, &edge), run);
    }

    #[test]
    fn custom_contacts_stay_fixed_while_a_new_blocker_gets_a_bypass() {
        let mut d = Diagram::new("Tug");
        d.nodes = vec![
            Node::new(Kind::Worker, 0., 0.),
            Node::new(Kind::Worker, 600., 0.),
            Node::new(Kind::Server, 300., 0.),
        ];
        let mut edge = Link::new(d.nodes[0].id, d.nodes[1].id);
        edge.trace.start = Some([1., 0.25]);
        edge.trace.end = Some([0., 0.25]);
        let run = orbital_path(&d, &edge);
        check(&run);
        assert_eq!(run[0], [64., -23.5]);
        assert_eq!(run.last(), Some(&[536., -23.5]));
        assert!(!ports::crosses(Bounds::hull(&d.nodes[2], 0.), &run));
    }

    #[test]
    fn reciprocal_port_links_keep_distinct_lanes_even_after_a_detour() {
        use crate::Port;
        let mut d = Diagram::new("Parallel");
        let a = Node::new(Kind::Server, 0., 0.);
        let b = Node::new(Kind::Worker, -350., -120.);
        let mut e = Link::new(a.id, b.id);
        e.from_port = Some(Port::Left);
        e.to_port = Some(Port::Right);
        d.nodes = vec![a, b];
        d.links.push(e.clone());
        let mut back = e.clone();
        back.id = crate::Id::now_v7();
        back.reverse();
        for blocker in [false, true] {
            if blocker {
                d.nodes.push(Node::new(Kind::Worker, -175., -60.));
            }
            let preview = orbital_path(&d, &back);
            d.links.push(back.clone());
            let mut other = orbital_path(&d, &back);
            assert_eq!(other, preview);
            other.reverse();
            let run = orbital_path(&d, &e);
            assert_ne!(run, other);
            for p in [&run, &other] {
                check(p);
                assert!(!folds(p));
                assert!(
                    d.nodes
                        .iter()
                        .all(|n| !ports::crosses(Bounds::hull(n, 0.), p))
                );
            }
            d.links.pop();
        }
    }

    #[test]
    fn a_diagonal_reaches_the_hull_without_a_half_unit_terminal_jog() {
        let mut d = Diagram::new("Flush");
        d.nodes = vec![
            Node::new(Kind::Server, 0., 0.),
            Node::new(Kind::Worker, 175., 270.),
        ];
        let mut edge = Link::new(d.nodes[0].id, d.nodes[1].id);
        let mut run = orbital_path(&d, &edge);
        check(&run);
        assert_eq!(run.len(), 2);
        for (node, &point) in d.nodes.iter().zip(&run) {
            assert!((radius(node, point) - 1.).abs() < 0.001);
        }
        run.reverse();
        edge.reverse();
        assert_eq!(orbital_path(&d, &edge), run);
    }
}
