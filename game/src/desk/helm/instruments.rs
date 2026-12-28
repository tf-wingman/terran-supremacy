//! On a controller the left berth belongs to the live target and the
//! orders available right now. Mouse tools return with the precision cursor.
use super::orders::{Task, occupied};
use super::*;
use editor::icons::{Icon, glyph};
use skin::{GOLD, ICE, STEEL, WHITE, blade, ink, nameplate};

#[derive(Clone, Copy)]
enum Control {
    Cross,
    Circle,
    Square,
    Triangle,
    Stick,
    Key(&'static str),
}

impl Control {
    fn draw(self, p: &Painter, center: Pos2, s: f32) -> f32 {
        use Control::*;
        let color = match self {
            Cross => C::from_rgb(127, 196, 255),
            Square => C::from_rgb(255, 157, 218),
            Circle => C::from_rgb(255, 139, 116),
            Triangle => MINT,
            _ => ICE,
        };
        if let Key(label) = self {
            let w = match label.len() {
                1 => 24.,
                2 => 30.,
                3 => 39.,
                _ => 52.,
            } * s;
            let c = center + vec2(w * 0.5, 0.);
            let r = Rect::from_center_size(c, vec2(w, 22. * s));
            p.rect(
                r,
                4.,
                ink(4, 16, 27, 248),
                Stroke::new(1_f32, STEEL),
                StrokeKind::Inside,
            );
            title(p, c, A::CENTER_CENTER, label, 13. * s, WHITE);
            return w;
        }
        let c = center + vec2(13. * s, 0.);
        let pt = |x, y| c + vec2(x, y) * s;
        p.circle(
            c,
            12. * s,
            ink(1, 10, 19, 238),
            Stroke::new(1_f32, STEEL.gamma_multiply(0.66)),
        );
        let stroke = Stroke::new(2. * s, color);
        match self {
            Cross => {
                for y in [-5., 5.] {
                    p.line_segment([pt(-5., y), pt(5., -y)], stroke);
                }
            }
            Circle => {
                p.circle_stroke(c, 6. * s, stroke);
            }
            Square => {
                p.rect_stroke(
                    Rect::from_center_size(c, Vec2::splat(10. * s)),
                    1.,
                    stroke,
                    StrokeKind::Middle,
                );
            }
            Triangle => {
                p.add(Shape::closed_line(
                    vec![pt(0., -6.7), pt(-6.2, 4.5), pt(6.2, 4.5)],
                    stroke,
                ));
            }
            Stick => {
                for dir in [Vec2::UP, Vec2::RIGHT, Vec2::DOWN, Vec2::LEFT] {
                    p.line_segment(
                        [c + dir * 2. * s, c + dir * 7. * s],
                        Stroke::new(4.6 * s, ICE),
                    );
                }
            }
            Key(_) => unreachable!(),
        }
        26. * s
    }
}

struct Readout {
    ship: Option<Kind>,
    icon: Icon,
    name: String,
    role: String,
    primary: &'static str,
    turn: &'static str,
    direction: &'static str,
    back: &'static str,
    tint: C,
}

fn caption(n: &Node) -> &str {
    if n.label.trim().is_empty() {
        n.kind.name()
    } else {
        n.label.trim()
    }
}

impl Desk {
    fn readout(&self) -> Readout {
        let page = self.book.page();
        let mut info = Readout {
            ship: None,
            icon: Icon::Orbit,
            name: page.name.clone(),
            role: format!(
                "{}   /   {}",
                quantity(page.nodes.len(), "object"),
                quantity(page.links.len(), "link")
            ),
            primary: if page.nodes.is_empty() {
                "Build"
            } else {
                "Select"
            },
            turn: "Stations",
            direction: "Target",
            back: if self.panels.visible(Side::Inspector) || self.previous_page().is_some() {
                "Back"
            } else {
                "Menu"
            },
            tint: ICE,
        };
        if let Some(order) = &self.helm.order {
            info.back = "Cancel";
            info.tint = MINT;
            match &order.task {
                Task::Grid {
                    ship,
                    origin,
                    step,
                    bridge,
                } => {
                    info.ship = Some(ship.kind);
                    info.name = caption(ship).to_owned();
                    info.role =
                        format!("Grid {step:.0}    /    X {:.0}     Y {:.0}", ship.x, ship.y);
                    info.primary = if origin.is_some() { "Move" } else { "Deploy" };
                    if let Some(edge) = bridge
                        && let Some(from) = page.node(edge.from)
                    {
                        info.role = format!("Grid {step:.0}    /    From {}", caption(from));
                    }
                    info.turn = "Fine / Wide";
                    info.direction = "Position";
                    if occupied(page, ship) {
                        info.tint = RED;
                        info.role = "Berth occupied".into();
                    }
                }
                Task::Link(e) => {
                    let source = page.node(e.from);
                    let dest = page.node(e.to);
                    let ready = source.is_some() && e.from != e.to;
                    info.ship = dest.map(|n| n.kind);
                    info.name = dest.map(caption).unwrap_or("Select a ship").to_owned();
                    info.role = if let Some(from) = source {
                        format!("{} from {}", e.kind.name(), caption(from))
                    } else {
                        format!("{}   /   Select source", e.kind.name())
                    };
                    info.primary = if source.is_none() {
                        "Set source"
                    } else if ready {
                        "Connect"
                    } else {
                        "Pick target"
                    };
                    info.turn = "Cycle ships";
                    info.direction = if source.is_some() {
                        "Destination"
                    } else {
                        "Source"
                    };
                }
            }
        } else if let Some(id) = self.book.single() {
            info.turn = "Bridges";
            info.back = if self.panels.visible(Side::Inspector) {
                "Close"
            } else {
                "Clear"
            };
            info.tint = GOLD;
            if let Some(ship) = page.node(id) {
                let inbound = page.links.iter().filter(|e| e.to == id).count();
                let outbound = page.links.iter().filter(|e| e.from == id).count();
                info.ship = Some(ship.kind);
                info.name = caption(ship).to_owned();
                info.role = format!(
                    "{}    /    {} in   {} out",
                    ship.kind.name(),
                    inbound,
                    outbound
                );
                info.primary = if ship.detail.is_some() {
                    "Open detail"
                } else {
                    "Inspect"
                };
            } else if let Some(edge) = page.link(id) {
                info.icon = Icon::Route;
                info.primary = "Inspect";
                info.name = if edge.label.is_empty() {
                    edge.kind.name().into()
                } else {
                    edge.label.clone()
                };
                info.role = if let Some(dest) = self.bridge_destination() {
                    info.primary = "Follow";
                    info.back = "Return";
                    info.ship = page.node(dest).map(|n| n.kind);
                    format!("To {}", page.node(dest).map(caption).unwrap_or("ship"))
                } else {
                    edge.kind.name().to_string()
                };
            }
        } else if !self.book.selection.is_empty() {
            info.name = format!("{} selected", self.book.selection.len());
            info.primary = "Inspect";
            info.back = "Clear";
        }
        info
    }

    pub(in crate::desk) fn flight_strip(&mut self, ui: &mut Ui, full: Rect, s: f32) {
        use Control::*;
        let info = self.readout();
        let map = self.pad_snap;
        let p = ui.painter();
        let available = self
            .panels
            .radar
            .map_or(full.width() - 10., |r| r.left() - 12.);
        let s = s.min(available / 400.).max(0.55);
        let width = available.min(820. * s);
        let brief = width < 618. * s;
        let compact = full.height() < 460. || self.panels.visible(Side::Inspector);
        let h = if compact { 0. } else { 69. * s };
        let y = full.bottom() - 45. * s;
        let left = full.left();
        let base = rect(left - 20. * s, y, width + 20. * s, 46. * s);
        self.panels.claim(base);
        if !compact {
            let top = rect(left - 16. * s, y - h, (389. * s).min(width), h);
            self.panels.claim(top);
            blade(p, top, 20. * s, false, false);
            let art = top.left_center() + vec2(65., 0.) * s;
            let ring = 30. * s;
            for k in 0..4 {
                let pts = (0..12)
                    .map(|n| {
                        art + Vec2::angled(
                            k as f32 * std::f32::consts::FRAC_PI_2 + 0.12 + n as f32 * 0.116,
                        ) * ring
                    })
                    .collect();
                p.add(Shape::line(
                    pts,
                    Stroke::new(1.3_f32, info.tint.gamma_multiply(0.75)),
                ));
            }
            if let Some(kind) = info.ship {
                let frame = Rect::from_center_size(art, vec2(55., 50.) * s);
                if !self.view.flat
                    && kind.ship()
                    && let Some(a) = &self.art
                {
                    a.ship(p, kind, frame);
                } else {
                    conventional(p, kind, frame.shrink(6.), info.tint, DEEP);
                }
            } else {
                glyph(p, info.icon, art, 34. * s, info.tint);
            }
            let label = rect(
                art.x + 43. * s,
                top.top() + 7. * s,
                top.right() - art.x - 69. * s,
                28. * s,
            );
            nameplate(p, label, &info.name, 19. * s, WHITE);
            nameplate(
                p,
                label.translate(vec2(0., 23. * s)),
                &info.role,
                14. * s,
                info.tint,
            );
            line(p, top.left_top(), top.right_top(), info.tint, 1.4);
        }
        blade(p, base, 13. * s, false, false);
        line(
            p,
            base.left_top(),
            base.right_top(),
            info.tint.gamma_multiply(0.78),
            1.,
        );
        let mut x = left + 16. * s;
        let mut hint = |key: Control, label: &str| {
            let key_width = match key {
                Key(n) if n.len() > 3 => 52.,
                Key(n) if n.len() == 3 => 39.,
                _ => 30.,
            };
            let word = p.layout_no_wrap(label.to_owned(), font(15. * s), WHITE);
            let length = (key_width + 8.) * s + word.size().x;
            if x + length > base.right() - 12. * s {
                return;
            }
            let y = base.center().y;
            let w = key.draw(p, pos2(x, y), s);
            p.galley(pos2(x + w + 7. * s, y - word.size().y * 0.5), word, WHITE);
            x += length + if map { 21. } else { 14. } * s;
        };
        hint(if map { Cross } else { Key("Enter") }, info.primary);
        if self.ordering() {
            hint(if map { Circle } else { Key("Esc") }, info.back);
            if let Some(order) = &self.helm.order
                && let Task::Grid { bridge, .. } = &order.task
                && order.task.source(&self.book).is_some()
            {
                hint(
                    if map { Square } else { Key("Space") },
                    if bridge.is_some() {
                        "Unlink"
                    } else {
                        "Add bridge"
                    },
                );
            }
        } else {
            hint(
                if map { Square } else { Key("R") },
                if self.book.selection.is_empty() {
                    "Build"
                } else {
                    "Actions"
                },
            );
            hint(if map { Triangle } else { Key("Q") }, "Orders");
            hint(if map { Circle } else { Key("Esc") }, info.back);
        }
        if !brief || self.ordering() {
            hint(if map { Stick } else { Key("Arrows") }, info.direction);
        }
        hint(if map { Key("L1 R1") } else { Key("[ ]") }, info.turn);
        if map && !self.ordering() {
            hint(Key("L3"), "Cursor");
        } else if !map && !self.ordering() {
            hint(Key("Tab"), "Cycle");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_tracks_the_live_target_and_changes_commands_with_focus() {
        let mut d = Desk::default();
        let origin = Node::new(Kind::User, 0., 0.);
        let target = Node::new(Kind::Server, 240., 0.);
        d.book.page_mut().links = vec![station::Link::new(origin.id, target.id)];
        d.book.page_mut().nodes = vec![origin.clone(), target.clone()];
        d.frame_page(rect(0., 0., 1280., 720.));
        d.book.selection.clear();
        assert_eq!(d.readout().turn, "Stations");
        d.book.select(origin.id, false);
        assert_eq!(d.readout().turn, "Bridges");
        d.cycle_bridge(1);
        let edge = d.readout();
        assert_eq!(d.bridge_destination(), Some(target.id));
        assert_eq!(edge.ship, Some(Kind::Server));
        assert_eq!((edge.primary, edge.back), ("Follow", "Return"));
        d.activate_target();
        d.start_move();
        let order = d.readout();
        assert_eq!(order.name, caption(&target));
        assert_eq!((order.primary, order.back), ("Move", "Cancel"));
        assert_eq!(order.direction, "Position");
    }
}
