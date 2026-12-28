//! Explicit draw.io geometry and connections to sequence lifelines.
use super::{Kind, Link, Node, Point, curve, mix, radius};
use crate::Port;

fn anchor(node: &Node, [x, y]: Point) -> Point {
    [node.x + node.w * (x - 0.5), node.y + node.h * (y - 0.5)]
}

fn pin(node: &Node, fraction: Option<Point>, port: Option<Port>) -> Option<Point> {
    fraction
        .or_else(|| port.map(Port::fraction))
        .map(|f| anchor(node, f))
}

fn auto(node: &Node, toward: Point) -> Point {
    if node.kind == Kind::Lifeline {
        let top = node.y - node.h * 0.5;
        return [node.x, toward[1].clamp(top + node.h.min(68.), top + node.h)];
    }
    let r = radius(node, toward);
    if r < 0.001 {
        return anchor(node, [1., 0.5]);
    }
    mix([node.x, node.y], toward, 1. / r)
}

// Walk the outside of the node from one face to the other. Even two
// attachments to the same port have a visible return leg.
fn loop_path(n: &Node, a: Option<Point>, b: Option<Point>, edge: &Link, lane: f32) -> Vec<Point> {
    if n.kind == Kind::Lifeline {
        let start = a.unwrap_or_else(|| anchor(n, [0.5, 0.4]));
        let end = b.unwrap_or([n.x, start[1] + 28.]);
        let x = edge.bend.map_or(n.x + 82. + lane, |v| v[0]);
        return vec![start, [x, start[1]], [x, end[1]], end];
    }
    let a = a.unwrap_or_else(|| anchor(n, [1., 0.5]));
    let b = b.unwrap_or_else(|| anchor(n, [0.5, 0.]));
    let pad = edge
        .bend
        .map_or(38. + lane, |[x, y]| {
            ((x - n.x).abs() - 0.5 * n.w).max((y - n.y).abs() - 0.5 * n.h)
        })
        .max(16.);
    let project = |[x, y]: Point| {
        let left = n.x - n.w * 0.5;
        let top = n.y - n.h * 0.5;
        let right = left + n.w;
        let bottom = top + n.h;
        let side = [right - x, bottom - y, x - left, y - top]
            .into_iter()
            .enumerate()
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap()
            .0;
        (
            [
                [right + pad, y],
                [x, bottom + pad],
                [left - pad, y],
                [x, top - pad],
            ][side],
            side,
        )
    };
    let (p, face) = project(a);
    let (q, other) = project(b);
    let axis = face % 2;
    let mut points = vec![a, p];
    if face == other && p == q {
        let mut extra = p;
        extra[1 - axis] += 24.;
        points.push(extra);
        extra[axis] = (p[axis] + a[axis]) * 0.5;
        points.push(extra);
        extra[1 - axis] = a[1 - axis];
        points.push(extra);
    } else {
        if face != other {
            let mut corner = p;
            if axis == other % 2 {
                corner[1 - axis] = if axis == 0 {
                    n.y - n.h * 0.5 - pad
                } else {
                    n.x + n.w * 0.5 + pad
                };
                points.push(corner);
                corner[axis] = q[axis];
            } else {
                corner[1 - axis] = q[1 - axis];
            }
            points.push(corner);
        }
        points.push(q);
    }
    points.push(b);
    points
}

pub(super) fn route(a: &Node, b: &Node, edge: &Link, lane: f32) -> Option<Vec<Point>> {
    let t = &edge.trace;
    if t.start.is_none()
        && t.end.is_none()
        && t.via.is_empty()
        && a.id != b.id
        && a.kind != Kind::Lifeline
        && b.kind != Kind::Lifeline
    {
        return None;
    }
    let start = pin(a, t.start, edge.from_port);
    let end = pin(b, t.end, edge.to_port);
    if a.id == b.id && t.via.is_empty() {
        return Some(loop_path(a, start, end, edge, lane));
    }
    let first = t.via.first().copied().or(edge.bend);
    let last = t.via.last().copied().or(edge.bend);
    let p = start.unwrap_or_else(|| auto(a, first.or(end).unwrap_or([b.x, b.y + lane])));
    let q = end.unwrap_or_else(|| auto(b, last.unwrap_or(p)));
    let mut points = vec![p];
    if !t.via.is_empty() {
        points.extend_from_slice(&t.via);
    } else if edge.route == crate::Route::Curve {
        let through = edge.bend.unwrap_or_else(|| {
            let [x, y] = mix(p, q, 0.5);
            [x - (q[1] - p[1]) * 0.18, y + (q[0] - p[0]) * 0.18]
        });
        return Some(curve(p, through, q));
    } else if edge.route == crate::Route::Orthogonal {
        let [x, y] = edge.bend.unwrap_or_else(|| mix(p, q, 0.5));
        if (p[0] - q[0]).abs() >= (p[1] - q[1]).abs() {
            points.extend([[x, p[1]], [x, y], [x, q[1]]]);
        } else {
            points.extend([[p[0], y], [x, y], [q[0], y]]);
        }
    } else if let Some(bend) = edge.bend {
        points.push(bend);
    }
    points.push(q);
    points.dedup();
    Some(points)
}

#[cfg(test)]
mod tests {
    use crate::{Diagram, Kind, Link, Node, Port, geometry::path};

    #[test]
    fn exact_traces_follow_hulls_and_reverse_in_place() {
        let mut d = Diagram::new("Relay");
        d.nodes = vec![
            Node::new(Kind::Table, 0., 0.),
            Node::new(Kind::Table, 500., 144.),
        ];
        let mut e = Link::new(d.nodes[0].id, d.nodes[1].id);
        e.trace.start = Some([1., 0.25]);
        e.trace.end = Some([0., 0.75]);
        e.trace.via = vec![[201., -46.], [201., 190.]];
        let mut route = path(&d, &e);
        assert_eq!(
            route,
            [[130., -46.], [201., -46.], [201., 190.], [370., 190.]]
        );
        e.reverse();
        route.reverse();
        assert_eq!(path(&d, &e), route);
        d.nodes[0].h *= 2.;
        assert_eq!(path(&d, &e).last(), Some(&[130., -92.]));
    }

    #[test]
    fn loop_legs_clear_the_node_for_every_port_pair() {
        let mut d = Diagram::new("Retry");
        let n = Node::new(Kind::Server, 120., 45.);
        let mut e = Link::new(n.id, n.id);
        d.nodes.push(n.clone());
        for x in Port::ALL {
            for y in Port::ALL {
                e.from_port = Some(x);
                e.to_port = Some(y);
                let route = path(&d, &e);
                assert!(route.len() >= 4);
                for part in route.windows(2) {
                    let center = super::mix(part[0], part[1], 0.5);
                    assert!(super::radius(&n, center) > 1., "{x:?} {y:?} {route:?}");
                }
            }
        }
    }
}
