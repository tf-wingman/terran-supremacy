//! Live miniature charts use the diagram coordinates, including manual bends.
//! The navigator never moves the main camera until a chart is selected.
use super::*;
use editor::icons::{Icon, glyph};
use skin::*;
use station::Diagram;
use std::collections::{HashMap, HashSet};

fn routes(d: &Diagram, r: Rect) -> impl Fn(Pos2) -> Pos2 + use<> {
    let mut bounds = Rect::NOTHING;
    for n in &d.nodes {
        bounds = bounds.union(Rect::from_center_size(pos2(n.x, n.y), vec2(n.w, n.h)));
    }
    for q in d.links.iter().filter_map(|e| e.bend) {
        bounds.extend_with(q.into());
    }
    let scale = (r.size() / bounds.size().max(Vec2::splat(1.))).min_elem();
    let origin = if bounds.is_positive() {
        bounds.center()
    } else {
        Pos2::ZERO
    };
    move |q| r.center() + (q - origin) * scale
}

impl Desk {
    pub(super) fn miniature(&self, p: &Painter, r: Rect, d: &Diagram, scope: Option<&[KeyId]>) {
        let p = p.with_clip_rect(r.intersect(p.clip_rect()));
        p.rect_filled(r, 1., ink(3, 14, 24, 246));
        for i in 1..8 {
            let x = r.left() + r.width() * i as f32 / 8.;
            line(
                &p,
                pos2(x, r.top()),
                pos2(x, r.bottom()),
                STEEL.gamma_multiply(0.09),
                1.,
            );
        }
        for i in 1..4 {
            let y = r.top() + r.height() * i as f32 / 4.;
            line(
                &p,
                pos2(r.left(), y),
                pos2(r.right(), y),
                STEEL.gamma_multiply(0.09),
                1.,
            );
        }
        if d.nodes.is_empty() {
            glyph(&p, Icon::Plus, r.center(), 18., STEEL);
            return;
        }
        let pt = routes(d, r.shrink(7.));
        let nodes: HashMap<_, _> = d.nodes.iter().map(|n| (n.id, pt(pos2(n.x, n.y)))).collect();
        let selected = scope.map(|ids| ids.iter().copied().collect::<HashSet<_>>());
        let highlighted = |id| selected.as_ref().is_none_or(|ids| ids.contains(&id));
        for e in &d.links {
            let (Some(&a), Some(&b)) = (nodes.get(&e.from), nodes.get(&e.to)) else {
                continue;
            };
            let c = if highlighted(e.id) {
                ICE.gamma_multiply(0.82)
            } else {
                STEEL.gamma_multiply(0.24)
            };
            if let Some(q) = e.bend {
                let q = pt(q.into());
                line(&p, a, q, c, 1.);
                line(&p, q, b, c, 1.);
            } else {
                line(&p, a, b, c, 1.);
            }
        }
        let diameter =
            (0.53 * (r.area() / nodes.len() as f32).sqrt()).clamp(3., r.height().clamp(3., 31.));
        for n in &d.nodes {
            let center = nodes[&n.id];
            if !highlighted(n.id) || diameter < 9. {
                let color = if highlighted(n.id) {
                    ICE
                } else {
                    STEEL.gamma_multiply(0.52)
                };
                p.circle_filled(center, (diameter * 0.31).min(3.2), color);
                continue;
            }
            let hull = Rect::from_center_size(center, Vec2::splat(diameter));
            if scope.is_some() {
                p.circle_stroke(center, diameter * 0.55, Stroke::new(1.0_f32, GOLD));
            }
            if let Some(art) = &self.art
                && !self.view.flat
                && !matches!(
                    n.kind,
                    Kind::Text | Kind::Note | Kind::Decision | Kind::Rectangle | Kind::Ellipse
                )
            {
                art.ship(&p, n.kind, hull);
            } else {
                let bounds = Rect::from_center_size(center, vec2(0.67, 0.54) * diameter);
                p.rect_filled(bounds, 1., if n.locked || d.locked { GOLD } else { ICE });
            }
        }
    }

    pub(super) fn inventory(&mut self, ui: &mut Ui) -> Option<Act> {
        let search = ui.add(
            TextEdit::singleline(&mut self.field)
                .id(Id::new("inventory search"))
                .hint_text("Find a project or diagram")
                .desired_width(f32::INFINITY)
                .margin(vec2(12., 9.)),
        );
        let fresh = std::mem::take(&mut self.need_focus);
        if fresh {
            search.request_focus();
        }
        let q = self.field.trim().to_lowercase();
        let mut charts = Vec::new();
        for (p, project) in self.book.data.projects.iter().enumerate() {
            let all = project.name.to_lowercase().contains(&q);
            for (i, d) in project.diagrams.iter().enumerate() {
                if all || d.name.to_lowercase().contains(&q) {
                    charts.push((p, i, d));
                }
            }
        }
        let active = self.book.page().id;
        let cursor = if fresh {
            Some(active)
        } else if search.changed() {
            None
        } else {
            self.panels.chart_cursor
        };
        let count = charts.len();
        let mut index = charts
            .iter()
            .position(|(_, _, d)| Some(d.id) == cursor)
            .unwrap_or_default();
        let (up, down) = ui.input(|i| (i.num_presses(Key::ArrowUp), i.num_presses(Key::ArrowDown)));
        let moved = count > 0 && (up > 0 || down > 0);
        if moved {
            index = (index + count + down - up % count) % count;
            search.request_focus();
            self.audio.cue(Cue::Step);
        }
        self.panels.chart_cursor = charts.get(index).map(|(_, _, d)| d.id);
        let enter = search.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        let mut action = None;
        let mut current_project = None;
        let height = (ui.ctx().content_rect().height() - 246.).clamp(94., 526.);
        ScrollArea::vertical()
            .id_salt("project charts")
            .max_height(height)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 4.;
                let width = ui.available_width();
                if count == 0 {
                    ui.label("No matching projects or diagrams.");
                }
                for (at, (p, i, d)) in charts.iter().copied().enumerate() {
                    if current_project != Some(p) {
                        current_project = Some(p);
                        let project = &self.book.data.projects[p];
                        let (heading, _) = ui.allocate_exact_size(vec2(width, 30.), Sense::hover());
                        glyph(
                            ui.painter(),
                            Icon::Folder,
                            heading.left_center() + vec2(12., 0.),
                            19.,
                            GOLD,
                        );
                        let mut name = heading;
                        name.min.x += 31.;
                        if width > 380. {
                            name.max.x -= 130.;
                            text(
                                ui.painter(),
                                heading.right_center() - vec2(12., 0.),
                                A::RIGHT_CENTER,
                                quantity(project.diagrams.len(), "diagram"),
                                13.,
                                MUTED,
                            );
                        }
                        nameplate(ui.painter(), name, &project.name, 18., GOLD);
                    }
                    let (r, resp) = ui.allocate_exact_size(vec2(width, 67.), Sense::click());
                    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
                    if (fresh || moved || search.changed()) && index == at {
                        resp.scroll_to_me(None);
                    }
                    if resp.clicked() || enter && index == at {
                        action = Some(Act::Open(d.id));
                    }
                    if !ui.is_rect_visible(r) {
                        continue;
                    }
                    let selected = d.id == active;
                    let hot =
                        resp.hovered() || resp.has_focus() || index == at && search.has_focus();
                    let paint = ui.painter();
                    let c = if selected {
                        GOLD
                    } else if hot {
                        ICE
                    } else {
                        STEEL
                    };
                    let wide = width >= 420.;
                    let tiny = width < 300.;
                    let band = r.shrink(1.);
                    blade(paint, band, 7., false, hot);
                    let mut x = r.left() + 16.;
                    if !tiny {
                        let box_width = if wide { 128. } else { 80. };
                        let chart = rect(x - 3., r.top() + 5., box_width, r.height() - 10.);
                        self.miniature(paint, chart, d, None);
                        x += box_width + 9.;
                    }
                    let side = if wide { 155. } else { 36. };
                    nameplate(
                        paint,
                        rect(x, r.top() + 6., r.right() - x - side, 27.),
                        &d.name,
                        17.,
                        WHITE,
                    );
                    let y = r.bottom() - 18.;
                    glyph(
                        paint,
                        if i == 0 { Icon::Master } else { Icon::Page },
                        pos2(x + 7., y),
                        14.,
                        c,
                    );
                    let role = if i == 0 { "Master" } else { "Detail" };
                    text(
                        paint,
                        pos2(x + 20., y),
                        A::LEFT_CENTER,
                        role,
                        13.,
                        if selected { GOLD } else { ICE },
                    );
                    if d.locked
                        || d.nodes.iter().any(|n| n.locked)
                        || d.links.iter().any(|e| e.locked)
                    {
                        glyph(paint, Icon::Lock, pos2(x + 84., y), 14., GOLD);
                    }
                    if wide {
                        for (icon, amount, dx) in [
                            (Icon::Orbit, d.nodes.len(), 147.),
                            (Icon::Route, d.links.len(), 91.),
                        ] {
                            let point = r.right_center() - vec2(dx, 0.);
                            glyph(paint, icon, point, 15., ICE);
                            text(
                                paint,
                                point + vec2(13., 0.),
                                A::LEFT_CENTER,
                                amount,
                                13.,
                                WHITE,
                            );
                        }
                    }
                    glyph(
                        paint,
                        if selected { Icon::Check } else { Icon::Right },
                        r.right_center() - vec2(21., 0.),
                        17.,
                        c,
                    );
                    if selected {
                        line(
                            paint,
                            band.left_top() + vec2(7., 0.),
                            band.left_bottom(),
                            GOLD,
                            2.5,
                        );
                    }
                }
            });
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            for (label, next) in [
                ("New project", Act::NewProject),
                ("New diagram", Act::NewPage),
                ("Import diagram", Act::Import),
            ] {
                let add = ui.button(label);
                if add.clicked() {
                    action = Some(next)
                }
                if next == Act::NewPage {
                    add.on_hover_text(format!("Add to {}", self.book.project().name));
                }
            }
        });
        action
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn search_navigation_opens_the_highlighted_sector_only_on_enter() {
        let mut d = Desk::default();
        let ctx = Context::default();
        let mut fonts = FontDefinitions::default();
        fonts.families.insert(
            FontFamily::Name("Display".into()),
            fonts.families[&FontFamily::Proportional].clone(),
        );
        ctx.set_fonts(fonts);
        let target = d.book.project().diagrams[1].id;
        d.act(Act::Inventory);
        for key in [None, None, None, Some(Key::ArrowDown), Some(Key::Enter)] {
            let input = RawInput {
                focused: true,
                screen_rect: Some(rect(0., 0., 1280., 720.)),
                events: key
                    .into_iter()
                    .flat_map(|key| {
                        [true, false].map(|pressed| Event::Key {
                            key,
                            pressed,
                            repeat: false,
                            physical_key: None,
                            modifiers: Modifiers::NONE,
                        })
                    })
                    .collect(),
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| d.dialogs(ctx));
            if key == Some(Key::ArrowDown) {
                assert_eq!(d.panels.chart_cursor, Some(target));
                assert_ne!(d.book.page().id, target);
            }
        }
        assert!(d.dialog.is_none());
        assert_eq!(d.book.page().id, target);
    }

    #[test]
    fn a_single_node_and_bent_route_stay_in_their_thumbnail() {
        let mut d = Desk::default().book.page().clone();
        let r = rect(10., 20., 130., 50.);
        d.links[0].bend = Some([1040., -734.]);
        let pt = routes(&d, r);
        assert!(r.contains(pt(d.links[0].bend.unwrap().into())));
        for n in &d.nodes {
            assert!(r.contains(pt(pos2(n.x, n.y))));
        }
        d.links.clear();
        d.nodes.truncate(1);
        assert_eq!(routes(&d, r)(pos2(d.nodes[0].x, d.nodes[0].y)), r.center());
    }
}
