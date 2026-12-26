use super::*;
use crate::deck::{desk::Desk, jobs::teams::Teams};
use station::work::Task;

impl Glass {
    pub(super) fn teams(&self, d: &Desk, s: &Station, t: &Teams) {
        let w = 1030.;
        let h = (self.h - 191.).min(700.);
        let x = (self.w - w) * 0.5;
        let y = (self.h - h) * 0.5;
        let board = &d.panel.board;
        let n = t.count();
        let job = t.template();
        let repair = job.task == Task::Repair;
        let owners = if job.subject.is_some() {
            "modules"
        } else {
            "services"
        };
        self.pane(x, y, w, h);
        self.text(
            x + 30.,
            y + 34.,
            A::LEFT_CENTER,
            if repair {
                "CODEX    /    FIX FAILURES"
            } else {
                "CODEX    /    IMPLEMENT"
            },
            14.,
            AMBER,
        );
        self.text(
            x + 30.,
            y + 75.,
            A::LEFT_CENTER,
            &format!("Assign {owners}    /    {}", shorten(d.scope_name(s), 22)),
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
            let blocked = t.blocked(c, board);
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
        self.text(
            b,
            y + 145.,
            A::LEFT_CENTER,
            &format!("{}   /   {}", job.model, job.effort),
            16.,
            AMBER,
        );
        let current = &t.choices[t.row];
        let report = t
            .request()
            .report_from
            .as_ref()
            .map(|id| {
                board.runs.iter().find(|run| run.id == *id).map_or_else(
                    || "Earlier report".into(),
                    |run| format!("{}   /   R{:03}", run.job.task.name(), run.job.revision),
                )
            })
            .unwrap_or_else(|| {
                if let Some(i) = t.request().rule_index
                    && let Some((page, _)) = d.spec.rule(i)
                {
                    return format!("Rule {:02}   /   {}", i + 1, shorten(&page.title, 23));
                }
                if repair {
                    "Recent checks"
                } else {
                    "Accepted brief"
                }
                .into()
            });
        let context = format!(
            "Shared input   /   {report}\n{}",
            t.request()
                .instruction
                .as_ref()
                .map(|note| shorten(note, 114))
                .unwrap_or_default()
        );
        let body = if t.confirm {
            let list = t
                .choices
                .iter()
                .filter(|c| c.selected)
                .map(|c| c.name.as_str())
                .collect::<Vec<_>>()
                .join("\n");
            let task = if repair { "repair" } else { "implementation" };
            let suffix = if n == 1 { "" } else { "s" };
            format!("Start {n} {task} job{suffix}?\n\n{list}\n\n{context}")
        } else if repair
            || job.subject.is_none()
            || t.request().report_from.is_some()
            || t.request().rule_index.is_some()
            || t.request().instruction.is_some()
        {
            format!(
                "{}   /   {} requirements\n\n{context}\n\nEach owner reads the same input and proposes changes in its own area. Review each proposal in Runs.",
                current.name, current.requirements
            )
        } else {
            format!(
                "{}    /    {} requirements\n\nEach selected module gets its own worker. All use the same approved version and brief.\n\nUse L3 in Codex for a single assignment with a voice instruction.",
                current.name, current.requirements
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
                &format!("SPEC R{:03}    /    WORKING VERSION", job.revision),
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
