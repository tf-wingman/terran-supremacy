//! Plates shared by the flight instruments. All coordinates are in display
//! points, so borders remain a single pixel on low-resolution flight decks.
use super::*;

pub const ICE: C = C::from_rgb(134, 223, 255);
pub const GOLD: C = C::from_rgb(255, 199, 105);
pub const WHITE: C = C::from_rgb(235, 248, 255);
pub const STEEL: C = C::from_rgb(101, 152, 174);

pub fn ink(r: u8, g: u8, b: u8, a: u8) -> C {
    C::from_rgba_unmultiplied(r, g, b, a)
}

pub fn ramp(p: &Painter, points: &[Pos2], top: C, base: C) {
    if points.len() < 3 {
        return;
    }
    let bounds = Rect::from_points(points);
    let h = bounds.height().max(1.);
    let mut mesh = Mesh::default();
    for q in points {
        let v = (q.y - bounds.top()) / h;
        let c: C = egui::lerp(Rgba::from(top)..=Rgba::from(base), v).into();
        mesh.colored_vertex(*q, c);
    }
    for i in 2..points.len() as u32 {
        mesh.add_triangle(0, i - 1, i);
    }
    p.add(Shape::mesh(mesh));
}

/// A raised instrument with a cut-away lower right and upper left corner.
pub fn plate(p: &Painter, r: Rect, cut: f32, tint: C) {
    let k = cut.min(r.height() * 0.42).min(r.width() * 0.25);
    let shape = [
        r.left_top() + vec2(k, 0.),
        r.right_top(),
        r.right_bottom() - vec2(0., k),
        r.right_bottom() - vec2(k, 0.),
        r.left_bottom(),
        r.left_top() + vec2(0., k),
    ];
    let shadow = shape.map(|pt| pt + vec2(0., 3.));
    p.add(Shape::convex_polygon(
        shadow.to_vec(),
        C::from_black_alpha(80),
        Stroke::NONE,
    ));
    ramp(p, &shape, ink(15, 44, 62, 240), ink(4, 17, 29, 231));
    p.add(Shape::closed_line(
        shape.to_vec(),
        Stroke::new(1.0_f32, STEEL.gamma_multiply(0.62)),
    ));
    line(p, shape[0], shape[1], tint.gamma_multiply(0.85), 1.35);
    line(p, shape[5], shape[0], tint, 1.5);
    line(p, shape[2], shape[3], tint, 1.5);
}

impl Desk {
    pub(super) fn notice_banner(&self, p: &Painter, area: Rect) {
        if self.until <= self.time {
            return;
        }
        let max = (area.width() * 0.48)
            .clamp(200., 465.)
            .min(area.width() - 20.);
        let mut job = egui::text::LayoutJob::simple_singleline(
            self.notice.clone(),
            FontId::proportional(14.),
            WHITE,
        );
        job.wrap.max_width = (max - 44.).max(16.);
        job.wrap.max_rows = 3;
        job.wrap.break_anywhere = true;
        let g = p.layout_job(job);
        let r = Rect::from_center_size(
            area.center_bottom() - vec2(0., g.size().y / 2. + 39.),
            vec2(g.size().x + 44., g.size().y + 20.),
        );
        let mut p = p.clone();
        p.set_opacity(((self.until - self.time) as f32 * 4.).min(1.));
        plate(&p, r, 8., ICE);
        let x = r.left() + 13.;
        for i in 0..3 {
            let y = r.center().y + 4. * (i as f32 - 1.);
            line(&p, pos2(x, y), pos2(x + 5., y), GOLD, 1.6);
        }
        p.galley(r.center() - g.size() * 0.5 + vec2(6., 0.), g, WHITE);
    }
}

pub fn blade(p: &Painter, r: Rect, slant: f32, active: bool, hot: bool) {
    let s = slant.clamp(-r.width() * 0.45, r.width() * 0.45);
    let u = vec2(s.abs(), 0.);
    let (a, b) = if s < 0. {
        (u, Vec2::ZERO)
    } else {
        (Vec2::ZERO, u)
    };
    let points = [
        r.left_top() + b,
        r.right_top() - a,
        r.right_bottom() - b,
        r.left_bottom() + a,
    ];
    let (high, low, edge) = if active {
        (ink(195, 111, 33, 252), ink(93, 48, 17, 246), GOLD)
    } else if hot {
        (ink(43, 102, 125, 254), ink(16, 56, 76, 247), ICE)
    } else {
        (
            ink(23, 57, 77, 234),
            ink(6, 24, 39, 228),
            STEEL.gamma_multiply(0.56),
        )
    };
    ramp(p, &points, high, low);
    p.add(Shape::closed_line(
        points.to_vec(),
        Stroke::new(0.9_f32, edge),
    ));
    line(
        p,
        points[0],
        points[1],
        edge,
        if active || hot { 1.9 } else { 1.1 },
    );
}

pub fn target(
    ui: &mut Ui,
    r: Rect,
    id: impl std::hash::Hash,
    tip: impl Into<WidgetText>,
) -> Response {
    ui.interact(
        r,
        ui.make_persistent_id(id),
        Sense::click() - Sense::focusable_noninteractive(),
    )
    .on_hover_cursor(CursorIcon::PointingHand)
    .on_hover_text(tip)
}

/// Fit a user-defined name to the glass, including non-Latin fonts.
pub fn nameplate(p: &Painter, r: Rect, label: &str, size: f32, c: C) {
    let mut job = egui::text::LayoutJob::simple_singleline(label.into(), font(size), c);
    job.wrap.max_width = r.width().max(1.);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let g = p.layout_job(job);
    p.galley(r.left_center() - vec2(0., g.size().y * 0.5), g, c);
}
