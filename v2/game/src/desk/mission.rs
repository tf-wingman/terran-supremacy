//! A small, actionable flight log. Progress is derived from the current
//! diagram and actual host assignments, so edits, undo and remote work stay
//! in step. These are suggested waypoints. There is no minimum build size.
use super::*;
use editor::icons::{Icon, glyph};
use skin::*;
use station::fleet::{Phase, Run};

struct Log {
    systems: usize,
    links: usize,
    briefed: usize,
    missing: Option<KeyId>,
    order: Option<(KeyId, Phase)>,
}

impl Log {
    fn read(d: &station::Diagram, runs: &[Run]) -> Self {
        let mut systems = 0;
        let mut briefed = 0;
        let mut missing = None;
        for n in d
            .nodes
            .iter()
            .filter(|n| !n.kind.backdrop() && !matches!(n.kind, Kind::Note | Kind::Text))
        {
            systems += 1;
            if n.note.trim().is_empty() {
                if !d.locked(n.id) {
                    missing.get_or_insert(n.id);
                }
            } else {
                briefed += 1;
            }
        }
        let priority = |r: &&Run| match r.phase {
            Phase::Review => 0,
            Phase::Building => 1,
            Phase::Planning => 2,
            _ => 3,
        };
        let order = runs
            .iter()
            .filter(|r| r.brief.diagram.id == d.id)
            .min_by(|a, b| {
                priority(a)
                    .cmp(&priority(b))
                    .then_with(|| b.created_at.cmp(&a.created_at))
            })
            .map(|r| (r.id, r.phase));
        Self {
            systems,
            links: d.links.len(),
            briefed,
            missing,
            order,
        }
    }

    fn primary(&self) -> (&'static str, Icon, C) {
        match self.order.map(|(_, phase)| phase) {
            Some(Phase::Planning) => ("Drafting plan", Icon::Plan, ICE),
            Some(Phase::Review) => ("Review orders", Icon::Plan, GOLD),
            Some(Phase::Building) => ("Building", Icon::Fleet, ICE),
            Some(Phase::Failed) => ("Review failure", Icon::Refresh, RED),
            Some(Phase::Complete) => ("View release", Icon::Code, MINT),
            _ if self.systems == 0 => ("Deploy first ship", Icon::Plus, GOLD),
            _ => ("Request plan", Icon::Plan, GOLD),
        }
    }
}

impl Desk {
    pub(super) fn mission(&mut self, ui: &mut Ui, full: Rect, s: f32) {
        let short = full.height() < 670. || full.width() < 1020.;
        if full.width() < 570. || self.panels.visible(Side::Shapes) {
            return;
        }
        let open = self.panels.mission.unwrap_or(!short);
        let log = Log::read(self.book.page(), &self.net.runs);
        let (order, action, tint) = log.primary();
        let origin = full.left_top() + vec2(17., 90.) * s;
        let p = ui.painter().clone();
        let head = Rect::from_min_size(origin, vec2(if open { 222. } else { 169. }, 32.) * s);
        let r = Rect::from_min_size(
            origin,
            vec2(head.width(), if open { 158. * s } else { head.height() }),
        );
        self.panels.claim(r);
        plate(&p, r, 8. * s, tint);
        let toggle = target(ui, head, "mission", "Show or hide the mission log");
        let c = if toggle.hovered() { WHITE } else { tint };
        let left = head.left_center();
        glyph(&p, Icon::Master, left + vec2(18. * s, 0.), 17. * s, c);
        title(
            &p,
            left + vec2(34. * s, 0.),
            A::LEFT_CENTER,
            "MISSION LOG",
            14. * s,
            c,
        );
        glyph(
            &p,
            if open { Icon::Minus } else { Icon::Plus },
            head.right_center() - vec2(18. * s, 0.),
            17. * s,
            ICE,
        );
        if toggle.clicked() {
            self.panels.mission = Some(!open);
            self.audio.cue(Cue::Servo);
        }
        if !open {
            return;
        }
        let body = rect(
            r.left() + 2.,
            head.bottom(),
            r.width() - 4.,
            r.height() - head.height() - 2.,
        );
        ramp(
            &p,
            &[
                body.left_top(),
                body.right_top(),
                body.right_bottom(),
                body.left_bottom(),
            ],
            ink(17, 55, 76, 169),
            ink(7, 31, 49, 98),
        );
        let entries = [
            (
                "Deploy ships",
                log.systems > 0,
                log.systems.to_string(),
                "Place a system or an app",
            ),
            (
                "Connect systems",
                log.links > 0,
                log.links.to_string(),
                "Link two endpoints  ·  C",
            ),
            (
                "Add requirements",
                log.systems > 0 && log.briefed == log.systems,
                format!("{}/{}", log.briefed, log.systems),
                "Edit the next missing implementation note",
            ),
        ];
        for (i, (label, done, amount, tip)) in entries.into_iter().enumerate() {
            let r = rect(
                body.left() + 4. * s,
                body.top() + (3. + i as f32 * 27.) * s,
                body.width() - 8. * s,
                27. * s,
            );
            let hit = target(ui, r, ("objective", i), tip);
            if hit.hovered() {
                p.rect_filled(r, 0., ink(41, 84, 99, 208));
            }
            let pos = r.left_center() + vec2(13. * s, 0.);
            if done {
                glyph(&p, Icon::Check, pos, 16. * s, MINT);
            } else {
                p.add(Shape::closed_line(
                    [Vec2::UP, Vec2::RIGHT, Vec2::DOWN, Vec2::LEFT]
                        .map(|v| pos + v * 4.6 * s)
                        .to_vec(),
                    Stroke::new(1.2_f32, GOLD),
                ));
            }
            text(
                &p,
                pos + vec2(15. * s, 0.),
                A::LEFT_CENTER,
                label,
                13.7 * s,
                if done { WHITE } else { ICE },
            );
            title(
                &p,
                r.right_center() - vec2(7. * s, 0.),
                A::RIGHT_CENTER,
                amount,
                13. * s,
                if done { MINT } else { GOLD },
            );
            if hit.clicked() {
                match i {
                    0 => {
                        self.panels.build = Some(true);
                        self.panels.general = false;
                        self.act(Act::Tool(Tool::Place(Kind::App)));
                    }
                    1 => self.act(Act::Tool(Tool::Connect)),
                    _ => self.brief_next(ui.ctx(), log.missing),
                }
            }
        }
        let button = rect(
            body.left() + 6. * s,
            body.bottom() - 35. * s,
            body.width() - 12. * s,
            30. * s,
        );
        let act = target(ui, button, "mission command", order);
        blade(&p, button, 7. * s, false, act.hovered());
        glyph(
            &p,
            action,
            button.left_center() + vec2(21. * s, 0.),
            17. * s,
            tint,
        );
        title(
            &p,
            button.left_center() + vec2(39. * s, 0.),
            A::LEFT_CENTER,
            order,
            14. * s,
            tint,
        );
        glyph(
            &p,
            Icon::Right,
            button.right_center() - vec2(19. * s, 0.),
            14. * s,
            tint,
        );
        if act.clicked() {
            if let Some((id, phase)) = log.order
                && phase != Phase::Cancelled
            {
                self.show_run(id);
            } else if log.systems == 0 {
                self.panels.build = Some(true);
                self.act(Act::Tool(Tool::Place(Kind::App)));
            } else {
                self.new_plan()
            }
        }
    }

    fn brief_next(&mut self, ctx: &Context, missing: Option<KeyId>) {
        if let Some(id) = missing.or_else(|| self.book.single()) {
            self.book.select(id, false);
            if let Some(n) = self.book.page().node(id) {
                self.reveal(self.view.rect(n));
            }
            self.inspect(Panel::Properties);
            if !self.book.page().locked(id) {
                ctx.memory_mut(|m| m.request_focus(Id::new((id, inspector::Property::Notes))));
            }
        } else {
            self.act(Act::Tool(Tool::Place(Kind::Note)))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mission_log_follows_real_notes_without_gating_small_builds() {
        let mut d = station::Diagram::new("Counter");
        let mut log = Log::read(&d, &[]);
        assert_eq!(log.primary().0, "Deploy first ship");
        d.nodes.push(Node::new(Kind::App, 0., 0.));
        d.nodes.push(Node::new(Kind::Note, 100., 0.));
        log = Log::read(&d, &[]);
        assert_eq!(
            (log.systems, log.briefed, log.missing),
            (1, 0, Some(d.nodes[0].id))
        );
        assert_eq!(log.primary().0, "Request plan");
        d.nodes[0].note = "Add one".into();
        log = Log::read(&d, &[]);
        assert_eq!((log.briefed, log.missing), (1, None));
    }
}
