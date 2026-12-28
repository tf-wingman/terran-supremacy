//! Each bay uses the same eight compass points. The tab strip is outside the
//! deployment sectors so a mouse user can switch bays without placing a ship.
use super::*;
use station::LinkKind;

const BAYS: [(Bay, &str); 4] = [
    (Bay::Ships, "SHIPS"),
    (Bay::Logic, "LOGIC"),
    (Bay::Shapes, "SHAPES"),
    (Bay::Links, "LINKS"),
];

pub(super) fn slots(bay: Bay, edit: bool) -> [Slot; 8] {
    use Kind::*;
    let ship = |kind: Kind| Slot {
        name: kind.name(),
        icon: Icon::Plus,
        command: Command::Ship(kind),
        enabled: edit,
    };
    let link = |kind: LinkKind| Slot {
        name: kind.name(),
        icon: Icon::Link,
        command: Command::Link(kind),
        enabled: edit,
    };
    match bay {
        Bay::Ships => [Server, App, User, External, Cloud, Queue, Worker, Database].map(ship),
        Bay::Logic => [
            Process, Gateway, Model, Bucket, Wallet, Success, Failure, Cache,
        ]
        .map(ship),
        Bay::Shapes => [
            Note, Text, Rectangle, Ellipse, Decision, Frame, Phase, Table,
        ]
        .map(ship),
        // Table and Lifeline are useful anchors for relationships and messages.
        Bay::Links => [
            link(LinkKind::Bridge),
            link(LinkKind::Signal),
            link(LinkKind::Reference),
            ship(Table),
            link(LinkKind::Relationship),
            ship(Lifeline),
            link(LinkKind::Reply),
            link(LinkKind::Message),
        ],
    }
}

fn cycle(bay: Bay, step: i8) -> Bay {
    let i = BAYS.iter().position(|(b, _)| *b == bay).unwrap();
    BAYS[(i as isize + step as isize).rem_euclid(BAYS.len() as isize) as usize].0
}

impl Ring {
    fn tab(&self, i: usize) -> Rect {
        Rect::from_center_size(
            self.center + vec2((i as f32 - 1.5) * 70., 218.) * self.scale,
            vec2(69., 34.) * self.scale,
        )
    }

    fn rocker(&self, step: i8) -> Rect {
        Rect::from_center_size(
            self.center + vec2(step as f32 * 167., 218.) * self.scale,
            vec2(43., 27.) * self.scale,
        )
    }

    fn tab_at(&self, pt: Pos2, current: Bay) -> Option<Bay> {
        for step in [-1, 1] {
            if self.rocker(step).contains(pt) {
                return Some(cycle(current, step));
            }
        }
        BAYS.iter()
            .enumerate()
            .find_map(|(i, &(bay, _))| self.tab(i).contains(pt).then_some(bay))
    }

    pub(super) fn draw_tabs(&self, p: &Painter, bay: Bay, pad: bool) {
        let hover = (!pad)
            .then(|| p.ctx().pointer_hover_pos())
            .flatten()
            .and_then(|pt| self.tab_at(pt, bay));
        if hover.is_some() {
            p.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        let s = self.scale;
        for (i, (kind, name)) in BAYS.into_iter().enumerate() {
            if pad {
                let point = self.center + vec2((i as f32 - 1.5) * 8., 0.) * s;
                let (radius, tint) = if kind == bay { (3., GOLD) } else { (2., STEEL) };
                p.circle_filled(point, radius * s, tint);
            }
            let r = self.tab(i);
            skin::blade(
                p,
                r.expand2(vec2(4. * s, 0.)),
                9. * s,
                kind == bay,
                hover == Some(kind),
            );
            title(
                p,
                r.center(),
                A::CENTER_CENTER,
                name,
                13.5 * s,
                if kind == bay { WHITE } else { ICE },
            );
        }
        for step in [-1, 1] {
            let next = step > 0;
            let r = self.rocker(step);
            let label = match (pad, next) {
                (true, true) => "R1",
                (true, false) => "L1",
                (false, true) => "PgDn",
                (false, false) => "PgUp",
            };
            skin::plate(p, r, 5. * s, STEEL);
            title(p, r.center(), A::CENTER_CENTER, label, 13. * s, ICE);
        }
    }

    pub(super) fn change_bay(
        &self,
        ctx: &Context,
        dial: &mut Dial,
        mut step: i8,
        pad: bool,
    ) -> bool {
        let Mode::Build { ref mut bay, .. } = dial.mode else {
            return false;
        };
        let direct = if !pad && !dial.fresh {
            ctx.input(|i| {
                // A high-resolution scroll gesture can span many frames.
                dial.scroll += i.raw_scroll_delta.y;
                if dial.scroll.abs() >= 20. {
                    step = -dial.scroll.signum() as i8;
                    dial.scroll = 0.;
                }
                i.pointer
                    .interact_pos()
                    .filter(|_| i.pointer.primary_clicked())
                    .and_then(|p| self.tab_at(p, *bay))
            })
        } else {
            None
        };
        let key =
            i8::from(keys::tapped(ctx, Key::PageDown)) - i8::from(keys::tapped(ctx, Key::PageUp));
        if key != 0 {
            step = key;
            dial.keyboard = true;
        }
        if let Some(target) = direct {
            *bay = target;
            dial.sector = None;
            dial.keyboard = false;
        } else if step != 0 {
            *bay = cycle(*bay, step);
        } else {
            return false;
        }
        true
    }
}

/// Reproduce link semantics even at wheel scale. The tines distinguish a
/// relationship from a bidirectional bridge, and a reply points back.
pub(super) fn sample(p: &Painter, kind: LinkKind, center: Pos2, s: f32, tint: C) {
    let dir = if kind == LinkKind::Reply {
        Vec2::LEFT
    } else {
        Vec2::RIGHT
    };
    let a = center - dir * (23. * s);
    let b = center + dir * (23. * s);
    if kind.dashed() {
        p.extend(Shape::dashed_line(
            &[a, b],
            Stroke::new(2. * s, tint),
            6. * s,
            3. * s,
        ));
    } else {
        if kind == LinkKind::Bridge {
            line(p, a, b, STEEL, 8. * s);
            line(p, a, b, DEEP, 6. * s);
        }
        line(p, a, b, tint, 2. * s);
    }
    match kind {
        LinkKind::Relationship => {
            for dx in [3., 8.] {
                let q = a + vec2(dx, 0.) * s;
                line(p, q - vec2(0., 7.) * s, q + vec2(0., 7.) * s, tint, 1.6 * s);
            }
            for y in [-7., 7.] {
                line(p, b - vec2(12., 0.) * s, b + vec2(0., y) * s, tint, 1.6 * s);
            }
        }
        LinkKind::Reference => {
            for q in [a, b] {
                p.circle(q, 3.5 * s, DEEP, Stroke::new(1.5 * s, tint));
            }
        }
        _ => arrow(p, b, dir, 10. * s, tint),
    }
}
