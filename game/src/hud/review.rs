use super::*;
use crate::deck::jobs::review::{Reader, TABS};
use station::work::{Decision, Task};

fn paint_diff(line: &str) -> C {
    if line.starts_with("+++") || line.starts_with("---") {
        AMBER
    } else if line.starts_with('+') {
        MINT
    } else if line.starts_with('-') {
        ROSE
    } else if line.starts_with("@@") {
        GREY
    } else {
        WHITE
    }
}

impl Glass {
    fn changed_files(&self, r: &Reader, row: usize, x: f32, y: f32, h: f32) {
        let report = r.report.as_ref().unwrap();
        let count = ((h - 153.) / 34.).floor().max(1.) as usize;
        let start = row
            .saturating_sub(count / 2)
            .min(report.run.files.len().saturating_sub(count));
        self.text(
            x + 26.,
            y + 85.,
            A::LEFT_CENTER,
            "CHANGED FILES",
            16.,
            AMBER,
        );
        self.text(
            x + 1064.,
            y + 85.,
            A::RIGHT_CENTER,
            &format!("{}   /   {}", row + 1, report.run.files.len()),
            16.,
            GREY,
        );
        for (i, path) in report.run.files.iter().enumerate().skip(start).take(count) {
            let at = y + 131. + (i - start) as f32 * 34.;
            let selected = row == i;
            if selected {
                self.box_at(x + 16., at - 16., 1068., 32., AMBER);
            }
            let label = if path.chars().count() > 85 {
                format!(
                    "…{}",
                    path.chars()
                        .skip(path.chars().count() - 84)
                        .collect::<String>()
                )
            } else {
                path.clone()
            };
            self.text(
                x + 29.,
                at,
                A::LEFT_CENTER,
                &label,
                16.,
                if selected { BASE } else { WHITE },
            );
            if let Some(section) = report.sections.get(i) {
                self.text(
                    x + 976.,
                    at,
                    A::RIGHT_CENTER,
                    &format!("+{}", section.added),
                    16.,
                    if selected { BASE } else { MINT },
                );
                self.text(
                    x + 1064.,
                    at,
                    A::RIGHT_CENTER,
                    &format!("-{}", section.removed),
                    16.,
                    if selected { BASE } else { ROSE },
                );
            }
        }
        self.legend(&[
            ("UP DOWN", "File"),
            ("LEFT RIGHT", "Jump 10"),
            ("X", "View change"),
            ("O", "Back"),
        ]);
    }

    pub(super) fn review(&self, r: &Reader, revision: i64, current: &str) {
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
        let title = format!("{}   /   {}", run.job.task.name(), shorten(&run.scope, 28));
        self.text(x + 26., y + 37., A::LEFT_CENTER, &title, 24., WHITE);
        let tail = if run.status == station::work::Status::Running || run.files.is_empty() {
            if run.job.task.agent() {
                format!("{}   /   {}", run.job.model, run.job.effort)
            } else {
                "DOCKER".into()
            }
        } else {
            format!("{} FILES", run.files.len())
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
        if let Some(row) = r.picker {
            self.changed_files(r, row, x, y, h);
            return;
        }
        let offset = if let Some(i) = r.current_file() {
            self.text(
                x + 26.,
                y + 131.,
                A::LEFT_CENTER,
                &format!(
                    "{} / {}     {}",
                    i + 1,
                    run.files.len(),
                    shorten(&run.files[i], 90)
                ),
                15.,
                AMBER,
            );
            36.
        } else {
            0.
        };
        let pitch = if r.prose { 23. } else { 20. };
        let visible = ((h - 130. - offset) / pitch).floor() as usize;
        if let Some(source) = &run.source {
            let matches = source == current;
            let tag = if matches {
                "CURRENT INPUT"
            } else {
                "EARLIER INPUT"
            };
            let short: String = source.chars().take(12).collect();
            self.text(
                x + w - 246.,
                y + 84.,
                A::RIGHT_CENTER,
                &format!("{tag}   /   {short}"),
                14.,
                if matches { MINT } else { GOLD },
            );
        }
        let start = if offset > 0. || r.prose {
            r.scroll as usize
        } else {
            (r.scroll as usize).min(r.lines.len().saturating_sub(visible))
        };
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
        let font = FontId::monospace(if r.prose { 17. } else { 15.5 } * self.k);
        for (n, line) in r.lines.iter().skip(start).take(visible).enumerate() {
            let top = y + 117. + offset + n as f32 * pitch;
            let pos = self.at(x + 26., top);
            let heading = r.headings.binary_search(&(start + n)).is_ok();
            if heading {
                self.box_at(x + 16., top, 3., 19., AMBER);
            }
            self.p.text(
                pos,
                A::LEFT_TOP,
                line,
                font.clone(),
                if r.tab == 1 {
                    paint_diff(line)
                } else if heading {
                    AMBER
                } else {
                    WHITE
                },
            );
        }
        let mut legend = vec![("D-PAD", "Page / tab"), ("LS", "Scroll"), ("RS", "Fast")];
        if r.current_file().is_some() {
            legend.push(("L1 R1", "File"));
            legend.push(("T", "Files"));
        } else if r.headings.len() > 1 {
            legend.push(("L1 R1", "Section"));
        }
        if let Some((task, _)) = r.follow_up() {
            legend.push((
                "T",
                if task == Task::Implement {
                    "Use research"
                } else {
                    "Prepare repair"
                },
            ));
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
                    if run.job.revision == revision {
                        "Apply the proposed changes to the workspace?"
                    } else {
                        "The station has changed. Apply this earlier proposal?"
                    }
                }
                Decision::Reject => "Decline the proposed files?",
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
