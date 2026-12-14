//! Read a stable run by its server id, even if another worker finishes first.
use super::*;
use station::work::{Decision, Report as Details};

mod summary;

#[derive(Default)]
pub struct Reader {
    pub report: Option<Details>,
    pub tab: usize,
    pub scroll: f32,
    pub lines: Vec<String>,
    pub headings: Vec<usize>,
    pub prose: bool,
    pub confirm: Option<Decision>,
    pub loading: bool,
    pub error: Option<String>,
    pub picker: Option<usize>,
    files: Vec<usize>,
    saw_diff: bool,
}
pub const TABS: [&str; 3] = ["Summary", "Changes", "Input"];
pub const WIDTH: usize = 105;

impl Reader {
    pub fn open(&mut self, report: Details) {
        self.loading = false;
        self.report = Some(report);
        self.reflow();
    }
    fn reflow(&mut self) {
        self.lines.clear();
        self.files.clear();
        self.headings.clear();
        self.prose = false;
        let Some(r) = &self.report else {
            return;
        };
        if self.tab == 0 && r.run.job.task.agent() && !r.message.trim().is_empty() {
            self.prose = true;
            (self.lines, self.headings) = summary::render(r, self.saw_diff);
            return;
        }
        let text = match self.tab {
            0 if r.message.trim().is_empty() => r.run.activity.clone(),
            0 => r.message.clone(),
            1 => {
                self.saw_diff |= r.run.status == Status::Proposed;
                r.diff.clone()
            }
            _ => r.prompt.clone(),
        };
        for (n, line) in text.lines().enumerate() {
            // Allow a web or desktop upgrade while an older server finishes its runs.
            let boundary = if r.sections.is_empty() {
                line.starts_with("--- ")
            } else {
                r.sections
                    .get(self.files.len())
                    .is_some_and(|f| f.line == n)
            };
            if self.tab == 1 && boundary {
                self.files.push(self.lines.len());
            }
            if line.is_empty() {
                self.lines.push(String::new());
                continue;
            }
            for chunk in line
                .replace('\t', "    ")
                .chars()
                .collect::<Vec<_>>()
                .chunks(WIDTH)
            {
                self.lines.push(chunk.iter().collect());
            }
        }
        if self.lines.is_empty() {
            self.lines.push(
                if self.tab == 1 {
                    "No file changes."
                } else {
                    "No agent input for this operation."
                }
                .into(),
            );
        }
    }
    pub fn current_file(&self) -> Option<usize> {
        let report = self.report.as_ref()?;
        if self.files.len() != report.run.files.len() {
            return None;
        }
        self.files
            .partition_point(|&line| line <= self.scroll as usize)
            .checked_sub(1)
    }
    pub fn can_apply(&self) -> bool {
        self.saw_diff
            && self
                .report
                .as_ref()
                .is_some_and(|r| r.run.status == Status::Proposed)
    }
    pub fn follow_up(&self) -> Option<(Task, &str)> {
        let run = &self.report.as_ref()?.run;
        if self.tab != 0
            || self.loading
            || self.confirm.is_some()
            || !matches!(run.status, Status::Failed | Status::Succeeded)
        {
            return None;
        }
        let task = match run.job.task {
            Task::Research if run.status == Status::Succeeded => Task::Implement,
            Task::Images
            | Task::Test
            | Task::TestSchema
            | Task::TestApi
            | Task::TestWorker
            | Task::TestPublic
            | Task::Browser
            | Task::Build
            | Task::Upgrade
            | Task::Logs
            | Task::Review => Task::Repair,
            _ => return None,
        };
        Some((task, run.id.as_str()))
    }
    pub fn alternative(&self) -> Option<Decision> {
        let r = &self.report.as_ref()?.run;
        match r.status {
            Status::Running if r.job.task.agent() => Some(Decision::Cancel),
            Status::Proposed => Some(Decision::Reject),
            _ => None,
        }
    }
    fn input(&mut self, p: &Pad, dt: f32) -> Option<Decision> {
        if self.loading {
            return None;
        }
        if self.confirm.is_some() {
            return if p.cross { self.confirm.take() } else { None };
        }
        if let Some(row) = self.picker {
            if p.cross {
                self.scroll = self.files[row] as f32;
                self.picker = None;
            } else if p.triangle {
                self.picker = None;
            } else if p.x != 0 {
                self.picker =
                    Some((row as i32 + p.x * 10).clamp(0, self.files.len() as i32 - 1) as usize);
            } else if p.y != 0 {
                self.picker = Some((row as i32 + p.y).rem_euclid(self.files.len() as i32) as usize);
            }
            return None;
        }
        if p.triangle {
            self.picker = self.current_file();
            return None;
        }
        if p.x != 0 {
            self.tab = (self.tab as i32 + p.x).rem_euclid(TABS.len() as i32) as usize;
            self.scroll = 0.;
            self.reflow();
        } else if p.cycle != 0 && (!self.files.is_empty() || self.headings.len() > 1) {
            let i = self.scroll as usize;
            let marks = if self.prose {
                &self.headings
            } else {
                &self.files
            };
            let target = if p.cycle > 0 {
                marks.iter().find(|&&row| row > i).or(marks.first())
            } else {
                marks.iter().rev().find(|&&row| row < i).or(marks.last())
            };
            self.scroll = target.copied().unwrap_or(0) as f32;
        } else {
            self.scroll =
                (self.scroll + p.y as f32 * 12. - p.left.y * 38. * dt - p.right.y * 320. * dt)
                    .clamp(0., self.lines.len().saturating_sub(1) as f32);
        }
        self.confirm = if p.cross && self.can_apply() {
            Some(Decision::Apply)
        } else if p.square {
            self.alternative()
        } else {
            None
        };
        None
    }
}

#[derive(Default)]
pub(super) struct Review {
    details: Option<Reply<Details>>,
    decision: Option<Reply<()>>,
}

impl Review {
    pub(super) fn show(&mut self, panel: &mut Panel, id: &str) {
        panel.reader = Some(Reader {
            loading: true,
            ..default()
        });
        self.details = Some(send(
            ehttp::Request::get(format!("{}/api/work/{id}", link::base())),
            |b| serde_json::from_slice(b).map_err(|_| "Invalid run details".into()),
        ));
    }
    pub(super) fn poll(&mut self, panel: &mut Panel, sync: &mut SyncState) -> bool {
        if let Some(Ok(reply)) = self.decision.as_ref().map(Receiver::try_recv) {
            self.decision = None;
            panel.busy = false;
            match reply {
                Ok(()) => {
                    panel.reader = None;
                    sync.show("Decision saved");
                }
                Err(e) => {
                    if let Some(r) = &mut panel.reader {
                        r.error = Some(e.clone());
                        r.loading = false;
                    }
                    sync.show(e);
                }
            }
            return true;
        }
        if let Some(Ok(reply)) = self.details.as_ref().map(Receiver::try_recv) {
            self.details = None;
            if let Some(r) = &mut panel.reader {
                match reply {
                    Ok(report) => r.open(report),
                    Err(e) => {
                        r.loading = false;
                        r.error = Some(e);
                    }
                }
            }
        }
        false
    }
    pub(super) fn update(&mut self, panel: &mut Panel) {
        let Some(reader) = &mut panel.reader else {
            return;
        };
        let Some(report) = &mut reader.report else {
            return;
        };
        let Some(current) = panel.board.runs.iter().find(|r| r.id == report.run.id) else {
            return;
        };
        report.run.elapsed = current.elapsed;
        if current.status != report.run.status && self.decision.is_none() {
            let id = current.id.clone();
            self.show(panel, &id);
        } else if current.activity != report.run.activity && report.run.status == Status::Running {
            report.run.activity = current.activity.clone();
            if reader.tab == 0 {
                reader.reflow();
            }
        }
    }
}

impl Jobs {
    pub fn read(&mut self, d: &mut desk::Desk, s: &Station, p: &Pad, dt: f32) {
        let panel = &mut d.panel;
        let Some(reader) = &mut panel.reader else {
            return;
        };
        if panel.busy {
            return;
        }
        if !p.connected || p.circle || p.options {
            if reader.picker.take().is_some() {
                return;
            }
            if reader.confirm.take().is_none() && (p.circle || p.options) {
                panel.reader = None;
                self.review.details = None;
            }
            return;
        }
        if p.triangle
            && let Some((task, id)) = reader.follow_up()
        {
            let id = id.to_owned();
            panel.reader = None;
            panel.error = None;
            panel.tab = Tab::Codex;
            d.row = panel.tasks().iter().position(|t| *t == task).unwrap();
            panel.select(d.row, s.revision, d.scope);
            if let Some(request) = &mut panel.pending {
                request.report_from = Some(id);
            }
            return;
        }
        if let Some(decision) = reader.input(p, dt)
            && let Some(r) = &reader.report
        {
            panel.busy = true;
            reader.loading = true;
            self.review.decision = Some(send(
                link::post(
                    &format!("/api/work/{}", r.run.id),
                    serde_json::to_vec(&decision).unwrap(),
                ),
                |_| Ok(()),
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn report(status: Status) -> Details {
        Details {
            run: station::work::Run {
                elapsed: 65,
                source: None,
                id: "run".into(),
                job: Job {
                    revision: 1,
                    task: Task::Implement,
                    subject: None,
                    module: None,
                    model: "demo".into(),
                    effort: "medium".into(),
                },
                scope: "App".into(),
                status,
                activity: String::new(),
                files: vec!["a".into(), "b".into()],
            },
            message: "Review".into(),
            prompt: "Input".into(),
            sections: vec![],
            diff: format!("--- a\n+++ a\n+{}\n--- b\n+++ b\n", "★".repeat(190)),
        }
    }
    #[test]
    fn next_proposal_skips_active_and_finished_jobs_and_wraps() {
        let mut d = desk::Desk::default();
        let mut jobs = Jobs::default();
        let city = Station::workspace();
        let pad = Pad {
            square: true,
            cross: true,
            ..default()
        };
        d.panel.tab = Tab::Runs;
        assert_eq!(d.panel.next_proposal(0), None);
        d.panel.board.runs = vec![
            report(Status::Proposed).run,
            report(Status::Running).run,
            report(Status::Applied).run,
            report(Status::Proposed).run,
        ];
        jobs.action(&mut d, &city, &pad);
        assert_eq!(d.row, 3);
        jobs.action(&mut d, &city, &pad);
        assert_eq!(d.row, 0);
        assert!(d.panel.reader.is_none() && d.panel.pending.is_none());
    }
    #[test]
    fn station_badges_include_their_modules_and_exclude_project_work() {
        let mut panel = Panel::default();
        let mut module = report(Status::Running).run;
        module.job.subject = Some(2);
        module.job.module = Some("Notes".into());
        let mut service = report(Status::Proposed).run;
        service.job.subject = Some(2);
        panel.board.runs = vec![
            module,
            service,
            report(Status::Running).run,
            report(Status::Applied).run,
        ];
        assert_eq!(panel.counts(), (2, 1));
        assert_eq!(panel.counts_for(Some(2)), (1, 1));
        assert_eq!(panel.counts_for(Some(3)), (0, 0));
    }
    #[test]
    fn summary_navigation_preserves_the_original_input_and_changes() {
        let mut r = Reader::default();
        let mut draft = report(Status::Proposed);
        draft.message = "# Overview\n\nFirst paragraph\n## Next steps\n- Verify".into();
        draft.run.activity = "# Overview".into();
        r.open(draft.clone());
        assert_eq!(
            r.lines.iter().filter(|s| s.as_str() == "Overview").count(),
            1
        );
        r.input(
            &Pad {
                cycle: 1,
                ..default()
            },
            0.,
        );
        assert_eq!(r.lines[r.scroll as usize], "Next steps");
        assert!(!r.can_apply() && r.current_file().is_none());
        assert_eq!(r.report.as_ref().unwrap().message, draft.message);
        r.input(&Pad { x: 1, ..default() }, 0.);
        assert!(r.can_apply() && !r.prose && r.headings.is_empty());
        r.input(&Pad { x: 1, ..default() }, 0.);
        assert_eq!(r.lines, [draft.prompt]);
    }
    #[test]
    fn cross_requires_viewing_the_patch_and_separate_confirmation() {
        let mut r = Reader::default();
        r.open(report(Status::Proposed));
        assert_eq!(r.report.as_ref().unwrap().run.duration(), "01:05");
        let x = Pad {
            cross: true,
            ..default()
        };
        assert!(r.input(&x, 0.).is_none() && r.confirm.is_none());
        r.input(&Pad { x: 1, ..default() }, 0.);
        assert!(r.can_apply());
        assert_eq!(r.lines[2].chars().count(), WIDTH);
        r.input(
            &Pad {
                cycle: 1,
                ..default()
            },
            0.,
        );
        assert_eq!(r.lines[r.scroll as usize], "--- b");
        assert!(r.input(&x, 0.).is_none());
        assert!(matches!(r.input(&x, 0.), Some(Decision::Apply)));
    }
    #[test]
    fn jump_to_the_indexed_file_after_wrapping_without_accepting_or_declining() {
        let mut r = Reader::default();
        let mut data = report(Status::Proposed);
        data.diff.insert_str(12, "--- a comment\n");
        data.sections = [("a", 0), ("b", 4)]
            .into_iter()
            .map(|(name, line)| station::work::Delta {
                path: name.into(),
                line,
                added: 1,
                removed: 0,
            })
            .collect();
        r.open(data);
        let toggle = Pad {
            triangle: true,
            ..default()
        };
        r.input(&toggle, 0.);
        assert!(r.picker.is_none());
        r.input(&Pad { x: 1, ..default() }, 0.);
        r.input(&toggle, 0.);
        assert_eq!(r.picker, Some(0));
        r.input(
            &Pad {
                x: 1,
                square: true,
                ..default()
            },
            0.,
        );
        assert_eq!(r.picker, Some(1));
        r.input(
            &Pad {
                cross: true,
                ..default()
            },
            0.,
        );
        assert_eq!(r.lines[r.scroll as usize], "--- b");
        assert_eq!(r.current_file(), Some(1));
        assert!(r.picker.is_none() && r.confirm.is_none());
    }
    #[test]
    fn preparing_a_repair_keeps_the_chosen_module_and_requires_confirmation() {
        let mut d = desk::Desk::default();
        let mut jobs = Jobs::default();
        let s = Station::workspace();
        d.scope = Some(2);
        d.panel.module = Some("Editor".into());
        d.panel.update(Board {
            models: vec![Model {
                id: "model".into(),
                efforts: vec!["medium".into()],
            }],
            ..default()
        });
        let mut check = report(Status::Failed);
        check.run.job.task = Task::Images;
        check.run.id = "00000000-0000-0000-0000-000000000003".into();
        let mut r = Reader::default();
        r.open(check.clone());
        d.panel.reader = Some(r);
        jobs.read(
            &mut d,
            &s,
            &Pad {
                connected: true,
                triangle: true,
                cross: true,
                ..default()
            },
            0.,
        );
        let pending = d.panel.pending.as_ref().unwrap();
        assert_eq!(pending.job.task, Task::Repair);
        assert_eq!(pending.job.subject, Some(2));
        assert_eq!(pending.job.module.as_deref(), Some("Editor"));
        assert_eq!(pending.report_from.as_ref(), Some(&check.run.id));
        assert!(jobs.launched.is_none() && d.panel.reader.is_none());
        let mut r = Reader::default();
        r.open(report(Status::Proposed));
        assert!(r.follow_up().is_none());
    }
    #[test]
    fn only_completed_research_can_seed_an_implementation() {
        for status in [Status::Running, Status::Failed, Status::Succeeded] {
            let mut r = Reader::default();
            let mut check = report(status);
            check.run.job.task = Task::Research;
            r.open(check.clone());
            assert_eq!(
                r.follow_up(),
                (status == Status::Succeeded).then_some((Task::Implement, check.run.id.as_str()))
            );
            r.tab = 1;
            assert!(r.follow_up().is_none());
        }
    }
    #[test]
    fn docker_operations_cannot_be_canceled() {
        let mut r = Reader::default();
        let mut test = report(Status::Running);
        test.run.job.task = Task::Test;
        r.open(test);
        assert!(r.alternative().is_none());
        assert!(!r.can_apply());
    }
}
