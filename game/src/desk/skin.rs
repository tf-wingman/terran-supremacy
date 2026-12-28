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
    p.add(gradient(points, top, base));
}

fn gradient(points: &[Pos2], top: C, base: C) -> Shape {
    if points.len() < 3 {
        return Shape::Noop;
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
    Shape::mesh(mesh)
}

fn bevel(r: Rect, cut: f32) -> [Pos2; 6] {
    let k = cut.min(r.height() * 0.42).min(r.width() * 0.25);
    [
        r.left_top() + vec2(k, 0.),
        r.right_top(),
        r.right_bottom() - vec2(0., k),
        r.right_bottom() - vec2(k, 0.),
        r.left_bottom(),
        r.left_top() + vec2(0., k),
    ]
}

/// A raised instrument with a cut-away lower right and upper left corner.
pub fn plate(p: &Painter, r: Rect, cut: f32, tint: C) {
    let shape = bevel(r, cut);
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
        job.wrap.break_anywhere = false;
        let g = p.layout_job(job);
        let bottom = if self.panels.quiet {
            39.
        } else if self.flight_mode() {
            64. * self.panels.scale()
        } else {
            55. * self.panels.scale()
        };
        let r = Rect::from_center_size(
            area.center_bottom() - vec2(0., g.size().y / 2. + bottom),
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

/// Use the map's primary and secondary command shapes inside the consoles.
/// Keep the interaction tied to the action even when a status update
/// replaces a neighboring button between pointer press and release.
pub(super) fn order(
    ui: &mut Ui,
    r: Rect,
    label: &str,
    icon: editor::icons::Icon,
    primary: bool,
) -> Response {
    let hit = ui
        .interact(
            r,
            ui.make_persistent_id(("order", label, icon)),
            Sense::click(),
        )
        .on_hover_cursor(CursorIcon::PointingHand);
    hit.widget_info(|| WidgetInfo::labeled(WidgetType::Button, ui.is_enabled(), label));
    let p = ui.painter();
    let hot = hit.hovered() || hit.has_focus();
    let r = r.shrink(1.);
    blade(p, r, 9., primary, hot);
    if hot && primary {
        line(
            p,
            r.left_top() + vec2(9., 1.),
            r.right_top() + vec2(-1., 1.),
            WHITE,
            1.7,
        );
    }
    let color = if primary || hot { WHITE } else { ICE };
    let width = (r.width() - 43.).max(70.);
    let mut g = p.layout_no_wrap(label.to_owned(), font(14.5), color);
    if g.size().x > width {
        g = p.layout_no_wrap(
            label.to_owned(),
            font((14.5 * width / g.size().x).max(11.)),
            color,
        );
    }
    let center = r.center()
        + vec2(
            0.,
            if hit.is_pointer_button_down_on() {
                1.
            } else {
                0.
            },
        );
    editor::icons::glyph(
        p,
        icon,
        center - vec2((g.size().x + 7.) * 0.5, 0.),
        17.,
        color,
    );
    p.galley(center - g.size() * 0.5 + vec2(12., 0.), g, color);
    hit
}

/// A compact row of mutually exclusive options. Preserve keyboard focus
/// and disabled states in the same way as other egui selectors.
pub(super) fn option<T: Copy + PartialEq>(
    ui: &mut Ui,
    width: f32,
    value: &mut T,
    pick: T,
    label: &str,
    enabled: bool,
) -> Response {
    let (r, mut hit) = ui.allocate_exact_size(
        vec2(width, 32.),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    if enabled {
        hit = hit.on_hover_cursor(CursorIcon::PointingHand);
        if hit.clicked() && *value != pick {
            *value = pick;
            hit.mark_changed();
        }
    }
    let selected = *value == pick;
    hit.widget_info(|| {
        WidgetInfo::selected(
            WidgetType::RadioButton,
            ui.is_enabled() && enabled,
            selected,
            label,
        )
    });
    let p = ui.painter();
    let hot = enabled && (hit.hovered() || hit.has_focus());
    blade(p, r.shrink(1.), 7., selected, hot);
    let c = if !enabled {
        STEEL
    } else if selected || hot {
        WHITE
    } else {
        ICE
    };
    let mut g = p.layout_no_wrap(label.to_owned(), font(14.), c);
    if g.size().x > width - 17. {
        let fit = (14. * (width - 17.) / g.size().x).clamp(11., 14.);
        g = p.layout_no_wrap(label.to_owned(), font(fit), c);
    }
    p.galley(r.center() - g.size() * 0.5, g, c);
    hit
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

/// An instrument switch keeps its state legible without relying on color.
pub(super) fn switch(ui: &mut Ui, width: f32, label: &str, value: &mut bool) {
    let (r, mut hit) = ui.allocate_exact_size(vec2(width, 32.), Sense::click());
    if hit.clicked() {
        *value = !*value;
        hit.mark_changed();
    }
    hit.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, ui.is_enabled(), *value, label));
    let hot = hit.hovered() || hit.has_focus();
    hit.on_hover_cursor(CursorIcon::PointingHand);
    let p = ui.painter();
    if hot {
        p.rect_filled(r, 0., ICE.gamma_multiply(0.08));
    }
    let tint = if hot {
        GOLD
    } else if *value {
        ICE
    } else {
        STEEL
    };
    let track = Rect::from_center_size(r.right_center() - vec2(20., 0.), vec2(38., 16.));
    blade(p, track, 4., false, hot);
    let offset = if *value { 7.5 } else { -7.5 };
    let cap = Rect::from_center_size(track.center() + vec2(offset, 0.), vec2(14., 10.));
    p.rect_filled(cap, 1., tint);
    nameplate(
        p,
        Rect::from_min_max(
            r.left_top() + vec2(2., 0.),
            track.left_bottom() + vec2(-6., 8.),
        ),
        label,
        14.5,
        if hot { GOLD } else { WHITE },
    );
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

/// Draw the cut-metal surround below the form once we know its real height.
/// Keeping the actual Modal preserves focus trapping and backdrop dismissal.
pub(super) fn console(ctx: &Context, id: Id, tint: C, body: impl FnOnce(&mut Ui)) -> bool {
    Modal::new(id)
        .frame(Frame::NONE.inner_margin(18))
        .backdrop_color(ink(0, 6, 13, 152))
        .show(ctx, |ui| {
            let background = ui.painter().add(Shape::Noop);
            let visuals = ui.visuals_mut();
            visuals.extreme_bg_color = ink(3, 15, 26, 246);
            visuals.selection.bg_fill = ink(22, 83, 109, 255);
            visuals.selection.stroke = Stroke::new(1.0_f32, ICE);
            for w in [
                &mut visuals.widgets.inactive,
                &mut visuals.widgets.hovered,
                &mut visuals.widgets.active,
            ] {
                w.corner_radius = CornerRadius::same(2);
            }
            visuals.widgets.inactive.weak_bg_fill = ink(21, 55, 73, 235);
            visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, STEEL.gamma_multiply(0.56));
            visuals.widgets.hovered.weak_bg_fill = ink(28, 89, 118, 250);
            visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ICE);
            visuals.widgets.active.bg_fill = ink(38, 103, 134, 255);
            visuals.widgets.noninteractive.bg_stroke =
                Stroke::new(1.0_f32, STEEL.gamma_multiply(0.4));
            body(ui);
            let r = ui.min_rect().expand(17.);
            let edge = bevel(r, 16.);
            let mut head = r;
            head.max.y = (r.top() + 62.).min(r.bottom());
            let mut top = bevel(head, 16.);
            top[2] = head.right_bottom();
            let mut shapes = vec![
                Shape::convex_polygon(
                    bevel(r.translate(vec2(0., 9.)), 16.).to_vec(),
                    ink(0, 4, 10, 123),
                    Stroke::NONE,
                ),
                gradient(&edge, ink(13, 39, 55, 252), ink(3, 16, 28, 253)),
                gradient(&top, ink(36, 78, 100, 182), ink(18, 53, 73, 42)),
                Shape::closed_line(
                    edge.to_vec(),
                    Stroke::new(1.0_f32, STEEL.gamma_multiply(0.82)),
                ),
                Shape::line_segment([edge[5], edge[0]], Stroke::new(2.0_f32, tint)),
                Shape::line_segment([edge[0], edge[1]], Stroke::new(1.5_f32, tint)),
                Shape::line_segment([edge[2], edge[3]], Stroke::new(2.0_f32, tint)),
            ];
            for step in 0..4 {
                let base = edge[3] - vec2(8. + 6. * step as f32, 4.);
                shapes.push(Shape::line_segment(
                    [base, base + vec2(4., -5.)],
                    Stroke::new(2.0_f32, tint.gamma_multiply(0.8)),
                ));
            }
            ui.painter().set(background, Shape::Vec(shapes));
        })
        .should_close()
}

pub(super) fn console_title(ui: &mut Ui, icon: editor::icons::Icon, label: &str, tint: C) {
    if ui.available_width() > 185. {
        let (r, _) = ui.allocate_exact_size(Vec2::splat(25.), Sense::hover());
        editor::icons::glyph(ui.painter(), icon, r.center(), 23., tint);
    }
    ui.add(Label::new(RichText::new(label).font(font(21.)).color(WHITE)).truncate());
}

#[cfg(test)]
mod tests {
    use super::*;
    use editor::icons::Icon;

    #[test]
    fn approval_requires_its_own_pointer_press_and_release() {
        let ctx = Context::default();
        let mut fonts = FontDefinitions::default();
        fonts.families.insert(
            FontFamily::Name("Display".into()),
            fonts.families[&FontFamily::Proportional].clone(),
        );
        ctx.set_fonts(fonts);
        let frame = |run: u32, label: &str, down: Option<bool>| {
            let r = rect(100., 90., 208., 36.);
            let mut events = vec![Event::PointerMoved(r.center())];
            if let Some(pressed) = down {
                events.push(Event::PointerButton {
                    pos: r.center(),
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                });
            }
            let mut clicked = false;
            let _ = ctx.run(
                RawInput {
                    events,
                    screen_rect: Some(rect(0., 0., 600., 400.)),
                    focused: true,
                    ..Default::default()
                },
                |ctx| {
                    CentralPanel::default().show(ctx, |ui| {
                        ui.push_id(run, |ui| {
                            clicked = order(ui, r, label, Icon::Play, true).clicked()
                        });
                    });
                },
            );
            clicked
        };
        let approve = "Approve and implement";
        frame(1, "View assignment", None);
        assert!(!frame(1, "View assignment", Some(true)));
        assert!(!frame(1, approve, Some(false)));
        assert!(!frame(1, approve, Some(true)));
        assert!(!frame(2, approve, Some(false)));
        assert!(!frame(2, approve, Some(true)));
        assert!(frame(2, approve, Some(false)));
    }
}
