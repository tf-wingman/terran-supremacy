//! Orbit bridge rendering. Paths and dock points are projected screen positions.
use super::{along, docks, path_length, targeting::bloom};
use crate::art::{AMBER, DEEP, FG, line};
use bevy_egui::egui::*;
use station::{Arrows, Link};

const STEEL: Color32 = Color32::from_rgb(81, 100, 117);
const FOIL: Color32 = Color32::from_rgb(189, 202, 204);
const IRON: Color32 = Color32::from_rgb(27, 37, 49);
const DECK: Color32 = Color32::from_rgb(51, 62, 74);

/// The two sides of a right-angle bend meet at their exact miter. Limit
/// sharper turns so dragging a manual bend past a port cannot produce spikes.
fn section(a: Pos2, b: Pos2, c: Pos2) -> Vec2 {
    let prev = (b - a).normalized();
    let next = (c - b).normalized();
    let bisector = (prev + next).normalized();
    if bisector == Vec2::ZERO {
        return prev.rot90();
    }
    bisector.rot90() / bisector.dot(prev).max(bisector.dot(next)).max(0.7)
}

/// Stitch one transverse strip to its predecessor. Both levels of the
/// bridge use the same winding, projected normals and beveled corners.
fn strip(mesh: &mut Mesh, q: Pos2, normal: Vec2, s: f32, profile: &[(f32, Color32)]) {
    let columns = profile.len() as u32;
    for (j, &(x, color)) in profile.iter().enumerate() {
        let k = mesh.vertices.len() as u32;
        mesh.colored_vertex(q + normal * (x * s), color);
        if k >= columns && j != 0 {
            mesh.add_triangle(k - columns - 1, k - columns, k);
            mesh.add_triangle(k - columns - 1, k, k - 1);
        }
    }
}

/// Fade the lower girder in only after the overview. The outer transparent
/// bands cast a soft shadow onto any previously painted crossing below.
fn girder(route: &[Pos2], s: f32, drop: Vec2) -> Mesh {
    let shade = Color32::from_black_alpha(165);
    let lip = Color32::from_rgb(112, 133, 147);
    let web = Color32::from_rgb(22, 32, 45);
    let profile = [
        (-11., Color32::TRANSPARENT),
        (-6.6, shade),
        (-6.1, DEEP),
        (-5.55, lip),
        (-4.95, STEEL),
        (-4.65, web),
        (4.65, web),
        (4.95, STEEL),
        (5.55, lip),
        (6.1, DEEP),
        (6.6, shade),
        (11., Color32::TRANSPARENT),
    ];
    let mut mesh = Mesh::default();
    mesh.reserve_vertices((route.len() + 2) * profile.len());
    mesh.reserve_triangles((route.len() + 1) * (profile.len() - 1) * 2);
    let length = path_length(route);
    let taper = (9. * s).min(length * 0.45);
    let mut distance = 0.;
    let mut prev = Vec2::ZERO;
    for (i, &q) in route.iter().enumerate() {
        let a = route[i.saturating_sub(1)];
        let b = route[(i + 1).min(route.len() - 1)];
        let normal = section(a, q, b);
        // Use arc length so even a very short port lead-in can fold into
        // its socket without flipping the girder back over the next bend.
        let leg = q.distance(a);
        for join in [taper, length - taper] {
            if distance < join && join < distance + leg {
                let t = (join - distance) / leg;
                strip(
                    &mut mesh,
                    a.lerp(q, t) + drop,
                    prev + (normal - prev) * t,
                    s,
                    &profile,
                );
            }
        }
        distance += leg;
        let weight = (distance.min(length - distance) / taper).clamp(0., 1.);
        strip(&mut mesh, q + drop * weight, normal, s, &profile);
        prev = normal;
    }
    mesh
}

/// A short pair of diagonal struts under the collar, on its exposed face.
/// Keep sharp bends and edge-on portions of the deck clear.
fn struts(p: &Painter, path: &[Pos2], bays: usize, s: f32, drop: Vec2) {
    let step = 8. * s / path_length(path);
    for i in (1..bays).step_by(if bays > 5 { 2 } else { 1 }) {
        let t = i as f32 / bays as f32;
        let Some((q, dir)) = along(path, t) else {
            continue;
        };
        let side = dir.rot90();
        let depth = side.dot(drop);
        if depth.abs() < 2.4 * s || !p.clip_rect().expand(16. * s).contains(q) {
            continue;
        }
        let normal = side * depth.signum();
        let top = q + normal * (5.75 * s);
        let foot = |f| {
            let (point, tangent) = along(path, f)?;
            (tangent.dot(dir) > 0.98).then_some(point + normal * (5.35 * s + depth.abs()))
        };
        let [Some(left), Some(right)] = [t - step, t + step].map(foot) else {
            continue;
        };
        for base in [left, right] {
            line(p, top, base, DEEP, 2.45 * s);
            line(p, top, base, STEEL.lerp_to_gamma(FOIL, 0.34), 1.15 * s);
            p.circle_filled(base, 0.65 * s, FOIL);
        }
    }
}

/// Sweep a cross section along the route in one mesh. Light comes from
/// upper left, independent of which end of the road is the source.
fn viaduct(p: &Painter, route: &[Pos2], s: f32, tint: Color32, hot: bool) {
    for (drop, width, color) in [
        (3.4, 14., Color32::from_black_alpha(115)),
        (1.75, 11.7, Color32::from_rgb(36, 49, 66)),
    ] {
        let shadow = route
            .iter()
            .map(|q| *q + vec2(0.45, 1.) * (drop * s))
            .collect();
        p.add(Shape::line(shadow, Stroke::new(width * s, color)));
    }
    let mut mesh = Mesh::default();
    const COLUMNS: usize = 13;
    mesh.reserve_vertices(route.len() * COLUMNS);
    mesh.reserve_triangles((route.len() - 1) * (COLUMNS - 1) * 2);
    for (i, &q) in route.iter().enumerate() {
        let normal = section(
            route[i.saturating_sub(1)],
            q,
            route[(i + 1).min(route.len() - 1)],
        );
        let light = normal.dot(vec2(-0.54, -0.84)).clamp(-1., 1.);
        let glint = |side: f32| STEEL.lerp_to_gamma(FOIL, 0.55 + side * light * 0.45);
        let rail = tint.lerp_to_gamma(IRON, if hot { 0. } else { 0.73 });
        let profile: [(f32, Color32); COLUMNS] = [
            (-6.45, Color32::TRANSPARENT),
            (-5.95, IRON),
            (-4.95, glint(-1.)),
            (-3.95, rail),
            (-3.25, IRON),
            (-1.9, DECK),
            (0., IRON),
            (1.9, DECK),
            (3.25, IRON),
            (3.95, rail),
            (4.95, glint(1.)),
            (5.95, IRON),
            (6.45, Color32::TRANSPARENT),
        ];
        strip(&mut mesh, q, normal, s, &profile);
    }
    p.add(Shape::mesh(mesh));
}

/// A pair of raised braces seated on the guardrails. Leave the center
/// open for passing traffic, including at the heavier terminal piers.
fn collar(p: &Painter, q: Pos2, dir: Vec2, s: f32, terminal: bool, tint: Color32) {
    let x = dir * s;
    let y = x.rot90();
    let half = if terminal { 4.1 } else { 1.7 };
    line(p, q - y * 5., q + y * 5., DEEP.gamma_multiply(0.65), s);
    for sign in [-1., 1.] {
        let outer = q + y * (5.7 * sign);
        let a = outer - x * half;
        let b = outer + x * half;
        let drop = vec2(0.55, 1.15) * s;
        line(p, a + drop, b + drop, DEEP, 4.2 * s);
        line(p, a, b, STEEL, 3.6 * s);
        line(p, a - y * sign, b - y * sign, FOIL, 0.95 * s);
        if terminal {
            line(p, a + x, b - x, IRON, 1.75 * s);
            let lamp = outer + x * 1.4;
            line(p, lamp - x, lamp + x, AMBER, 1.2 * s);
        } else if s > 1.2 {
            // Expansion plates and lane stripes stay below one road width.
            line(p, a + x * 0.6, b - x * 0.6, IRON, 1.6 * s);
            p.circle_filled(outer, 0.65 * s, tint);
            let curb = q + y * (3.5 * sign);
            for offset in [-9., 9.] {
                let at = curb + x * offset;
                line(
                    p,
                    at - x * 2.2,
                    at + x * 2.2,
                    FOIL.gamma_multiply(0.58),
                    0.6 * s,
                );
            }
        }
        if s > 1.3 {
            // Two diagonal maintenance stripes wrap around each terminal.
            if terminal {
                for n in [0., 1.] {
                    let stripe = a + x * (1.1 + n * 1.45);
                    line(p, stripe - y * sign, stripe + x + y * sign, AMBER, 0.65 * s);
                }
            } else {
                line(p, a - x * 3. - y * sign, a + y * sign, STEEL, 1.2 * s);
                line(p, b + x * 3. - y * sign, b + y * sign, STEEL, 1.2 * s);
            }
        }
    }
}

pub(super) struct Traffic<'a> {
    pub time: f32,
    pub world: &'a [[f32; 2]],
    pub link: &'a Link,
}

struct Flight {
    t: f32,
    cargo: bool,
    reverse: bool,
}

impl Traffic<'_> {
    /// The clock advances in diagram units. Measuring the cached world route
    /// keeps camera transforms and pixel rounding out of the motion entirely.
    fn flights(&self, show_freight: bool) -> [Option<Flight>; 2] {
        if self.link.arrows == Arrows::None {
            return [None, None];
        }
        let length: f32 = self
            .world
            .windows(2)
            .map(|w| Pos2::from(w[0]).distance(w[1].into()))
            .sum();
        if length <= 0.001 {
            return [None, None];
        }
        // Stagger departures by persistent identity so deleting an unrelated
        // link never shifts every other vehicle on the map.
        let (hi, lo) = self.link.id.as_u64_pair();
        let seed = (hi ^ lo).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let phase = seed as f64 / u64::MAX as f64;
        let clock = |speed: f64, delay: f64| {
            (phase + delay + self.time as f64 * speed / length as f64).fract() as f32
        };
        let reverse = self.link.arrows == Arrows::Both;
        let freight = clock(36., 0.48);
        [
            Some(Flight {
                t: clock(48., 0.),
                cargo: false,
                reverse: false,
            }),
            (reverse || show_freight).then_some(Flight {
                t: if reverse { 1. - freight } else { freight },
                cargo: true,
                reverse,
            }),
        ]
    }
}

fn courier(p: &Painter, path: &[Pos2], flight: Flight, s: f32, tint: Color32) {
    let Flight { t, cargo, reverse } = flight;
    let Some((point, dir)) = along(path, t) else {
        return;
    };
    if !p.clip_rect().expand(17. * s).contains(point) {
        return;
    }
    let mut painter = p.clone();
    painter.multiply_opacity(t.min(1. - t) * 13.);
    let p = &painter;
    let heading = if reverse { -1. } else { 1. };
    let lane = if cargo { -2.1 } else { 2.1 };
    if s < 0.84 {
        let q = point + dir.rot90() * (lane * s * 0.7);
        line(p, q - dir * (4. * heading), q, FG, 1.8);
        return;
    }
    // Follow the wheelbase through a bend so the nose turns before the rear.
    let tangent = if path.len() > 2 {
        let step = (4. * s) / path_length(path);
        let aft = along(path, (t - step).max(0.));
        let fore = along(path, (t + step).min(1.));
        match (aft, fore) {
            (Some((a, _)), Some((b, _))) if a != b => (b - a).normalized(),
            _ => dir,
        }
    } else {
        dir
    };
    let q = point + tangent.rot90() * (lane * s);
    let x = tangent * (s * heading);
    let y = x.rot90();
    let nose = q + x * 5.7;
    let tail = q - x * if cargo { 9. } else { 4.4 };
    let drop = vec2(0.75, 1.25) * s;
    line(
        p,
        tail + drop,
        nose + drop,
        Color32::from_black_alpha(205),
        3.6 * s,
    );
    let rear = tail + x * 0.65;
    let body = [
        rear - y * 1.75,
        nose - x * 2.9 - y * 1.75,
        nose,
        nose - x * 2.9 + y * 1.75,
        rear + y * 1.75,
    ];
    p.add(Shape::convex_polygon(
        body.to_vec(),
        FOIL,
        Stroke::new(0.5 * s, DEEP),
    ));
    line(p, rear - y, nose - x * 2.8 - y, FG, 0.65 * s);
    line(p, nose - x * 4., nose - x * 2., IRON, 2.15 * s);
    if cargo {
        line(p, rear + x, q, IRON, 3.3 * s);
        line(
            p,
            rear + x,
            q - x * 0.5,
            AMBER.lerp_to_gamma(IRON, 0.16),
            2.35 * s,
        );
        line(p, rear + x * 4., rear + x * 4.6, IRON, 2.5 * s);
    } else if s > 1.2 {
        line(
            p,
            rear + x,
            rear + x * 2.,
            AMBER.lerp_to_gamma(IRON, 0.25),
            2.6 * s,
        );
    }
    line(p, nose - x * 1.3, nose, FG, 1.1 * s);
    bloom(p, tail, Vec2::splat(6. * s), tint.gamma_multiply(0.58));
    line(p, tail - x * 4.3, tail, tint, 1.3 * s);
    line(p, tail - x * 1.6, tail, FG, 1.85 * s);
}

/// Extend only the housing under the artwork. Editing, flow arrows and
/// traffic stay on the actual port-to-port path, even for pinned bends.
pub(super) fn orbit_link(
    p: &Painter,
    path: &[Pos2],
    docks: [Option<docks::Lead>; 2],
    tint: Color32,
    scale: f32,
    hot: bool,
    traffic: Option<Traffic<'_>>,
) {
    let route = docks::housing(path, docks);
    let s = scale * (0.65 + 0.35 * scale);
    let clip = p.clip_rect().expand(18. * s);
    if route.len() < 2 || !clip.intersects(Rect::from_points(&route)) {
        return;
    }
    let stroke = |width: f32, color| {
        p.add(Shape::line(route.clone(), Stroke::new(width * s, color)));
    };
    if hot {
        stroke(18., tint.gamma_multiply(0.28));
    }
    let length = path_length(path);
    if s < 0.84 {
        stroke(11., STEEL);
        stroke(8., IRON);
        stroke(if hot { 4. } else { 2.6 }, tint);
    } else {
        // Bound the number of detail passes even on long cross-map routes.
        let bays = (length / (52. * s)).round().clamp(1., 28.) as usize;
        let zoom = scale * scale;
        if zoom > 1.35 && length > 24. * s {
            let mut lower = p.clone();
            lower.multiply_opacity(((zoom - 1.35) / 0.35).min(1.));
            let drop = vec2(0.76, 1.) * (5. * s).clamp(6., 10.);
            lower.add(Shape::mesh(girder(&route, s, drop)));
            struts(&lower, path, bays, s, drop);
        }
        viaduct(p, &route, s, tint, hot);
        if length > 38. * s {
            for i in 0..=bays {
                if let Some((q, dir)) = along(path, i as f32 / bays as f32)
                    && clip.contains(q)
                {
                    collar(p, q, dir, s, i == 0 || i == bays, tint);
                }
            }
        }
        stroke(if hot { 1.9 } else { 1. }, tint);
    }
    let clearance = if s < 0.84 { 6. } else { 30. * s };
    if let Some(traffic) = traffic
        && length > clearance
    {
        let show_freight = s > 1.2 && length > 95. * s;
        for flight in traffic.flights(show_freight).into_iter().flatten() {
            courier(p, path, flight, s, tint);
        }
    }
}

pub(super) fn chevron(p: &Painter, tip: Pos2, dir: Vec2, size: f32, tint: Color32) {
    let tail = tip - dir * (8. * size);
    let side = dir.rot90() * (6.5 * size);
    let marks = [tail + side, tip, tail - side];
    p.add(Shape::line(marks.to_vec(), Stroke::new(5.5 * size, DEEP)));
    p.add(Shape::line(marks.to_vec(), Stroke::new(3. * size, tint)));
}

#[cfg(test)]
mod tests {
    use super::*;
    use station::Id;

    #[test]
    fn girder_tapers_into_both_sockets_even_on_subpixel_port_segments() {
        for dir in [Vec2::LEFT, Vec2::UP, vec2(-0.6, -0.8)] {
            let path = [0., 0.03, 160., 319.96, 320.].map(|t| Pos2::ZERO + dir * t);
            let drop = vec2(7.6, 10.);
            let mesh = girder(&path, 2., drop);
            assert!(mesh.is_valid());
            let rows: Vec<_> = mesh
                .vertices
                .as_chunks::<12>()
                .0
                .iter()
                .map(|v| {
                    assert_eq!(v[0].color, Color32::TRANSPARENT);
                    assert_eq!(v[11].color, Color32::TRANSPARENT);
                    v[0].pos.lerp(v[11].pos, 0.5)
                })
                .collect();
            assert!(rows[0].distance(path[0]) < 0.001);
            assert!(rows[rows.len() - 1].distance(path[4]) < 0.001);
            assert!(rows[3].distance(path[2] + drop) < 0.001);
            assert!(rows.windows(2).all(|ab| (ab[1] - ab[0]).dot(dir) > 0.));
        }
    }

    #[test]
    fn traffic_uses_route_distance_identity_and_arrow_direction() {
        let mut link = Link::new(Id::from_u128(1), Id::from_u128(2));
        link.id = Id::nil();
        let trip = |link: &Link, time, detailed| {
            Traffic {
                time,
                link,
                world: &[[0., 0.], [120., 0.], [120., 120.]],
            }
            .flights(detailed)
        };
        let [Some(out), None] = trip(&link, 1., false) else {
            panic!()
        };
        assert_eq!(out.t, 48. / 240.);
        let [Some(close), Some(truck)] = trip(&link, 1., true) else {
            panic!()
        };
        assert_eq!(out.t, close.t);
        assert!(!close.reverse && !truck.reverse);
        let [Some(long), _] = Traffic {
            time: 1.,
            link: &link,
            world: &[[0., 0.], [480., 0.]],
        }
        .flights(false) else {
            panic!()
        };
        assert_eq!(out.t, 2. * long.t);

        link.arrows = Arrows::Both;
        let [Some(a), Some(b)] = trip(&link, 1., false) else {
            panic!()
        };
        let [Some(c), Some(d)] = trip(&link, 2., false) else {
            panic!()
        };
        assert!(a.t < c.t && b.t > d.t && !a.reverse && b.reverse);
        link.id = Id::from_u128(3);
        assert_ne!(trip(&link, 1., false)[0].as_ref().unwrap().t, a.t);
        link.arrows = Arrows::None;
        assert!(trip(&link, 1., true).iter().all(Option::is_none));
    }

    #[test]
    fn miter_joins_square_turns_and_bounds_hairpins_and_duplicate_ports() {
        let a = pos2(-10., 0.);
        let b = Pos2::ZERO;
        let c = pos2(0., 10.);
        let corner = section(a, b, c);
        assert!((corner.abs() - Vec2::splat(1.)).length() < 0.001);
        assert_eq!(corner.x, -corner.y);
        assert_eq!(section(a, a, b), Vec2::RIGHT.rot90());
        for end in [a, a + vec2(0., 0.001), b, c] {
            let miter = section(a, b, end);
            assert!(miter.is_finite() && miter.length() < 1.43);
        }
    }

    #[test]
    fn ships_are_optional_overlays_on_a_static_bridge_at_each_zoom() {
        let ctx = Context::default();
        let mut link = Link::new(Id::from_u128(1), Id::from_u128(2));
        link.id = Id::from_u128(123);
        let render = |scale, time: Option<f32>, y| {
            let area = Rect::from_min_size(Pos2::ZERO, vec2(600., 300.));
            let out = ctx.run(
                RawInput {
                    screen_rect: Some(area),
                    ..Default::default()
                },
                |ctx| {
                    let start = pos2(40., y);
                    let next = pos2(290., y);
                    let dock = docks::Lead::trace(pos2(0., y), start, next, |_| Some(pos2(10., y)));
                    orbit_link(
                        &ctx.debug_painter().with_clip_rect(area),
                        &[start, next, pos2(450., y + 95.)],
                        [dock, None],
                        AMBER,
                        scale,
                        false,
                        time.map(|time| Traffic {
                            time,
                            world: &[[40., 0.], [290., 0.], [450., 95.]],
                            link: &link,
                        }),
                    );
                },
            );
            out.shapes
                .into_iter()
                .map(|shape| shape.shape)
                .collect::<Vec<_>>()
        };
        for scale in [0.4, 1., 1.65] {
            let deck = render(scale, None, 95.);
            assert!(!deck.is_empty());
            let moving = render(scale, Some(0.2), 95.);
            assert!(moving.starts_with(&deck) && moving.len() > deck.len());
            assert_ne!(moving, render(scale, Some(0.4), 95.));
            assert!(render(scale, Some(0.4), 350.).is_empty());
        }
    }
}
