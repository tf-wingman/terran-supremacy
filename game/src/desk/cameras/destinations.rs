//! Navigation follows the visible bridge, including incoming and bent paths.
use super::*;
use skin::{GOLD, ICE, WHITE, blade, target};

struct Exit {
    point: Pos2,
    heading: Vec2,
    inward: Vec2,
}

fn crossing(area: Rect, a: Pos2, b: Pos2) -> Option<Exit> {
    if !area.contains(a) || area.contains(b) {
        return None;
    }
    let d = b - a;
    let edge = |x, dx, lo, hi| {
        if dx > 0. {
            (hi - x) / dx
        } else if dx < 0. {
            (lo - x) / dx
        } else {
            f32::INFINITY
        }
    };
    let x = edge(a.x, d.x, area.left(), area.right());
    let y = edge(a.y, d.y, area.top(), area.bottom());
    Some(Exit {
        point: a + d * x.min(y),
        heading: d.normalized(),
        inward: if x < y {
            vec2(-d.x.signum(), 0.)
        } else {
            vec2(0., -d.y.signum())
        },
    })
}

fn exit(area: Rect, path: &[Pos2], reverse: bool, destination: Pos2) -> Option<Exit> {
    let bridge = if reverse {
        path.windows(2)
            .rev()
            .find_map(|ab| crossing(area, ab[1], ab[0]))
    } else {
        path.windows(2).find_map(|ab| crossing(area, ab[0], ab[1]))
    };
    // A docking port can just peek into a wide viewport before its ship does.
    bridge.or_else(|| {
        let dock = if reverse { path.first() } else { path.last() }?;
        let direction = crossing(area, *dock, destination)?;
        Some(Exit {
            point: *dock,
            ..direction
        })
    })
}

fn site(edge: &Exit, full: Rect, size: Vec2, s: f32, clear: impl Fn(Rect) -> bool) -> Option<Rect> {
    let side = edge.inward.rot90();
    let drift = edge.heading.dot(side) / edge.heading.dot(edge.inward).abs().max(0.5);
    let half = size.dot(edge.inward.abs()) * 0.5;
    let offset = size.dot(side.abs()) * 0.5 + (half + 20.) * drift.abs() + (24. * s).max(20.);
    for inset in [12., 47., 86., 137.] {
        let depth = half + inset * s;
        for sign in [1., -1.] {
            let q = edge.point + edge.inward * depth + side * (offset * sign - depth * drift);
            let r = Rect::from_center_size(q, size);
            if full.shrink(5.).contains_rect(r) && clear(r) {
                return Some(r);
            }
        }
    }
    None
}

fn covers_road(r: Rect, path: &[Pos2]) -> bool {
    path.windows(2).any(|ab| {
        let normal = (ab[1] - ab[0]).rot90();
        Rect::from_two_pos(ab[0], ab[1]).intersects(r)
            && (r.center() - ab[0]).dot(normal).abs() <= r.size().dot(normal.abs()) * 0.5
    })
}

fn marker(
    ui: &mut Ui,
    r: Rect,
    s: f32,
    node: &Node,
    heading: Vec2,
    name: std::sync::Arc<Galley>,
) -> bool {
    let response = target(ui, r, ("fly-to", node.id), format!("Fly to {}", node.label));
    let hot = response.hovered();
    let p = ui.painter();
    let side = if heading.x < -0.15 { -1. } else { 1. };
    blade(p, r.expand2(vec2(2., 0.)), -side * 6. * s, false, hot);
    let icon = r.center() + vec2(side * (r.width() * 0.5 - 15. * s), 0.);
    let normal = heading.rot90() * 4.4 * s;
    for i in [0., 1.] {
        let base = icon + heading * ((i * 5. - 4.5) * s);
        let line = vec![base + normal, base + heading * 4.5 * s, base - normal];
        p.add(Shape::line(
            line,
            Stroke::new(1.9 * s, if hot { GOLD } else { ICE }),
        ));
    }
    p.galley(
        r.center() - name.size() * 0.5 - vec2(10. * s * side, 0.),
        name,
        WHITE,
    );
    response.clicked()
}

impl Desk {
    /// Paint after the instruments, while their occupied rectangles are known.
    pub(in crate::desk) fn destinations(&mut self, ui: &mut Ui, full: Rect, s: f32) {
        if self.view.scale < 1.75
            || self.view.flat
            || !self.view.labels
            || self.panels.quiet
            || self.tool != Tool::Select
            || self.flying()
            || self.gesture.active()
            || self.dialog.is_some()
            || self.menu.is_some()
            || self.wheel.open()
            || ui.input(|i| i.key_down(Key::Space))
            || ui.ctx().dragged_id().is_some()
        {
            return;
        }
        let page = self.book.page();
        let Some(source) = self.book.single().and_then(|id| page.node(id)) else {
            return;
        };
        if !full.contains(self.view.rect(source).center()) {
            return;
        }
        let notice = (self.time < self.until).then(|| {
            Rect::from_center_size(
                full.center_bottom() - vec2(0., 65.),
                vec2((full.width() * 0.48).clamp(200., 465.), 78.),
            )
        });
        let mut seen = HashSet::new();
        let jump = self.view.drawn_geometry(|paths, tags, preview| {
            for (e, path) in page.links.iter().zip(paths) {
                let reverse = e.to == source.id;
                if !reverse && e.from != source.id {
                    continue;
                }
                let destination = if reverse { e.from } else { e.to };
                if seen.contains(&destination) {
                    continue;
                }
                let Some(n) = page.node(destination) else {
                    continue;
                };
                let center = self.view.rect(n).center();
                if full.contains(center) {
                    continue;
                }
                let Some(edge) = exit(full, path, reverse, center) else {
                    continue;
                };
                let label = if n.label.trim().is_empty() {
                    n.kind.name()
                } else {
                    n.label.trim()
                };
                let mut job = egui::text::LayoutJob::simple_singleline(
                    shorten(label, 26),
                    font((14. * s).max(12.)),
                    WHITE,
                );
                job.wrap.max_width = 143. * s;
                job.wrap.max_rows = 1;
                job.wrap.break_anywhere = true;
                let name = ui.painter().layout_job(job);
                let size = vec2(name.size().x + 43. * s, (29. * s).max(26.));
                let rect = site(&edge, full, size, s, |r| {
                    let safe = r.expand(7.);
                    !self.panels.hits.iter().any(|hit| hit.intersects(safe))
                        && !self.panels.radar.is_some_and(|radar| {
                            let q = (radar.center() - safe.clamp(radar.center())).abs();
                            q.x + q.y <= radar.width() * 0.5 + 6.
                        })
                        && !tags.iter().any(|(_, tag)| tag.intersects(safe))
                        && !preview.is_some_and(|tag| tag.intersects(safe))
                        && !notice.is_some_and(|tag| tag.intersects(safe))
                        && !page
                            .nodes
                            .iter()
                            .any(|n| self.view.rect(n).intersects(safe))
                        && !paths.iter().any(|path| covers_road(r.expand(17.), path))
                });
                let Some(r) = rect else { continue };
                seen.insert(destination);
                self.panels.claim(r);
                if marker(ui, r, s, n, edge.heading, name) {
                    let mut route: Vec<_> = path.iter().map(|&q| self.view.world(q)).collect();
                    if reverse {
                        route.reverse();
                    }
                    return Some((destination, route, edge.heading.x));
                }
            }
            None
        });
        if let Some((id, route, pan)) = jump {
            self.book.select(id, false);
            self.focus_flight();
            if let Some(f) = &mut self.cameras.flight {
                f.route.push(f.from.0);
                f.route.extend(route);
                f.route.push(f.to.0);
                f.duration = 0.43;
            } else {
                self.audio.cue_at(Cue::Servo, pan);
            }
            ui.ctx().request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exits_follow_bends_and_move_the_badge_away_from_occupied_space() {
        let area = rect(0., 0., 600., 420.);
        let road = [area.center(), pos2(360., 210.), pos2(360., 540.)];
        let edge = exit(area, &road, false, road[2]).unwrap();
        assert_eq!(edge.point, pos2(360., 420.));
        assert_eq!(edge.heading, Vec2::Y);
        let size = vec2(108., 29.);
        let first = site(&edge, area, size, 1., |_| true).unwrap();
        let other = site(&edge, area, size, 1., |r| !r.intersects(first)).unwrap();
        assert!(!covers_road(other.expand(17.), &road));
        assert!(site(&edge, area, size, 1., |_| false).is_none());
        assert!(exit(area, &road[..2], false, road[1]).is_none());
        let edge = exit(area, &road[..2], true, pos2(-30., 210.)).unwrap();
        assert_eq!(edge.point, road[0]);
        assert_eq!(edge.heading, -Vec2::X);
    }

    #[test]
    fn badges_consume_clicks_and_navigate_both_ways_without_editing() {
        let mut d = Desk::default();
        let area = rect(0., 0., 1280., 720.);
        let ctx = Context::default();
        let mut fonts = FontDefinitions::default();
        fonts.families.insert(
            FontFamily::Name("Display".into()),
            fonts.families[&FontFamily::Proportional].clone(),
        );
        ctx.set_fonts(fonts);
        d.time = 1.;
        d.frame_page(area);
        d.view.center = pos2(515., 220.);
        d.view.scale = 3.6;
        let original = d.book.serial;
        let frame = |d: &mut Desk, events| {
            let _ = ctx.run(
                RawInput {
                    screen_rect: Some(area),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    CentralPanel::default().frame(Frame::NONE).show(ctx, |ui| {
                        d.flight_controls(ctx);
                        d.frame_page(area);
                        d.view.hit(d.book.page(), pos2(-10000., -10000.));
                        let blocked = ctx.pointer_latest_pos().is_some_and(|p| d.panels.blocks(p));
                        assert!(
                            d.gesture
                                .frame_masked(ui, &mut d.view, &mut d.book, &mut d.tool, blocked)
                                .is_empty()
                        );
                        d.panels.begin();
                        d.destinations(ui, area, 0.89);
                    });
                },
            );
        };
        for (reverse, dst) in [(true, 1), (false, 2)] {
            d.view.motion = reverse;
            frame(&mut d, vec![]);
            let pos = d
                .panels
                .hits
                .iter()
                .find(|r| {
                    if reverse {
                        r.left() < 50.
                    } else {
                        r.right() > 1230.
                    }
                })
                .expect("side destination")
                .center();
            assert!(d.panels.blocks(pos));
            for pressed in [true, false] {
                frame(
                    &mut d,
                    vec![
                        Event::PointerMoved(pos),
                        Event::PointerButton {
                            pos,
                            button: PointerButton::Primary,
                            pressed,
                            modifiers: Modifiers::NONE,
                        },
                    ],
                );
            }
            assert_eq!(d.book.single(), Some(d.book.page().nodes[dst].id));
            assert_eq!(d.flying(), reverse);
            d.time += 0.5;
            frame(&mut d, vec![]);
            let n = &d.book.page().nodes[dst];
            assert_eq!(d.view.center, pos2(n.x, n.y));
            assert_eq!(d.book.serial, original);
        }
        for hidden in 0..5 {
            d.panels.quiet = hidden == 0;
            d.dialog = (hidden == 1).then_some(Dialog::Help);
            d.view.flat = hidden == 2;
            d.tool = if hidden == 3 {
                Tool::Hand
            } else {
                Tool::Select
            };
            d.view.scale = if hidden == 4 { 1.7 } else { 3.6 };
            frame(&mut d, vec![]);
            assert!(d.panels.hits.is_empty());
        }
    }
}
