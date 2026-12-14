use super::*;
use crate::deck::{desk::Desk, jobs::teams::Teams};

impl Glass {
    pub(super) fn teams(&self, d: &Desk, s: &Station, t: &Teams) {
        let w = 1030.;
        let h = (self.h - 191.).min(700.);
        let x = (self.w - w) * 0.5;
        let y = (self.h - h) * 0.5;
        let board = &d.panel.board;
        let n = t.count();
        self.pane(x, y, w, h);
        self.text(
            x + 30.,
            y + 34.,
            A::LEFT_CENTER,
            "CODEX    /    IMPLEMENT",
            14.,
            AMBER,
        );
        self.text(
            x + 30.,
            y + 75.,
            A::LEFT_CENTER,
            &format!("Assign modules    /    {}", shorten(d.scope_name(s), 22)),
            26.,
            WHITE,
        );
        self.text(
            x + w - 30.,
            y + 74.,
            A::RIGHT_CENTER,
            &format!(
                "{n} SELECTED     /     {} FREE SLOTS",
                Teams::available(board)
            ),
            15.,
            MINT,
        );
        self.line([x + 28., y + 109.], [x + w - 28., y + 109.], 1., pale(82));
        let count = ((h - 175.) / 50.).floor() as usize;
        let first = (t.row + 1).saturating_sub(count);
        for (i, c) in t.choices.iter().enumerate().skip(first).take(count) {
            let cy = y + 145. + 50. * (i - first) as f32;
            let focus = !t.confirm && i == t.row;
            let blocked = t.blocked(&c.name, board);
            let color = if focus {
                BASE
            } else if c.selected {
                MINT
            } else if blocked.is_some() {
                GREY
            } else {
                WHITE
            };
            if focus {
                self.box_at(x + 24., cy - 22., 430., 44., AMBER);
            }
            if c.selected {
                self.circle(x + 47., cy, 6., color);
            } else {
                self.ring(x + 47., cy, 6., color, 1.4);
            }
            self.text(
                x + 68.,
                cy,
                A::LEFT_CENTER,
                &shorten(&c.name, 22),
                18.,
                color,
            );
            self.text(
                x + 436.,
                cy,
                A::RIGHT_CENTER,
                blocked.unwrap_or(if c.selected { "Assigned" } else { "Available" }),
                14.,
                color,
            );
        }
        let b = x + 500.;
        let job = t.template();
        self.text(
            b,
            y + 145.,
            A::LEFT_CENTER,
            &format!("{}   /   {}", job.model, job.effort),
            16.,
            AMBER,
        );
        let current = &t.choices[t.row];
        let body = if t.confirm {
            let list = t
                .choices
                .iter()
                .filter(|c| c.selected)
                .map(|c| c.name.as_str())
                .collect::<Vec<_>>()
                .join("\n");
            let jobs = if n == 1 {
                "one implementation job".into()
            } else {
                format!("{n} implementation jobs")
            };
            format!("Start {jobs}?\n\n{list}\n\nReview each proposed change in Runs.")
        } else {
            format!(
                "Module requirements    /    {}\n{}\n\nEach selected module gets its own worker and source folder. All read the applied code and accepted brief.\n\nUse L3 in Codex for a single assignment with a voice instruction.",
                current.requirements, current.directory
            )
        };
        self.paragraph(
            self.rect(b, y + 178., w - 536., h - 238.),
            &body,
            18.,
            WHITE,
            0.,
        );
        if let Some(e) = &t.issue {
            self.text(x + 30., y + h - 31., A::LEFT_CENTER, e, 16., ROSE);
        } else {
            self.text(
                x + 30.,
                y + h - 31.,
                A::LEFT_CENTER,
                &format!(
                    "R{:03}    /    SOURCE   {}",
                    job.revision,
                    shorten(&board.source, 13)
                ),
                13.,
                GREY,
            );
        }
        if t.confirm {
            self.legend(&[("X", "Start jobs"), ("O", "Change selection")]);
        } else {
            self.legend(&[
                ("D-PAD", "Choose"),
                ("X", "Toggle"),
                ("S", "Review assignments"),
                ("O", "Cancel"),
            ]);
        }
    }
}
