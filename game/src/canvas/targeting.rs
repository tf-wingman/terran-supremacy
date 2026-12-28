//! Orbit overlays in screen space. The ship and its editable bounds stay put.
use crate::art::{AMBER, DEEP, FG, font, line, title};
use crate::icons::{Icon, glyph};
use bevy_egui::egui::*;
use station::{Diagram, Id as Key, Node};
use std::{
    collections::HashMap,
    f32::consts::{FRAC_PI_4, PI, TAU},
};

#[derive(Default)]
struct Contact {
    spawned: Option<f32>,
    selected: Option<f32>,
    present: bool,
}

/// Track identity separately from projected geometry. Editing a label,
/// zooming or dragging never retriggers a launch or an acquisition.
#[derive(Default)]
pub(super) struct Feedback {
    page: Option<Key>,
    contacts: HashMap<Key, Contact>,
}

impl Feedback {
    pub(super) fn update(&mut self, d: &Diagram, selected: &[Key], time: Option<f32>) {
        let Some(now) = time else {
            self.page = None;
            self.contacts.clear();
            return;
        };
        let same_page = self.page.replace(d.id) == Some(d.id);
        if !same_page {
            self.contacts.clear();
        }
        for node in &d.nodes {
            let contact = self.contacts.entry(node.id).or_insert_with(|| Contact {
                spawned: same_page.then_some(now),
                ..Default::default()
            });
            contact.present = true;
            contact.selected = selected
                .contains(&node.id)
                .then_some(contact.selected.unwrap_or(now));
        }
        self.contacts.retain(|_, c| std::mem::take(&mut c.present));
    }

    pub(super) fn acquisition(&self, id: Key, now: f32) -> f32 {
        self.contacts
            .get(&id)
            .and_then(|c| c.selected)
            .map_or(0., |t| (1. - (now - t) / 0.34).clamp(0., 1.).powi(2))
    }

    pub(super) fn ignition(&self, id: Key, now: f32) -> Option<f32> {
        let age = (now - self.contacts.get(&id)?.spawned?) / 0.64;
        (0.0..1.0).contains(&age).then_some(age)
    }
}

/// A brief flare behind the hull as its engines come online.
pub(super) fn ignite(p: &Painter, r: Rect, tint: Color32, age: f32) {
    let power = (age * 9.).min(1.) * (1. - age).powi(2);
    let q = r.center() + vec2(0., r.height() * 0.21);
    let span = r.size().min_elem().min(180.);
    bloom(
        p,
        q,
        Vec2::splat(span * 0.88),
        tint.gamma_multiply(power * 0.52),
    );
    bloom(
        p,
        q,
        vec2(r.width() * 0.86, span * 0.055),
        tint.gamma_multiply(power),
    );
    if span > 42. {
        for angle in [0.18, 0.59, 0.82, 2.42, 2.74, 3.28] {
            let ray = Vec2::angled(angle) * span;
            let head = q + ray * (0.42 + 0.46 * age);
            line(p, head - ray * 0.08, head, tint.gamma_multiply(power), 1.25);
        }
    }
}

pub(super) fn corners(r: Rect) -> [Pos2; 4] {
    [r.min, r.max, r.right_top(), r.left_bottom()]
}

/// Reveal only the nearby resize point. A grabbed corner remains visible
/// when snapping or the minimum size moves the hull away from the pointer.
pub(super) fn resize_focus(
    ctx: &Context,
    drag: &mut Option<(Key, usize)>,
    hovered: Option<(Key, Rect)>,
) -> Option<(Key, usize)> {
    let (at, pressed, down) = ctx.input(|i| {
        let p = &i.pointer;
        (p.latest_pos(), p.primary_pressed(), p.primary_down())
    });
    if down && !pressed {
        return *drag;
    }
    *drag = None;
    let (id, r) = hovered?;
    let point = at?;
    let radius = (r.size().min_elem() * 0.3).min(if pressed { 8. } else { 15. });
    let index = corners(r)
        .iter()
        .position(|q| point.distance(*q) <= radius)?;
    let focus = Some((id, index));
    if down {
        *drag = focus;
    }
    focus
}

/// The four real resize points sit in the open corners of this bracket.
pub(super) fn brackets(p: &Painter, r: Rect, tint: Color32) {
    let arm = (r.size().min_elem() * 0.24).min(22.);
    let cut = (arm * 0.52).min(10.);
    for q in corners(r) {
        let delta = r.center() - q;
        let sign = vec2(delta.x.signum(), delta.y.signum());
        let corner = [
            q + sign * vec2(arm, 0.),
            q + sign * vec2(cut, 0.),
            q + sign * vec2(0., cut),
            q + sign * vec2(0., arm),
        ];
        p.add(Shape::line(corner.to_vec(), Stroke::new(3.5_f32, DEEP)));
        p.add(Shape::line(corner.to_vec(), Stroke::new(1.4_f32, tint)));
    }
}

/// Four illuminated arcs close on the hull. Gaps at the ports and the
/// bottom of the ring keep the lane and the ship name readable.
pub(super) fn track(p: &Painter, r: Rect, t: f32, acquisition: f32) {
    let radius = (r.size().min_elem() * 0.59).max(15.) + 4. + acquisition * 10.;
    let tick = (t * 1.6).sin() * 0.06;
    let center = r.center();
    let at = |angle: f32, extra: f32| center + Vec2::angled(angle) * (radius + extra);
    let width = (radius / 30.).clamp(1., 2.);
    for quarter in 0..4 {
        let angle = FRAC_PI_4 * (1 + 2 * quarter) as f32;
        let arc: Vec<_> = (-8..=8).map(|i| at(angle + i as f32 * 0.047, 0.)).collect();
        p.add(Shape::line(arc.clone(), Stroke::new(width + 2.2, DEEP)));
        p.add(Shape::line(arc, Stroke::new(width, AMBER)));
        let q = at(angle + tick, 0.);
        bloom(p, q, Vec2::splat(7.), AMBER.gamma_multiply(0.62));
        line(p, at(angle + tick, -2.), at(angle + tick, 3.), FG, 1.6);
    }
    let tip = center - vec2(0., radius - 2.);
    let point = vec![tip - vec2(5.5, 6.), tip + vec2(5.5, -6.), tip];
    p.add(Shape::convex_polygon(
        point,
        AMBER,
        Stroke::new(1.0_f32, DEEP),
    ));
}

/// Leave the launch and docking axes open. Only the index on the upper
/// scale moves, driven by the scene clock independently of the pointer.
pub(super) fn lock_on(p: &Painter, r: Rect, tint: Color32, time: f32, acquisition: f32) {
    let span = r.size().min_elem();
    if span < 72. {
        return;
    }
    let radius = r.size() * (0.54 + 0.055 * acquisition);
    let at = |angle: f32, extra| r.center() + Vec2::angled(angle) * (radius + Vec2::splat(extra));
    let extent = 0.47 - 0.32 * acquisition;
    for center in [FRAC_PI_4, FRAC_PI_4 + PI] {
        let arc = (0..=20)
            .map(|i| at(center + (i as f32 / 10. - 1.) * extent, 0.))
            .collect();
        p.add(Shape::line(
            arc,
            Stroke::new(1.0_f32, tint.gamma_multiply(0.60)),
        ));
        for i in -3..=3 {
            let angle = center + i as f32 * extent / 3.;
            let (depth, alpha) = if i == -3 || i == 3 {
                (5., 0.8)
            } else {
                (2., 0.48)
            };
            line(
                p,
                at(angle, 1.),
                at(angle, 1. + depth),
                tint.gamma_multiply(alpha),
                1.,
            );
        }
    }
    let index = FRAC_PI_4 + PI + (time * 0.78).sin() * extent * 0.85;
    bloom(p, at(index, 1.), Vec2::splat(8.), tint.gamma_multiply(0.48));
    line(p, at(index, -2.), at(index, 5.), FG, 1.55);
}

pub(super) fn cut_corners(r: Rect, cut: f32) -> Vec<Pos2> {
    vec![
        r.min + vec2(cut, 0.),
        r.right_top(),
        r.max - vec2(0., cut),
        r.max - vec2(cut, 0.),
        r.left_bottom(),
        r.min + vec2(0., cut),
    ]
}

pub(super) fn field_tag(p: &Painter, r: Rect, accent: Option<Color32>, protocol: bool) {
    let ink = Color32::from_rgba_unmultiplied(3, 11, 20, if protocol { 240 } else { 228 });
    p.add(Shape::convex_polygon(
        cut_corners(r, if protocol { 3. } else { 5. }),
        ink,
        Stroke::NONE,
    ));
    if let Some(c) = accent {
        let rail = [r.left_bottom(), r.max - vec2(5., 0.), r.max - vec2(0., 5.)];
        p.add(Shape::line(
            rail.to_vec(),
            Stroke::new(4.0_f32, c.gamma_multiply(0.16)),
        ));
        p.add(Shape::line(rail.to_vec(), Stroke::new(1.25_f32, c)));
    }
}

/// In normalized diamond coordinates, the far corner of the text rectangle
/// must stay inside the inner bevel, including any lock glyph.
pub(super) fn fits_decision(r: Rect, text: Vec2) -> bool {
    r.is_positive() && text.x / r.width() + text.y / r.height() <= 0.76
}

pub(super) fn decision(p: &Painter, r: Rect, tint: Color32, inlay: bool) {
    let q = r.center();
    let size = r.size().min_elem();
    let corners = [
        r.center_top(),
        r.right_center(),
        r.center_bottom(),
        r.left_center(),
    ];
    let bevel = corners.map(|pt| pt.lerp(q, 0.16));
    bloom(p, q, r.size() * 0.76, tint.gamma_multiply(0.35));
    p.add(Shape::convex_polygon(
        corners.to_vec(),
        DEEP,
        Stroke::new(3.0_f32, DEEP),
    ));
    for (i, light) in [0.50, 0.21, 0.33, 0.82].into_iter().enumerate() {
        let j = (i + 1) % 4;
        let (a, b) = (corners[i], corners[j]);
        p.add(Shape::convex_polygon(
            vec![a, b, bevel[j], bevel[i]],
            tint.gamma_multiply(light),
            Stroke::NONE,
        ));
        line(p, a, b, tint, 1.15);
        if size > 46. {
            line(p, a.lerp(b, 0.29), a.lerp(b, 0.71), FG, 1.25);
            for t in [0.16, 0.84] {
                line(p, a.lerp(b, t), bevel[i].lerp(bevel[j], t), DEEP, 1.5);
            }
        }
    }
    p.add(Shape::convex_polygon(
        bevel.to_vec(),
        Color32::from_rgb(6, 17, 30),
        Stroke::new(1.5_f32, DEEP),
    ));
    bloom(p, q, r.size() * 0.4, tint.gamma_multiply(0.27));
    if !inlay && size > 14. {
        title(p, q, Align2::CENTER_CENTER, "?", (size * 0.42).min(32.), FG);
    }
}

/// The ink follows the note's visible rows. Editing still uses the full
/// rectangle so a short note can be resized before more text is added.
pub(super) fn note(p: &Painter, node: &Node, r: Rect, scale: f32, locked: bool) {
    let compact = r.width() < 120. || r.height() < 54.;
    let pad = if compact { vec2(5., 3.) } else { vec2(12., 8.) };
    let body = r.shrink2(pad);
    let gap = if compact { 1. } else { 4. };
    let mark = if compact { 0. } else { 20. * scale };
    let lock = if locked {
        16. * scale.max(0.86) + 4.
    } else {
        0.
    };
    let width = body.width() - mark - lock;
    if width < 12. || body.height() < 12. {
        glyph(
            p,
            Icon::Note,
            r.center(),
            r.size().min_elem().min(16.),
            AMBER,
        );
        return;
    }
    let mut title = text::LayoutJob::simple(
        node.label.clone(),
        font((15. * scale).clamp(10.5, 20.)),
        AMBER,
        width,
    );
    title.wrap.max_rows = 1;
    let heading = p.layout_job(title);
    let font = FontId::proportional((12.5 * scale).clamp(10., 17.));
    let room = body.height() - heading.size().y - gap;
    let rows = (room / p.fonts_mut(|f| f.row_height(&font))) as usize;
    let excerpt = (rows > 0 && !node.note.is_empty()).then(|| {
        let mut job = text::LayoutJob::simple(node.note.clone(), font, FG, body.width());
        job.wrap.max_rows = rows;
        p.layout_job(job)
    });
    let height = heading.size().y + excerpt.as_ref().map_or(0., |g| gap + g.size().y);
    let panel = Rect::from_center_size(
        r.center(),
        vec2(r.width(), (height + 2. * pad.y).min(r.height())),
    );
    let cut = pad.x * 0.75;
    p.add(Shape::convex_polygon(
        cut_corners(panel, cut),
        Color32::from_rgba_unmultiplied(9, 20, 33, 208),
        Stroke::new(1.0_f32, AMBER.gamma_multiply(0.24)),
    ));
    let start = panel.min + vec2(0., cut);
    line(
        p,
        start,
        start + vec2(0., panel.height() - cut),
        AMBER,
        1.65,
    );
    let p = p.with_clip_rect(panel.shrink(1.));
    let title = panel.min + pad;
    if mark > 0. {
        let q = title + vec2(mark * 0.36, heading.size().y * 0.5);
        glyph(&p, Icon::Note, q, mark * 0.72, AMBER);
    }
    if let Some(text) = excerpt {
        p.galley(title + vec2(0., heading.size().y + gap), text, FG);
    }
    p.galley(title + vec2(mark, 0.), heading, AMBER);
}

/// Interpolate the light to zero at the rim. Stacking translucent discs
/// instead leaves visible bands against the very dark sky.
pub(super) fn bloom(p: &Painter, center: Pos2, radius: Vec2, tint: Color32) {
    const STEPS: u32 = 32;
    let mut mesh = Mesh::default();
    mesh.reserve_vertices(STEPS as usize + 1);
    mesh.reserve_triangles(STEPS as usize);
    mesh.colored_vertex(center, tint);
    for i in 0..STEPS {
        let direction = Vec2::angled(i as f32 * (TAU / STEPS as f32));
        mesh.colored_vertex(center + direction * radius, Color32::TRANSPARENT);
        mesh.add_triangle(0, i + 1, (i + 1) % STEPS + 1);
    }
    p.add(Shape::mesh(mesh));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orbit_resize_handle_appears_near_a_corner_and_tracks_the_grab() {
        let ctx = Context::default();
        let id = Key::now_v7();
        let r = Rect::from_min_size(pos2(40., 50.), vec2(100., 80.));
        let mut drag = None;
        let mut frame = |at: Pos2, press: Option<bool>| {
            let mut events = vec![Event::PointerMoved(at)];
            if let Some(pressed) = press {
                events.push(Event::PointerButton {
                    pos: at,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                });
            }
            let mut result = None;
            let _ = ctx.run(
                RawInput {
                    events,
                    ..Default::default()
                },
                |ctx| {
                    result = resize_focus(ctx, &mut drag, r.contains(at).then_some((id, r)));
                },
            );
            result
        };
        assert_eq!(frame(r.center(), None), None);
        assert_eq!(frame(r.max - vec2(9., 5.), None), Some((id, 1)));
        assert_eq!(frame(r.right_top(), Some(true)), Some((id, 2)));
        assert_eq!(frame(Pos2::ZERO, None), Some((id, 2)));
        assert_eq!(frame(Pos2::ZERO, Some(false)), None);
        assert_eq!(frame(r.center(), Some(true)), None);
        assert_eq!(frame(r.max, None), None);
    }

    #[test]
    fn launch_and_selection_follow_identity_and_respect_reduced_motion() {
        let mut d = Diagram::new("Fleet");
        d.nodes.push(Node::new(station::Kind::Cloud, 50., 10.));
        let mut effects = Feedback::default();
        let old = d.nodes[0].id;
        effects.update(&d, &[], Some(0.));
        assert_eq!(effects.ignition(old, 0.), None);
        d.nodes.push(Node::new(station::Kind::Server, 65., 25.));
        let id = d.nodes[1].id;
        effects.update(&d, &[id], Some(1.));
        assert_eq!(effects.ignition(id, 1.), Some(0.));
        assert_eq!(effects.acquisition(id, 1.), 1.);
        d.nodes[1].x += 200.;
        effects.update(&d, &[id], Some(1.4));
        assert_eq!(effects.acquisition(id, 1.4), 0.);
        assert!(effects.ignition(id, 1.4).unwrap() > 0.5);
        effects.update(&d, &[], Some(2.));
        effects.update(&d, &[id], Some(2.1));
        assert_eq!(effects.acquisition(id, 2.1), 1.);
        assert_eq!(effects.ignition(id, 2.1), None);
        effects.update(&d, &[id], None);
        assert_eq!(effects.acquisition(id, 2.1), 0.);
        effects.update(&d, &[], Some(3.));
        assert_eq!(effects.ignition(id, 3.), None);
        d.nodes.pop();
        effects.update(&d, &[], Some(4.));
        assert!(!effects.contacts.contains_key(&id));
        d.id = Key::now_v7();
        effects.update(&d, &[], Some(5.));
        assert_eq!(effects.ignition(old, 5.), None);
    }

    #[test]
    fn decision_text_corners_clear_the_bevel_or_keep_the_external_tag() {
        let r = Rect::from_center_size(Pos2::ZERO, vec2(128., 94.));
        assert!(fits_decision(r, vec2(48., 22.)));
        assert!(fits_decision(r, vec2(64., 22.)));
        assert!(!fits_decision(r, vec2(96., 22.)));
        assert!(!fits_decision(r, vec2(48., 44.)));
        assert!(!fits_decision(Rect::NOTHING, vec2(28., 12.)));
    }
}
