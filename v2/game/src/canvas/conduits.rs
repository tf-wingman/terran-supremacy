//! Orbit bridge rendering. Paths and dock points are projected screen positions.
use super::{along, path_length, targeting::bloom};
use crate::art::{AMBER, DEEP, FG, line};
use bevy_egui::egui::*;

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
        let columns = COLUMNS as u32;
        for (j, (x, color)) in profile.into_iter().enumerate() {
            let k = mesh.vertices.len() as u32;
            mesh.colored_vertex(q + normal * (x * s), color);
            if i != 0 && j != 0 {
                mesh.add_triangle(k - columns - 1, k - columns, k);
                mesh.add_triangle(k - columns - 1, k, k - 1);
            }
        }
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

fn courier(p: &Painter, path: &[Pos2], t: f32, s: f32, tint: Color32, cargo: bool) {
    let Some((point, dir)) = along(path, t) else {
        return;
    };
    if !p.clip_rect().expand(17. * s).contains(point) {
        return;
    }
    let mut painter = p.clone();
    painter.multiply_opacity(t.min(1. - t) * 13.);
    let p = &painter;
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
    let x = tangent * s;
    let y = x.rot90();
    let q = point + y * if cargo { -2.1 } else { 2.1 };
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
    docks: [Option<Pos2>; 2],
    tint: Color32,
    scale: f32,
    hot: bool,
    pulse: Option<f32>,
) {
    let mut route = Vec::with_capacity(path.len() + 2);
    route.extend(docks[0]);
    route.extend_from_slice(path);
    route.extend(docks[1]);
    route.dedup();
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
    if s < 0.84 {
        stroke(11., STEEL);
        stroke(8., IRON);
        stroke(if hot { 4. } else { 2.6 }, tint);
        if let Some(t) = pulse
            && let Some((q, dir)) = along(path, t)
        {
            line(p, q - dir * 4., q, FG, 1.8);
        }
        return;
    }
    viaduct(p, &route, s, tint, hot);
    let length = path_length(path);
    if length > 38. * s {
        // Bound the number of detail passes even on long cross-map routes.
        let bays = (length / (52. * s)).round().clamp(1., 28.) as usize;
        for i in 0..=bays {
            let site = if i == bays {
                path.windows(2)
                    .rfind(|w| w[0] != w[1])
                    .map(|w| (w[1], (w[1] - w[0]).normalized()))
            } else {
                along(path, i as f32 / bays as f32)
            };
            if let Some((q, dir)) = site
                && clip.contains(q)
            {
                collar(p, q, dir, s, i == 0 || i == bays, tint);
            }
        }
    }
    stroke(if hot { 1.9 } else { 1. }, tint);
    if let Some(t) = pulse
        && length > 30. * s
    {
        courier(p, path, t, s, tint, false);
        if s > 1.2 && length > 95. * s {
            courier(p, path, (t + 0.48).fract(), s, tint, true);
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
        let render = |scale, pulse, y| {
            let area = Rect::from_min_size(Pos2::ZERO, vec2(600., 300.));
            let out = ctx.run(
                RawInput {
                    screen_rect: Some(area),
                    ..Default::default()
                },
                |ctx| {
                    orbit_link(
                        &ctx.debug_painter().with_clip_rect(area),
                        &[pos2(40., y), pos2(290., y), pos2(450., y + 95.)],
                        [Some(pos2(10., y)), None],
                        AMBER,
                        scale,
                        false,
                        pulse,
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
