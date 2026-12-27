//! In orbit, straight links use the eight compass headings. The conventional
//! path and saved coordinates remain independent of this projection.
use super::path;
use crate::{Diagram, Link, Route};

type Point = [f32; 2];

/// An open bridge preview or one span between two fixed waypoints.
pub fn orbital_span(start: Point, end: Point) -> Vec<Point> {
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
    let guide = path(diagram, edge);
    if edge.route == Route::Curve || guide.len() < 2 {
        return guide;
    }
    let mut points = vec![guide[0]];
    for pair in guide.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        if a[0] != b[0] && a[1] != b[1] {
            if edge.route == Route::Orthogonal {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Kind, Node};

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
}
