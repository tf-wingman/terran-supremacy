//! Ported links leave and enter on the chosen surface normals. The short
//! straight sections remain independent of the route between them.
use super::{Bounds, Diagram, Link, Node, Point, Route, curve, mix};
use crate::Port;

fn delta(a: Point, b: Point) -> Point {
    [b[0] - a[0], b[1] - a[1]]
}

fn length([x, y]: Point) -> f32 {
    x.hypot(y)
}

fn facing(node: &Node, toward: Point) -> Port {
    let x = (toward[0] - node.x) / node.w;
    let y = (toward[1] - node.y) / node.h;
    if x.abs() >= y.abs() {
        if x < 0. { Port::Left } else { Port::Right }
    } else if y < 0. {
        Port::Top
    } else {
        Port::Bottom
    }
}

fn normal(port: Port) -> (usize, f32) {
    match port {
        Port::Left => (0, -1.),
        Port::Top => (1, -1.),
        Port::Right => (0, 1.),
        Port::Bottom => (1, 1.),
    }
}

fn dock(node: &Node, port: Port, other: &Node, tight: bool) -> [Point; 2] {
    let (axis, sign) = normal(port);
    let mut anchor = [node.x, node.y];
    anchor[axis] += sign * [node.w, node.h][axis] * 0.5;
    let mut lead = if tight {
        8.
    } else if port == Port::Bottom {
        72.
    } else {
        30.
    };
    let center = [other.x, other.y];
    let half = [other.w * 0.5, other.h * 0.5];
    if (anchor[1 - axis] - center[1 - axis]).abs() <= half[1 - axis] {
        let distance = (center[axis] - anchor[axis]) * sign;
        let gap = distance - half[axis];
        if gap > 0. {
            // Leave room for the opposing port when the nodes are close.
            lead = f32::min(lead, gap * 0.4);
        } else if distance + half[axis] > 0. {
            // A buried port must reach outside both overlapping shapes.
            lead += distance + half[axis];
        }
    }
    let mut exit = anchor;
    exit[axis] += sign * lead;
    // At the edges of a large diagram the gap can be one representable
    // coordinate wide. Keep a real first segment even after rounding.
    if exit == anchor {
        exit[axis] = if sign > 0. {
            anchor[axis].next_up()
        } else {
            anchor[axis].next_down()
        };
    }
    [anchor, exit]
}

// The box axes reject most segments. For a diagonal, test the segment's
// normal too so a line just outside a corner remains unobstructed.
pub(super) fn crosses(b: Bounds, run: &[Point]) -> bool {
    run.windows(2).any(|w| {
        if !b.crosses(w) {
            return false;
        }
        let [dx, dy] = delta(w[0], w[1]);
        let distance =
            (b.left + b.right - 2. * w[0][0]) * dy - (b.top + b.bottom - 2. * w[0][1]) * dx;
        distance.abs() < (b.right - b.left) * dy.abs() + (b.bottom - b.top) * dx.abs()
    })
}

fn retraces(a: Point, b: Point, c: Point) -> bool {
    let [x, y] = delta(a, b);
    let [u, v] = delta(b, c);
    x * u + y * v < 0. && (x * v - y * u).abs() < 0.01
}

/// A bounded set of routing channels keeps interactive dragging predictable.
/// Try a direct leg, the two elbows, then the inner and exterior channels.
pub(super) fn leg(
    [prev, a]: [Point; 2],
    [next, b]: [Point; 2],
    obstacles: &[Bounds],
    straight: bool,
    lane: f32,
) -> Vec<Point> {
    if a == b {
        if !retraces(prev, a, next) {
            return vec![a];
        }
        // Collinear, overlapping sides can have a common exit. Keep a
        // short loop outside the hull instead of retracing the lead.
        let [dx, dy] = delta(prev, a);
        let k = 32. / dx.hypot(dy);
        let [x, y] = [dx * k, dy * k];
        return vec![
            a,
            [a[0] + y, a[1] - x],
            [a[0] + x + y, a[1] + y - x],
            [a[0] + x, a[1] + y],
            b,
        ];
    }
    let aligned = a[0] == b[0] || a[1] == b[1];
    if (straight || aligned)
        && !retraces(prev, a, b)
        && !retraces(a, b, next)
        && !obstacles.iter().any(|&r| crosses(r, &[a, b]))
    {
        return vec![a, b];
    }
    let mut span = obstacles[0];
    span.include(obstacles[1]);
    for &r in &obstacles[2..] {
        if r.crosses(&[a, b]) {
            span.include(r);
        }
    }
    let mut best = Vec::new();
    let mut cost = (true, usize::MAX, usize::MAX, f32::INFINITY);
    let mut consider = |mut run: Vec<Point>| {
        run.dedup();
        if run.len() < 2 {
            return;
        }
        let distance: f32 = run.windows(2).map(|w| length(delta(w[0], w[1]))).sum();
        let backtracks = retraces(prev, a, run[1])
            || retraces(run[run.len() - 2], b, next)
            || run.windows(3).any(|w| retraces(w[0], w[1], w[2]));
        let hits = |rects: &[Bounds]| rects.iter().filter(|&&r| crosses(r, &run)).count();
        // Respect the chosen sides first, then skirt unrelated obstructions.
        let score = (
            backtracks,
            hits(&obstacles[..2]),
            hits(&obstacles[2..]),
            distance + 12. * run.len() as f32,
        );
        if score < cost {
            cost = score;
            best = run;
        }
    };
    let [x, y] = mix(a, b, 0.5);
    let pad = (12. + lane * 0.5).max(2.);
    let xs = [x, span.left - pad, span.right + pad];
    let ys = [y, span.top - pad, span.bottom + pad];
    // A straight line to a distant side can clip a single padded corner.
    // Keep the free diagonal on each side of that corner when possible.
    if straight {
        for r in &obstacles[..2] {
            for x in [r.left, r.right] {
                for y in [r.top, r.bottom] {
                    consider(vec![a, [x, y], b]);
                }
            }
        }
    }
    consider(vec![a, [a[0], b[1]], b]);
    consider(vec![a, [b[0], a[1]], b]);
    for x in xs {
        consider(vec![a, [x, a[1]], [x, b[1]], b]);
    }
    for y in ys {
        consider(vec![a, [a[0], y], [b[0], y], b]);
    }
    for x in xs {
        for y in ys {
            consider(vec![a, [x, a[1]], [x, y], [b[0], y], b]);
            consider(vec![a, [a[0], y], [x, y], [x, b[1]], b]);
        }
    }
    best
}

/// Round sharp transitions where a curve joins the leads or has to follow an
/// exterior channel. Keep enough of each straight approach for its arrow.
fn rounded(points: &[Point], bend: Option<Point>) -> Vec<Point> {
    let mut result = vec![points[0]];
    for (i, w) in points.windows(3).enumerate() {
        let [a, b, c] = [w[0], w[1], w[2]];
        let first = delta(a, b);
        let last = delta(b, c);
        let (l, r) = (length(first), length(last));
        let dot = first[0] * last[0] + first[1] * last[1];
        if Some(b) == bend || dot > 0.96 * l * r || l.min(r) < 1. {
            result.push(b);
            continue;
        }
        let trim = |len: f32, lead: bool| (len * 0.45).min(if lead { 12. } else { 32. }) / len;
        let p = mix(b, a, trim(l, i == 0));
        let q = mix(b, c, trim(r, i + 3 == points.len()));
        for j in 0..=8 {
            let t = j as f32 / 8.;
            result.push(mix(mix(p, b, t), mix(b, q, t), t));
        }
    }
    result.push(points[points.len() - 1]);
    result.dedup();
    result
}

// Offset the longest clear run. When both ports face the same way,
// the midpoint between the two exits can lie inside a hull.
fn parallel_bend(guide: &[Point], obstacles: &[Bounds], lane: f32) -> Option<Point> {
    let mut best = None;
    let mut score = 0.;
    for w in guide.windows(2) {
        let [x, y] = delta(w[0], w[1]);
        let len = x.hypot(y);
        let [mx, my] = mix(w[0], w[1], 0.5);
        for scale in [1., 0.5, 0.25] {
            if len * scale <= score {
                break;
            }
            let amount = lane * scale / len;
            let candidate = [mx - y * amount, my + x * amount];
            if !obstacles
                .iter()
                .any(|&r| crosses(r, &[w[0], candidate, w[1]]))
            {
                best = Some(candidate);
                score = len * scale;
            }
        }
    }
    best
}

/// The last two passes are orbital fallbacks for pinned spans. A narrowing
/// between ships can fit the bridge even when there is no room for a caption.
pub(super) enum Mode {
    Original,
    Detour,
    Tight,
}

pub(super) fn route(
    d: &Diagram,
    link: &Link,
    a: &Node,
    b: &Node,
    lane: f32,
    mode: Mode,
) -> Vec<Point> {
    let style = match mode {
        Mode::Original => link.route,
        _ => Route::Orthogonal,
    };
    let tight = matches!(mode, Mode::Tight);
    let bounds = |n: &Node| {
        if tight {
            Bounds::hull(n, 4.)
        } else {
            Bounds::around(n)
        }
    };
    let (pa, pb) = if a.id == link.from {
        (link.from_port, link.to_port)
    } else {
        (link.to_port, link.from_port)
    };
    let pa = pa.unwrap_or_else(|| facing(a, link.bend.unwrap_or([b.x, b.y])));
    let pb = pb.unwrap_or_else(|| facing(b, link.bend.unwrap_or([a.x, a.y])));
    let start = dock(a, pa, b, tight);
    let end = dock(b, pb, a, tight);
    let mut obstacles = vec![bounds(a), bounds(b)];
    if style == Route::Orthogonal {
        obstacles.extend(
            d.nodes
                .iter()
                .filter(|n| n.id != a.id && n.id != b.id && super::obstacle(n))
                .map(bounds),
        );
    }
    let [s, t] = [start[1], end[1]];
    // Same-facing ports can usually share one straight exterior channel.
    // Place both lanes outwards so an offset never folds back into a lead.
    if pa == pb && style == Route::Orthogonal && link.bend.is_none() {
        let (axis, sign) = normal(pa);
        let spacing = lane.abs() + if lane > 0. { 15. } else { 0. };
        let outer = (s[axis] * sign).max(t[axis] * sign) + spacing;
        let [mut u, mut v] = [s, t];
        u[axis] = outer * sign;
        v[axis] = outer * sign;
        if u != v && !obstacles.iter().any(|r| r.crosses(&[s, u, v, t])) {
            return vec![start[0], u, v, end[0]];
        }
    }
    let mid = mix(s, t, 0.5);
    let [dx, dy] = delta(s, t);
    let distance = dx.hypot(dy).max(0.001);
    let offset = |amount| {
        [
            mid[0] - amount * dy / distance,
            mid[1] + amount * dx / distance,
        ]
    };
    let mut points = vec![start[0]];
    if style == Route::Curve && s != t {
        // A pair of top ports needs the opposite bow from two bottom ports.
        let bow = (distance * 0.18).clamp(20., 90.);
        for side in [bow, -bow] {
            let bend = link.bend.unwrap_or_else(|| offset(lane + side));
            let arc = curve(s, bend, t);
            if !obstacles.iter().any(|&r| crosses(r, &arc))
                && !arc.windows(3).any(|w| retraces(w[0], w[1], w[2]))
                && !retraces(start[0], s, arc[1])
                && !retraces(arc[arc.len() - 2], t, end[0])
            {
                points.extend(arc);
                break;
            }
            if link.bend.is_some() {
                break;
            }
        }
    }
    if points.len() == 1 {
        let straight = style != Route::Orthogonal;
        let through = if link.bend.is_none() && lane != 0. {
            let guide = leg(start, end, &obstacles, straight, 0.);
            parallel_bend(&guide, &obstacles, lane)
        } else {
            link.bend
        };
        if let Some(p) = through {
            points.extend(leg(start, [p, p], &obstacles, straight, lane));
            let prev = points[points.len() - 2];
            points.extend(leg([prev, p], end, &obstacles, straight, lane));
        } else {
            points.extend(leg(start, end, &obstacles, straight, lane));
        }
    }
    points.push(end[0]);
    points.dedup();
    if style == Route::Curve {
        rounded(&points, link.bend)
    } else {
        points
    }
}
