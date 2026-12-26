//! A continuous, controller-readable view of the live specification.
use super::*;
use station::work::playtest::Verdict;

impl Glass {
    pub(super) fn spec(&self, d: &Desk, x: f32, top: f32, height: f32) {
        let sections = &d.spec.sections;
        let bottom = top + height - 12.;
        let w = Tab::Spec.width();
        let mut y = top;
        let pitch = (w - 48.) / sections.len().max(1) as f32;
        for i in 0..sections.len() {
            let color = if i == d.section {
                AMBER
            } else if i < d.section {
                pale(143)
            } else {
                pale(55)
            };
            self.box_at(
                x + 24. + i as f32 * pitch,
                y + 1.,
                (pitch - 2.).max(1.),
                3.,
                color,
            );
        }
        y += 21.;
        'page: for (n, section) in sections.iter().enumerate().skip(d.section) {
            if y + 90. > bottom {
                break;
            }
            let active = n == d.section;
            let tag = format!("{:02}    /    {}", n + 1, section.kind().to_uppercase());
            self.text(
                x + 25.,
                y + 8.,
                A::LEFT_CENTER,
                &tag,
                13.,
                if active { AMBER } else { GREY },
            );
            let count = section.rules.len();
            let position = match count {
                0 => "NO RULES".into(),
                1 => "1 RULE".into(),
                _ if active => format!("RULE {} OF {}", d.row + 1, count),
                _ => format!("{count} RULES"),
            };
            self.text(x + w - 26., y + 8., A::RIGHT_CENTER, &position, 13., GREY);
            self.text(
                x + 24.,
                y + 43.,
                A::LEFT_CENTER,
                &shorten(&section.title, 44),
                24.,
                WHITE,
            );
            y += 66.;
            let from = if active { d.row } else { 0 };
            for i in from..count.max(1) {
                let selected = active && i == from;
                let rule = section.rules.get(i);
                let content = rule.map_or(
                    if d.panel.playtest.is_some() {
                        "No rule to review here."
                    } else {
                        "Describe what should happen here with Square."
                    },
                    String::as_str,
                );
                let color = if rule.is_none() {
                    GREY
                } else if selected {
                    WHITE
                } else {
                    pale(206)
                };
                let layout = self.p.layout(
                    content.into(),
                    FontId::proportional(18. * self.k),
                    color,
                    (w - 108.) * self.k,
                );
                let h = layout.size().y / self.k + 27.;
                if y + h > bottom && !selected {
                    break 'page;
                }
                if selected {
                    self.box_at(x + 17., y, w - 34., h, ink(179));
                    self.box_at(x + 17., y, 3., h, AMBER);
                }
                let number = if rule.is_some() {
                    format!("{:02}", section.first + i + 1)
                } else {
                    "+".into()
                };
                if let Some(session) = &d.panel.playtest
                    && rule.is_some()
                {
                    let tint = match session.result(&d.panel.board, section.first + i) {
                        None => pale(80),
                        Some(Verdict::Works) => MINT,
                        Some(Verdict::Issue) => ROSE,
                    };
                    self.circle(x + 27., y + 24., 3.5, tint);
                }
                self.text(
                    x + 34.,
                    y + 24.,
                    A::LEFT_CENTER,
                    &number,
                    14.,
                    if selected { AMBER } else { GREY },
                );
                let rect = self.rect(x + 74., y + 13., w - 103., (bottom - y - 13.).max(1.));
                self.p.with_clip_rect(rect).galley(rect.min, layout, color);
                y += h + 2.;
                if y >= bottom {
                    break 'page;
                }
            }
            y += 22.;
        }
        if let Some(session) = &d.panel.playtest {
            let board = &d.panel.board;
            let (pass, issues) = session.counts(board);
            let left = d.spec.rule_count.saturating_sub(pass + issues);
            let w = 566.;
            let x = self.w - w - 38.;
            let y = self.h - 301.;
            self.pane(x, y, w, 220.);
            self.text(
                x + 24.,
                y + 27.,
                A::LEFT_CENTER,
                &format!(
                    "BROWSER REVIEW    /    {}",
                    session.site.name().to_uppercase()
                ),
                14.,
                AMBER,
            );
            self.text(
                x + w - 24.,
                y + 27.,
                A::RIGHT_CENTER,
                session.site.address(board),
                15.,
                WHITE,
            );
            let rule = d.current_rule();
            let result = rule.and_then(|i| session.result(board, i));
            let (value, tint) = if d.panel.busy {
                ("Saving…", GREY)
            } else if rule.is_none() {
                ("Choose a rule", GREY)
            } else {
                match result {
                    Some(Verdict::Works) => ("Works", MINT),
                    Some(Verdict::Issue) => ("Needs work", ROSE),
                    None => ("Unchecked", WHITE),
                }
            };
            self.text(x + 23., y + 70., A::LEFT_CENTER, value, 26., tint);
            if let Some(i) = rule {
                self.text(
                    x + w - 24.,
                    y + 70.,
                    A::RIGHT_CENTER,
                    &format!("RULE {:02}  /  {}", i + 1, d.spec.rule_count),
                    14.,
                    GREY,
                );
            }
            self.line([x + 24., y + 99.], [x + w - 24., y + 99.], 1., pale(55));
            for (i, (label, n, tint)) in [
                ("working", pass, MINT),
                (if issues == 1 { "issue" } else { "issues" }, issues, ROSE),
                ("unchecked", left, GREY),
            ]
            .into_iter()
            .enumerate()
            {
                self.text(
                    x + 24. + i as f32 * 169.,
                    y + 126.,
                    A::LEFT_CENTER,
                    &format!("{n:02}  {label}"),
                    17.,
                    tint,
                );
            }
            self.paragraph(self.rect(x+24.,y+157.,w-48.,57.),
                match result {
                    Some(Verdict::Issue)=>"Triangle prepares a repair. Add what happened by voice before you send it.",
                    Some(Verdict::Works)=>"Saved for this deployment. Press Cross again to clear your verdict.",
                    None if rule.is_none()=>"R3 jumps to the next unchecked requirement.",
                    None=>"Try the selected behavior in your browser. Your verdict stays with this deployment."
                },16.,WHITE,0.);
            let mut buttons = vec![
                ("D-PAD", "Rule / site"),
                ("L1 R1", "Section"),
                (
                    "X",
                    if result == Some(Verdict::Works) {
                        "Clear"
                    } else {
                        "Works"
                    },
                ),
                (
                    "S",
                    if result == Some(Verdict::Issue) {
                        "Clear"
                    } else {
                        "Issue"
                    },
                ),
                ("L3", "Next issue"),
                ("R3", "Unchecked"),
            ];
            if result == Some(Verdict::Issue) {
                buttons.push(("T", "Repair"));
            }
            buttons.push(("O", "Back"));
            self.legend(&buttons);
            return;
        }
        self.legend(&[
            ("D-PAD", "Rule / tab"),
            ("L1 R1", "Section"),
            ("L3", "Service"),
            ("X", "Edit"),
            ("S", "Add rule"),
            ("R3", "Implement"),
            ("L2", "Review app"),
            ("T", "Runs"),
            ("O", "Design"),
        ]);
    }
}
