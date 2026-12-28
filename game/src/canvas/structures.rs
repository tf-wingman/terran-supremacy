//! Structures that span several links share the station coordinate plane.
//! Only their visible surfaces intercept pointer input.
use super::*;

pub(super) fn special(k: Kind) -> bool {
    k.backdrop() || matches!(k, Kind::Lifeline | Kind::Table)
}

pub(super) fn header(n: &Node, r: Rect) -> Rect {
    let units = match n.kind {
        Kind::Phase => n.h,
        Kind::Table => {
            if n.stack.is_empty() {
                46.
            } else {
                42.
            }
        }
        Kind::Lifeline => 68.,
        _ => 38.,
    };
    Rect::from_min_size(r.min, vec2(r.width(), r.height() * (units / n.h).min(1.)))
}

pub(super) fn hit(n: &Node, r: Rect, pt: Pos2, foreground: bool) -> bool {
    if !r.expand(6.).contains(pt) {
        return false;
    }
    match n.kind {
        Kind::Frame => !foreground && (header(n, r).contains(pt) || !r.shrink(5.).contains(pt)),
        Kind::Phase => !foreground,
        Kind::Lifeline => {
            if foreground {
                header(n, r).expand(3.).contains(pt)
            } else {
                (r.center().x - pt.x).abs() <= 7.
                    || targeting::corners(r).iter().any(|p| p.distance(pt) <= 8.)
            }
        }
        _ => foreground,
    }
}

pub(super) fn fitted(
    p: &Painter,
    text: &str,
    mut face: FontId,
    color: Color32,
    room: Vec2,
) -> Arc<Galley> {
    let mut g = p.layout_no_wrap(text.into(), face.clone(), color);
    let ratio = (room / g.size().max(Vec2::splat(1.))).min_elem();
    if ratio < 0.99 {
        face.size = (face.size * ratio * 0.99).max(3.);
        g = p.layout_no_wrap(text.into(), face, color);
    }
    g
}

impl View {
    pub(super) fn foundation(&self, p: &Painter, n: &Node, c: Color32) {
        let r = self.rect(n);
        let s = self.scale;
        match n.kind {
            Kind::Frame => {
                p.rect_filled(r, 5., Color32::from_rgba_unmultiplied(34, 82, 106, 30));
                outline(p, r, c.gamma_multiply(0.32), 5.);
                targeting::brackets(p, r, c.gamma_multiply(0.68));
            }
            Kind::Phase => {
                p.rect_filled(r, 2., Color32::from_rgba_unmultiplied(14, 48, 66, 221));
                line(
                    p,
                    r.left_bottom(),
                    r.right_bottom(),
                    c.gamma_multiply(0.5),
                    1.,
                );
                line(p, r.left_top(), r.left_bottom(), c, 3.);
            }
            Kind::Lifeline => {
                let top = header(n, r).center_bottom();
                let end = r.center_bottom();
                if top.y < end.y {
                    line(p, top, end, c.gamma_multiply(0.16), 2.);
                    p.extend(Shape::dashed_line(
                        &[top, end],
                        Stroke::new(1.45_f32, c.gamma_multiply(0.77)),
                        7. * s.max(0.6),
                        5. * s.max(0.6),
                    ));
                    let bar = vec2((6. * s).max(3.), 0.);
                    line(p, end - bar, end + bar, c, 2.);
                }
            }
            _ => {}
        }
    }

    pub(super) fn structure(
        &self,
        p: &Painter,
        art: &Art,
        n: &Node,
        c: Color32,
        locked: bool,
    ) -> Option<Rect> {
        let r = self.rect(n);
        let strip = header(n, r);
        let s = self.scale;
        let p = &p.with_clip_rect(r.expand(1.));
        let mut left = strip.left() + 10. * s;
        let mut right = strip.right() - 9. * s;
        if !n.kind.backdrop() {
            let plate = if n.kind == Kind::Table { r } else { strip };
            let cut = (6. * s).min(0.15 * plate.height());
            p.add(Shape::convex_polygon(
                targeting::cut_corners(plate, cut),
                Color32::from_rgba_unmultiplied(6, 17, 29, 243),
                Stroke::new(1.0_f32, c.gamma_multiply(0.62)),
            ));
            let inset = strip.shrink(1.);
            if inset.is_positive() {
                p.rect_filled(
                    inset,
                    2.,
                    c.gamma_multiply(if n.kind == Kind::Table { 0.20 } else { 0.11 }),
                );
            }
            if !self.flat {
                let span = (strip.height() - 3.).min(strip.width() * 0.28);
                let icon = Rect::from_center_size(
                    pos2(left + span * 0.5 - 5. * s, strip.center().y),
                    Vec2::splat(span),
                );
                targeting::bloom(p, icon.center(), icon.size() * 0.59, c.gamma_multiply(0.22));
                art.ship(p, n.kind, icon);
                left += span;
            }
        }
        let icon_size = (15. * s).clamp(8., 24.).min(0.56 * strip.height());
        if locked || (n.detail.is_some() && self.labels) {
            let (symbol, tint) = if locked {
                (Icon::Lock, AMBER)
            } else {
                (Icon::External, c)
            };
            glyph(
                p,
                symbol,
                pos2(right - icon_size * 0.5, strip.center().y),
                icon_size,
                tint,
            );
            right -= icon_size + 4. * s;
        }
        if !self.labels || s < 0.21 || right <= left {
            return None;
        }
        let color = if n.kind.backdrop() {
            Color32::from_rgb(153, 209, 235)
        } else {
            FG
        };
        let size = if n.kind.backdrop() { 15. } else { 17. };
        let text = fitted(
            p,
            &n.label,
            font((size * s).clamp(10., 25.)),
            color,
            vec2(right - left, strip.height() * 0.86),
        );
        let y = strip.center().y - text.size().y * 0.5;
        let caption = Rect::from_min_size(pos2(left, y), text.size());
        if n.kind.backdrop() {
            p.rect_filled(
                caption.expand2(vec2(5., 1.)),
                1.,
                Color32::from_rgba_unmultiplied(9, 28, 43, 202),
            );
        }
        p.galley(caption.min, text, color);
        if n.kind == Kind::Table && !n.stack.is_empty() {
            columns(p, n, r, strip, s);
        }
        Some(caption)
    }
}

fn columns(p: &Painter, n: &Node, r: Rect, strip: Rect, s: f32) {
    let top = strip.bottom() + 3. * s;
    let height = (r.bottom() - top - 4. * s) / n.stack.lines().count().max(1) as f32;
    if height < 5. {
        return;
    }
    let size = (14.5 * s).clamp(9., 23.).min(height * 0.83);
    let key_width = (48. * s).min(r.width() * 0.28);
    for (i, field) in n.stack.lines().enumerate() {
        let y = top + height * i as f32;
        if i % 2 == 1 {
            let row = Rect::from_min_size(pos2(r.left() + 1., y), vec2(r.width() - 2., height));
            p.rect_filled(row, 0., Color32::from_rgba_unmultiplied(86, 139, 163, 22));
        }
        let (key, col) = field
            .split_once("  ")
            .or_else(|| field.split_once(' '))
            .filter(|(a, _)| {
                a.split_whitespace()
                    .all(|v| matches!(v, "PK" | "FK" | "UQ"))
            })
            .unwrap_or(("", field));
        let left = r.left() + 10. * s;
        if !key.is_empty() {
            let tint = if key.contains("PK") {
                AMBER
            } else if key.contains("FK") {
                MINT
            } else {
                BLUE
            };
            let g = fitted(
                p,
                key,
                font(size * 0.86),
                tint,
                vec2(key_width - 2. * s, height),
            );
            p.galley(pos2(left, y + (height - g.size().y) * 0.5), g, tint);
        }
        let g = fitted(
            p,
            col.trim(),
            FontId::proportional(size),
            FG,
            vec2(r.width() - key_width - 16. * s, height),
        );
        p.galley(
            pos2(left + key_width, y + (height - g.size().y) * 0.5),
            g,
            FG,
        );
    }
}

#[test]
fn a_frame_can_be_picked_at_its_border_but_never_blocks_content() {
    let view = View::default();
    let mut d = Diagram::new("Boundary");
    d.nodes.push(Node::new(Kind::Server, 0., 0.));
    d.nodes.push(Node::new(Kind::Frame, 0., 0.));
    let view = View {
        area: Rect::from_center_size(Pos2::ZERO, Vec2::splat(800.)),
        ..view
    };
    assert_eq!(view.hit(&d, Pos2::ZERO), Some(d.nodes[0].id));
    assert_eq!(view.hit(&d, pos2(220., 0.)), None);
    assert_eq!(view.hit(&d, pos2(260., 0.)), Some(d.nodes[1].id));
}

// Wide components leave room for a two-line call sign. In orbit the
// lower edge anchors the nameplate. In diagram view it sits inside the shape.
pub(super) fn wide(n: &Node) -> bool {
    n.kind.ship() && !special(n.kind) && n.w >= n.h * 1.65
}

pub(super) fn manifest(p: &Painter, n: &Node, zoom: f32, room: Vec2) -> Arc<Galley> {
    let factor = zoom.sqrt();
    let label = (17. * factor).clamp(11., 25.);
    let sub = (13.5 * factor).clamp(9., 19.);
    let compose = |k: f32| {
        let mut job = text::LayoutJob {
            halign: Align::Center,
            ..Default::default()
        };
        job.append(&n.label, 0., TextFormat::simple(font(label * k), FG));
        if !n.stack.is_empty() && zoom >= 0.44 {
            let accent = Color32::from_rgb(163, 206, 228);
            job.append(
                "\n",
                0.,
                TextFormat::simple(FontId::proportional(sub * k), accent),
            );
            job.append(
                &n.stack,
                0.,
                TextFormat::simple(FontId::proportional(sub * k), accent),
            );
        }
        p.layout_job(job)
    };
    let g = compose(1.);
    let ratio = (room / g.size().max(Vec2::splat(1.))).min_elem();
    if ratio < 0.98 {
        compose(ratio.max(0.60))
    } else {
        g
    }
}

pub(super) fn flat_component(p: &Painter, n: &Node, r: Rect, c: Color32) {
    let bg = Color32::from_rgb(12, 34, 52);
    let s = Stroke::new(1.5_f32, c);
    match n.kind {
        Kind::User => {
            let w = r.height() * 0.64;
            let person = Rect::from_center_size(
                r.left_center() + vec2(w * 0.5, 0.),
                vec2(w, r.height() * 0.86),
            );
            conventional(p, n.kind, person, c, bg);
        }
        Kind::Server | Kind::Worker | Kind::Cache => {
            p.rect(r, 4., bg, s, StrokeKind::Inside);
        }
        Kind::Queue | Kind::External => {
            let delta = (r.width() * 0.10).min(r.height() * 0.42);
            let points = if n.kind == Kind::Queue {
                vec![
                    r.left_top() + vec2(delta, 0.),
                    r.right_top(),
                    r.right_bottom() - vec2(delta, 0.),
                    r.left_bottom(),
                ]
            } else {
                vec![
                    r.left_center(),
                    r.left_top() + vec2(delta, 0.),
                    r.right_top() - vec2(delta, 0.),
                    r.right_center(),
                    r.right_bottom() - vec2(delta, 0.),
                    r.left_bottom() + vec2(delta, 0.),
                ]
            };
            p.add(Shape::convex_polygon(points, bg, s));
        }
        _ => conventional(p, n.kind, r, c, bg),
    }
}

#[test]
fn rich_label_includes_the_technology_at_reading_scale() {
    let ctx = Context::default();
    let _art = Art::init(&ctx);
    let _ = ctx.run(Default::default(), |ctx| {
        let painter = ctx.debug_painter();
        let mut n = Node::new(Kind::Bucket, 0., 0.);
        n.w = 230.;
        n.stack = "Private objects".to_owned();
        let g = manifest(&painter, &n, 1., vec2(210., 50.));
        assert_eq!(g.text(), "Bucket\nPrivate objects");
        assert!(g.size().x < 210.);
    });
}
