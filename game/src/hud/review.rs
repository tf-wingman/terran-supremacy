use super::*;
use crate::deck::jobs::review::{Reader, TABS, Verification};
use station::work::{Decision, Status, Task};

impl Glass {
    pub(super) fn review(&self, r: &Reader, revision: i64, board: &station::work::Board) {
        let w = 1100.;
        let h = self.h - 191.;
        let x = (self.w - w) * 0.5;
        let y = 114.;
        self.pane(x, y, w, h);
        if r.loading || r.report.is_none() {
            self.text(
                x + 28.,
                y + 42.,
                A::LEFT_CENTER,
                &shorten(r.error.as_deref().unwrap_or("Waiting for station…"), 86),
                19.,
                WHITE,
            );
            self.legend(&[("O", "Back")]);
            return;
        }
        let run = &r.report.as_ref().unwrap().run;
        let title = format!("{}   /   {}", run.label(), shorten(&run.scope, 28));
        self.text(x + 26., y + 37., A::LEFT_CENTER, &title, 24., WHITE);
        let tail = if run.job.task.agent() {
            format!("{}   /   {}", run.job.model, run.job.effort)
        } else {
            "DOCKER".into()
        };
        let tag = format!(
            "R{:03}   /   {}   /   {}   /   {}",
            run.job.revision,
            run.status.name().to_uppercase(),
            run.duration(),
            tail
        );
        self.text(
            x + w - 86.,
            y + 37.,
            A::RIGHT_CENTER,
            &tag,
            14.,
            if run.job.revision == revision {
                AMBER
            } else {
                ROSE
            },
        );
        let pitch = 27.;
        let visible = ((h - 130.) / pitch).floor() as usize;
        if let Some(source) = &run.source {
            let matches = source == &board.source;
            let tag = if board.newer_draft(run) {
                "EARLIER DRAFT"
            } else if run.job.task == Task::TryApp {
                if board
                    .browser_trial()
                    .is_some_and(|trial| trial.id == run.id)
                {
                    &board.trial_address
                } else {
                    "BROWSER TRIAL"
                }
            } else if run.trial.is_some() && run.job.task == Task::Review {
                "PROPOSAL REVIEW"
            } else if run.trial.is_some() && run.job.task == Task::Repair {
                "REVISION"
            } else if run.trial.is_some() {
                "PROPOSAL TEST"
            } else if matches {
                "CURRENT INPUT"
            } else {
                "EARLIER INPUT"
            };
            self.text(
                x + w - 246.,
                y + 84.,
                A::RIGHT_CENTER,
                tag,
                14.,
                if matches { MINT } else { GOLD },
            );
        }
        let start = r.scroll as usize;
        for (i, tab) in TABS.iter().enumerate() {
            let a = x + 25. + i as f32 * 130.;
            self.text(
                a,
                y + 84.,
                A::LEFT_CENTER,
                tab,
                18.,
                if i == r.tab { AMBER } else { GREY },
            );
            if i == r.tab {
                self.line([a, y + 101.], [a + 96., y + 101.], 2., AMBER);
            }
        }
        self.text(
            x + w - 33.,
            y + 84.,
            A::RIGHT_CENTER,
            &format!(
                "{}–{}   /   {}",
                start + 1,
                (start + visible).min(r.lines.len()),
                r.lines.len()
            ),
            14.,
            GREY,
        );
        let font = FontId::proportional(19. * self.k);
        for (n, line) in r.lines.iter().skip(start).take(visible).enumerate() {
            let top = y + 120. + n as f32 * pitch;
            let pos = self.at(x + 32., top);
            let heading = r.headings.binary_search(&(start + n)).is_ok();
            if heading {
                self.box_at(x + 16., top, 3., 19., AMBER);
            }
            self.p.text(
                pos,
                A::LEFT_TOP,
                line,
                font.clone(),
                if heading { AMBER } else { WHITE },
            );
        }
        let mut legend = vec![("D-PAD", "Page / tab"), ("LS", "Scroll"), ("RS", "Fast")];
        if r.headings.len() > 1 {
            legend.push(("L1 R1", "Section"));
        }
        if let Some((task, _)) = r.follow_up() {
            if task == Task::Test {
                legend.push(("L3", "Ask reviewer"));
                if !board.trial_address.is_empty() {
                    legend.push(("R3", "Try in browser"));
                }
            }
            legend.push((
                "T",
                if task == Task::Test {
                    "Test proposal"
                } else if task == Task::Implement {
                    "Use research"
                } else if run.trial.is_some() {
                    "Use report"
                } else {
                    "Prepare repair"
                },
            ));
        }
        if r.proposal_row(board).is_some() {
            legend.push(("X", "Open proposal"));
        }
        if r.can_apply() {
            legend.push(("X", "Apply"));
        }
        if let Some(decision) = r.alternative() {
            legend.push((
                "S",
                if matches!(decision, Decision::Cancel) {
                    "Cancel job"
                } else {
                    "Decline"
                },
            ));
        }
        legend.push(("O", "Back"));
        if let Some(decision) = r.confirm {
            let question = match decision {
                Decision::Apply => {
                    if board.newer_draft(run) {
                        "A newer draft is waiting. Apply this earlier version anyway?"
                    } else if r.has_result(Verification::Current(Status::Failed)) {
                        "A check failed. Apply this proposal anyway?"
                    } else if r.has_result(Verification::Current(Status::Running)) {
                        "Checks are still running. Apply this proposal anyway?"
                    } else if r.has_result(Verification::Earlier) {
                        "The test is out of date. Apply anyway?"
                    } else if run.job.revision == revision {
                        "Apply the proposed changes to the workspace?"
                    } else {
                        "The station has changed. Apply this earlier proposal?"
                    }
                }
                Decision::Reject => "Decline this proposal?",
                Decision::Cancel => "Stop this Codex worker?",
            };
            self.box_at(x + 1., y + h - 94., w - 2., 84., BASE);
            self.text(x + 27., y + h - 52., A::LEFT_CENTER, question, 23., AMBER);
            self.legend(&[("X", "Confirm"), ("O", "Back")]);
        } else {
            self.legend(&legend);
        }
    }
}
