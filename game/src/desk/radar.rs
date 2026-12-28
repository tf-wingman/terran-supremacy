//! North-up overview. The chart's projection depends only on the drawing,
//! so the destination under the pointer stays put as the camera moves.
use super::*;
use station::fleet::{Phase, Run};
use std::collections::{HashMap, HashSet};

const AXES: [Vec2; 4] = [Vec2::UP, Vec2::RIGHT, Vec2::DOWN, Vec2::LEFT];
const ICE: C = C::from_rgb(155, 228, 255);

struct Chart {
    center: Pos2,
    radius: f32,
    origin: Pos2,
    scale: f32,
}

fn span(v: Vec2) -> f32 {
    v.x.abs() + v.y.abs()
}

impl Chart {
    fn rails(view: &View, d: &station::Diagram) -> Vec<Vec<Pos2>> {
        view.with_world_paths(d, |paths| {
            d.links
                .iter()
                .zip(paths)
                .map(|(e, run)| charts::route(d, e, run, view.flat))
                .collect()
        })
    }

    fn new(r: Rect, diagram: &station::Diagram, paths: &[Vec<Pos2>]) -> Self {
        let radius = r.size().min_elem() * 0.5;
        // Bounds in the diamond's two diagonal axes give long chains and
        // asymmetric graphs all the available room without rotating them.
        let mut bounds = Rect::NOTHING;
        for q in diagram
            .nodes
            .iter()
            .map(charts::contact)
            .chain(
                diagram
                    .nodes
                    .iter()
                    .filter(|n| n.kind == Kind::Lifeline)
                    .map(|n| pos2(n.x, n.y + n.h * 0.5)),
            )
            .chain(paths.iter().flatten().copied())
        {
            bounds.extend_with(pos2(q.x + q.y, q.x - q.y));
        }
        let mid = if diagram.nodes.is_empty() {
            Pos2::ZERO
        } else {
            bounds.center()
        };
        Self {
            center: r.center(),
            radius,
            origin: pos2(mid.x + mid.y, mid.x - mid.y) * 0.5,
            scale: radius * 1.52 / bounds.size().max_elem().max(830.),
        }
    }

    fn project(&self, q: Pos2) -> Pos2 {
        self.center + (q - self.origin) * self.scale
    }

    fn target(&self, q: Pos2) -> Option<Pos2> {
        let delta = q - self.center;
        (span(delta) <= self.radius).then(|| self.origin + delta / self.scale)
    }

    fn viewport(&self, p: &Painter, view: &View, hover: bool) {
        let c = self.center;
        let limit = self.radius * 0.9;
        let area = Rect::from_center_size(
            self.project(view.center),
            view.area.size() * (self.scale / view.scale),
        );
        let shade = BLUE.gamma_multiply(if hover { 0.12 } else { 0.055 });
        diamond(&p.with_clip_rect(area), c, limit, shade, Stroke::NONE);
        // Clip each true edge, keeping the side open where it exits the scope.
        let stroke = ICE.gamma_multiply(if hover { 0.95 } else { 0.58 });
        for axis in AXES {
            let along = axis.rot90();
            let half = area.size() * 0.5;
            let edge = area.center() + half * axis;
            let width = limit - (edge - c).dot(axis).abs();
            let offset = (edge - c).dot(along);
            let extent = half.dot(along).abs();
            let lo = (offset - extent).max(-width);
            let hi = (offset + extent).min(width);
            if hi > lo {
                let anchor = edge - along * offset;
                line(p, anchor + along * lo, anchor + along * hi, stroke, 1.);
                for end in [-extent, extent] {
                    let corner = edge + along * end;
                    if span(corner - c) <= limit {
                        line(p, corner, corner - along * end.clamp(-5., 5.), FG, 1.4);
                    }
                }
            }
        }
    }
}

fn diamond(p: &Painter, c: Pos2, radius: f32, fill: C, stroke: Stroke) {
    p.add(Shape::convex_polygon(
        AXES.map(|a| c + a * radius).to_vec(),
        fill,
        stroke,
    ));
}

fn light(p: &Painter, c: Pos2, radius: f32, tint: C) {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(c, tint);
    for (i, axis) in AXES.iter().enumerate() {
        mesh.colored_vertex(c + *axis * radius, C::TRANSPARENT);
        mesh.add_triangle(0, i as u32 + 1, (i as u32 + 1) % 4 + 1);
    }
    p.add(Shape::mesh(mesh));
}

fn scope(p: &Painter, chart: &Chart, hover: bool, time: Option<f32>) {
    let c = chart.center;
    let r = chart.radius;
    let glass = r * 0.91;
    diamond(
        p,
        c,
        r,
        C::from_rgba_unmultiplied(5, 18, 34, 236),
        Stroke::new(
            1.0_f32,
            if hover {
                ICE
            } else {
                C::from_rgb(74, 111, 138)
            },
        ),
    );
    light(p, c, glass, BLUE.gamma_multiply(0.09));
    for axis in AXES {
        let next = axis.rot90();
        let tint = if axis.y + next.y < 0. { ICE } else { BLUE };
        let from = c + axis * r;
        let edge = (next - axis) * r;
        let bevel = [from, from + edge, c + next * glass, c + axis * glass];
        p.add(Shape::convex_polygon(
            bevel.to_vec(),
            tint.gamma_multiply(if axis.y + next.y < 0. { 0.17 } else { 0.095 }),
            Stroke::NONE,
        ));
        for inset in [0., 0.86] {
            line(
                p,
                from + edge * inset,
                from + edge * (inset + 0.14),
                tint,
                1.5,
            );
        }
        let center = c + axis * glass;
        line(p, center, c + next * glass, BLUE.gamma_multiply(0.35), 0.9);
        for i in 1..4 {
            let d = i as f32 / 7.;
            line(
                p,
                center.lerp(c + next * glass, d),
                (c - next * glass).lerp(c - axis * glass, d),
                BLUE.gamma_multiply(0.12),
                0.8,
            );
            let tick = from + edge * (0.21 + i as f32 * 0.035);
            line(
                p,
                tick,
                tick - (next + axis) * 2.,
                ICE.gamma_multiply(0.55),
                1.,
            );
        }
        let tip = c + axis * (r * 0.96);
        let len = r * 0.065;
        let lamp = if axis == Vec2::RIGHT {
            light(p, tip, len * 1.8, AMBER.gamma_multiply(0.35));
            AMBER
        } else {
            ICE.gamma_multiply(0.68)
        };
        for side in [next, -next] {
            line(p, tip, tip + (side - axis) * len, lamp, 1.6);
        }
    }
    for i in 1..84 {
        let (x, y) = (
            (i as f32 * 0.618034).fract() - 0.5,
            (i as f32 * 0.414214).fract() - 0.5,
        );
        let q = c + vec2(x + y, y - x) * glass * 0.97;
        p.circle_filled(
            q,
            if i % 11 == 0 { 1. } else { 0.65 },
            ICE.gamma_multiply(0.38),
        );
    }
    if let Some(t) = time {
        let ray = |angle| {
            let dir = Vec2::angled(angle);
            c + dir * (glass / span(dir))
        };
        let angle = t * 0.54;
        for i in 0..8 {
            let a = angle - i as f32 * 0.065;
            p.add(Shape::convex_polygon(
                vec![c, ray(a), ray(a - 0.065)],
                BLUE.gamma_multiply((8 - i) as f32 * 0.009),
                Stroke::NONE,
            ));
        }
        line(p, c, ray(angle), BLUE.gamma_multiply(0.24), 1.);
    }
}

fn contact(p: &Painter, q: Pos2, kind: Kind, s: f32, selected: bool) {
    let tint = if selected { AMBER } else { ICE };
    light(p, q, s * 3.4, tint.gamma_multiply(0.45));
    let glow = Stroke::new(1.4_f32, tint);
    match kind {
        Kind::Cloud | Kind::Ellipse => {
            p.circle(q, s, DEEP, glow);
            p.circle_filled(q, s * 0.32, tint);
        }
        Kind::User | Kind::Worker => {
            p.add(Shape::convex_polygon(
                vec![
                    q + vec2(1.35, 0.) * s,
                    q - Vec2::splat(s),
                    q + vec2(-1., 1.) * s,
                ],
                tint,
                Stroke::NONE,
            ));
        }
        Kind::App | Kind::Server | Kind::Rectangle => {
            p.rect_filled(Rect::from_center_size(q, vec2(2., 1.55) * s), 1., tint);
            line(
                p,
                q - vec2(s * 0.6, 0.),
                q + vec2(s * 0.6, 0.),
                DEEP,
                s * 0.35,
            );
        }
        Kind::Database | Kind::Cache => {
            for i in [-0.7, 0., 0.7] {
                let a = q + vec2(0., i * s);
                line(p, a - vec2(s, 0.), a + vec2(s, 0.), tint, s * 0.46);
            }
        }
        _ => diamond(p, q, s * 1.22, tint, Stroke::NONE),
    }
    if selected {
        diamond(p, q, s * 2.1, C::TRANSPARENT, Stroke::new(1.15_f32, AMBER));
    }
}

pub fn radar(
    ui: &mut Ui,
    r: Rect,
    view: &mut View,
    d: &station::Diagram,
    selection: &[KeyId],
    runs: &[Run],
    t: f32,
) -> bool {
    if !r.is_positive() || !view.area.is_positive() {
        return false;
    }
    let paths = Chart::rails(view, d);
    let chart = Chart::new(r, d, &paths);
    // egui arbitrates pointer capture with the underlying canvas. Cover the
    // diamond with slim strips so the four open corners belong to that canvas.
    let id = ui.make_persistent_id("radar");
    let strip = |i: i32| {
        let f = i as f32 / 16.;
        let size = vec2(f, 1.0625 - f) * (2. * chart.radius);
        ui.interact(
            Rect::from_center_size(chart.center, size),
            id.with(i),
            Sense::click_and_drag() - Sense::focusable_noninteractive(),
        )
    };
    let response = (2..=16).fold(strip(1), |combined, i| combined | strip(i));
    let target = response
        .interact_pointer_pos()
        .and_then(|q| chart.target(q));
    let hover = response.hovered()
        && ui.input(|i| {
            i.pointer
                .hover_pos()
                .and_then(|q| chart.target(q))
                .is_some()
        });
    let drag = response.dragged_by(PointerButton::Primary)
        && ui.input(|i| {
            i.pointer
                .press_origin()
                .and_then(|q| chart.target(q))
                .is_some()
        });
    let click = response.clicked_by(PointerButton::Primary);
    if (click || drag)
        && let Some(destination) = target
    {
        view.center = destination;
        ui.ctx().request_repaint();
    }
    if hover || drag {
        ui.ctx().set_cursor_icon(if drag {
            CursorIcon::Grabbing
        } else {
            CursorIcon::Crosshair
        });
    }
    let p = ui.painter();
    scope(p, &chart, hover || drag, view.motion.then_some(t));
    chart.viewport(p, view, hover || drag);
    let selected: HashSet<_> = selection.iter().copied().collect();
    let active: HashMap<_, _> = runs
        .iter()
        .filter(|r| r.phase.active() && r.brief.diagram.id == d.id)
        .flat_map(|r| r.brief.diagram.ids().map(move |id| (id, r.phase)))
        .collect();
    let beacon = |id, q| {
        let Some(stage) = active.get(&id) else { return };
        let tint = match stage {
            Phase::Review => AMBER,
            Phase::Building => MINT,
            _ => BLUE,
        };
        p.circle_filled(q, 4., tint.gamma_multiply(0.2));
        p.circle(q, 2.6, tint, Stroke::new(1.0_f32, DEEP));
    };
    for (e, mut path) in d.links.iter().zip(paths) {
        if path.len() < 2 {
            continue;
        }
        for q in &mut path {
            *q = chart.project(*q);
        }
        let color = if selected.contains(&e.id) {
            AMBER
        } else {
            BLUE.gamma_multiply(0.74)
        };
        let mid = path[(path.len() - 1) / 2].lerp(path[path.len() / 2], 0.5);
        p.add(Shape::line(path, Stroke::new(1.25_f32, color)));
        beacon(e.id, mid);
    }
    let radius = (chart.radius * 0.045)
        .min(chart.scale * 38.)
        .clamp(1.25, 5.);
    for n in &d.nodes {
        if n.kind.backdrop() {
            continue;
        }
        let q = chart.project(charts::contact(n));
        if n.kind == Kind::Lifeline {
            line(
                p,
                q,
                chart.project(pos2(n.x, n.y + n.h * 0.5)),
                ICE.gamma_multiply(0.54),
                1.,
            );
        }
        let on = selected.contains(&n.id);
        contact(p, q, n.kind, if on { radius.max(3.5) } else { radius }, on);
        beacon(n.id, q + vec2(1.25, -1.25) * radius);
    }
    target.is_some() && (click || (drag && response.drag_started()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_and_asymmetric_maps_fit_inside_the_trim_and_round_trip() {
        let r = Rect::from_center_size(pos2(1550., 790.), Vec2::splat(200.));
        let mut d = station::Diagram::new("Map");
        assert_eq!(Chart::new(r, &d, &[]).target(r.center()), Some(Pos2::ZERO));
        for point in [pos2(400., -600.), pos2(-5000., 3500.), pos2(500., 100.)] {
            d.nodes.push(Node::new(Kind::User, point.x, point.y));
            let chart = Chart::new(r, &d, &[]);
            for n in &d.nodes {
                let p = pos2(n.x, n.y);
                let q = chart.project(p);
                assert!(span(q - r.center()) < 77.);
                assert!(chart.target(q).unwrap().distance(p) < 0.01);
            }
            assert_eq!(chart.target(r.left_top()), None);
        }
    }

    #[test]
    fn clicks_and_drags_navigate_once_without_swallowing_canvas_corners() {
        let ctx = Context::default();
        let mut view = View {
            area: Rect::from_min_size(Pos2::ZERO, vec2(800., 500.)),
            scale: 2.5,
            ..Default::default()
        };
        let book = Book::new(station::examples::library());
        let r = Rect::from_center_size(pos2(675., 375.), Vec2::splat(200.));
        let chart = Chart::new(r, book.page(), &Chart::rails(&view, book.page()));
        let mut frame = |q, button: Option<bool>| {
            let mut events = vec![Event::PointerMoved(q)];
            if let Some(pressed) = button {
                events.push(Event::PointerButton {
                    pos: q,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::default(),
                });
            }
            let mut result = (false, false);
            let _ = ctx.run(
                RawInput {
                    screen_rect: Some(view.area),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    CentralPanel::default().frame(Frame::NONE).show(ctx, |ui| {
                        let canvas =
                            ui.interact(view.area, Id::new("canvas"), Sense::click_and_drag());
                        result = (
                            radar(ui, r, &mut view, book.page(), &book.selection, &[], 0.),
                            canvas.clicked(),
                        );
                    });
                },
            );
            assert_eq!(view.scale, 2.5);
            (result, view.center)
        };
        let corner = r.min + vec2(6., 6.);
        frame(corner, None);
        frame(corner, Some(true));
        assert_eq!(frame(corner, Some(false)), ((false, true), Pos2::ZERO));
        let a = r.center() + vec2(10., 12.);
        frame(a, Some(true));
        assert_eq!(
            frame(a, Some(false)),
            ((true, false), chart.target(a).unwrap())
        );
        let b = r.center() - vec2(40., 10.);
        frame(a, Some(true));
        assert_eq!(frame(b, None), ((true, false), chart.target(b).unwrap()));
        assert_eq!(frame(r.center(), None), ((false, false), chart.origin));
        assert_eq!(frame(corner, None), ((false, false), chart.origin));
        assert_eq!(frame(corner, Some(false)), ((false, false), chart.origin));
    }
}
