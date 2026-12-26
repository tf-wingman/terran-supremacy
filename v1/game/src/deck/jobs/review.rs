//! Read a stable run by its server id, even if another worker finishes first.
use super::*;
use station::work::{Decision, Report as Details};

mod summary;
pub(crate) use summary::outcome;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Verification {
    Current(Status),
    Earlier,
}

#[derive(Default)]
pub struct Reader {
    pub report: Option<Details>,
    pub tab: usize,
    pub scroll: f32,
    pub lines: Vec<String>,
    pub headings: Vec<usize>,
    pub confirm: Option<Decision>,
    pub loading: bool,
    pub verification: Option<Verification>,
    focused: Vec<(Task, Verification)>,
    pub error: Option<String>,
}
const TABS: [&str; 3] = ["Outcome", "Impact", "Try this"];

impl Reader {
    pub fn tabs(&self) -> &'static [&'static str] {
        if self
            .report
            .as_ref()
            .and_then(|r| r.card.as_ref())
            .is_some_and(|card| card.findings.iter().any(|f| !f.steps.is_empty()))
        {
            &TABS
        } else {
            &TABS[..2]
        }
    }

    pub fn open(&mut self, report: Details) {
        self.loading = false;
        self.report = Some(report);
        self.tab %= self.tabs().len();
        self.reflow();
    }
    fn reflow(&mut self) {
        if let Some(r) = &self.report {
            (self.lines, self.headings) =
                summary::render(r, self.tab, self.verification, &self.focused);
        }
    }
    fn track_trial(&mut self, board: &Board, revision: i64) {
        let Some(r) = self
            .report
            .as_ref()
            .filter(|r| r.run.status == Status::Proposed)
        else {
            return;
        };
        let mut full = None;
        let mut focused = Vec::new();
        // Newest first. A passing full run supersedes older individual checks.
        for run in &board.runs {
            let task = run.job.task;
            let Some(trial) = &run.trial else { continue };
            if !task.disposable() || trial.proposal != r.run.id {
                continue;
            }
            let result = if trial.base == board.source && run.job.revision == revision {
                Verification::Current(run.status)
            } else {
                Verification::Earlier
            };
            if task == Task::Test {
                if full.is_none() {
                    full = Some(result);
                    if result == Verification::Current(Status::Succeeded) {
                        break;
                    }
                }
            } else if !focused.iter().any(|(t, _)| *t == task) {
                focused.push((task, result));
            }
        }
        if full != self.verification || focused != self.focused {
            self.verification = full;
            self.focused = focused;
            self.confirm = None;
            self.reflow();
        }
    }
    pub fn has_result(&self, result: Verification) -> bool {
        self.verification == Some(result) || self.focused.iter().any(|(_, state)| *state == result)
    }
    pub fn can_apply(&self) -> bool {
        self.tab == 1
            && self
                .report
                .as_ref()
                .is_some_and(|r| r.run.status == Status::Proposed)
    }
    /// Only switch screens. Choosing a report never authorizes its proposal.
    pub fn proposal_row(&self, board: &Board) -> Option<usize> {
        let run = &self.report.as_ref()?.run;
        if self.loading || self.confirm.is_some() || !run.job.task.accepts_proposal() {
            return None;
        }
        let trial = run.trial.as_ref()?;
        board.runs.iter().position(|r| r.id == trial.proposal)
    }
    pub fn follow_up(&self) -> Option<(Task, &str)> {
        let run = &self.report.as_ref()?.run;
        if run.status == Status::Proposed && !self.loading && self.confirm.is_none() {
            return Some((Task::Test, &run.id));
        }
        if self.tab == 1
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
            | Task::TryApp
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
        if p.x != 0 {
            self.tab = (self.tab as i32 + p.x).rem_euclid(self.tabs().len() as i32) as usize;
            self.scroll = 0.;
            self.reflow();
        } else if p.cycle != 0 && self.headings.len() > 1 {
            let i = self.scroll as usize;
            let marks = &self.headings;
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
        } else if current.phase != report.run.phase && report.run.status == Status::Running {
            report.run.phase = current.phase;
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
        reader.track_trial(&panel.board, s.revision);
        if !p.connected || p.circle || p.options {
            if reader.confirm.take().is_none() && (p.circle || p.options) {
                panel.reader = None;
                self.review.details = None;
            }
            return;
        }
        if p.cross
            && let Some(row) = reader.proposal_row(&panel.board)
        {
            let id = panel.board.runs[row].id.clone();
            d.row = row;
            self.review.show(panel, &id);
            return;
        }
        if (p.triangle || p.center || (p.detail && !panel.board.trial_address.is_empty()))
            && let Some((mut task, id)) = reader.follow_up()
            && (p.triangle || task == Task::Test)
        {
            if p.detail && task == Task::Test && !panel.board.trial_address.is_empty() {
                task = Task::TryApp;
            } else if p.center && task == Task::Test {
                task = Task::Review;
            }
            let id = id.to_owned();
            // A proposal review belongs to its originating team even when
            // opened from a different service's workbench.
            let revision = reader
                .report
                .as_ref()
                .filter(|_| task == Task::Repair)
                .and_then(|r| r.run.trial.as_ref())
                .and_then(|trial| panel.board.runs.iter().find(|r| r.id == trial.proposal))
                .filter(|r| {
                    r.status == Status::Proposed
                        && matches!(r.job.task, Task::Implement | Task::Repair)
                })
                .map(|r| r.job.clone());
            if let Some(parent) = &revision {
                d.scope = parent.subject;
                panel.module = parent.module.clone();
                panel.route = parent.route;
            }
            panel.reader = None;
            panel.error = None;
            panel.tab = if matches!(task, Task::Test | Task::TryApp) {
                Tab::Docker
            } else {
                Tab::Codex
            };
            d.row = panel.tasks().iter().position(|t| *t == task).unwrap();
            panel.select(d.row, s.revision, d.scope);
            if task == Task::Review
                && let Some(request) = &mut panel.pending
            {
                request.job.subject = None;
                request.job.module = None;
                request.job.route = None;
            }
            if let Some(request) = &mut panel.pending {
                request.report_from = Some(id);
                request.revise = revision.is_some();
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
            checks: vec![],
            card: None,
            run: station::work::Run {
                trial: None,
                elapsed: 65,
                source: None,
                id: "run".into(),
                job: Job {
                    revision: 1,
                    task: Task::Implement,
                    subject: None,
                    route: None,
                    module: None,
                    model: "demo".into(),
                    effort: "medium".into(),
                },
                scope: "App".into(),
                status,
                phase: None,
                impact: default(),
            },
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
    fn count_and_visit_the_newest_pending_revision_for_each_proposal() {
        let mut p = Panel::default();
        let mut first = report(Status::Proposed).run;
        first.id = "original".into();
        first.job.subject = Some(7);
        let revise = |run: &station::work::Run, id: &str| {
            let mut next = run.clone();
            next.job.task = Task::Repair;
            next.id = id.into();
            next.trial = Some(station::work::Trial {
                proposal: run.id.clone(),
                base: "start".into(),
            });
            next
        };
        let middle = revise(&first, "second");
        let last = revise(&middle, "third");
        let mut independent = report(Status::Proposed).run;
        independent.id = "unrelated".into();
        independent.job.subject = Some(9);
        p.board.runs = vec![last, independent, middle, first];
        assert_eq!(p.counts(), (0, 2));
        assert_eq!(p.counts_for(Some(7)), (0, 1));
        assert_eq!(p.next_proposal(1), Some(0));
        p.board.runs[0].status = Status::Rejected;
        assert_eq!(p.next_proposal(1), Some(2));
        p.board.runs[2].status = Status::Failed;
        assert_eq!(p.next_proposal(1), Some(3));
        assert_eq!(p.counts_for(Some(9)), (0, 1));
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
    fn no_review_tab_renders_raw_messages_paths_prompts_or_diffs() {
        for status in [
            Status::Proposed,
            Status::Running,
            Status::Failed,
            Status::Succeeded,
        ] {
            for task in [Task::Implement, Task::Test, Task::Research, Task::Logs] {
                let mut r = Reader::default();
                let mut draft = report(status);
                draft.run.job.task = task;
                // A previous server may still include all of these fields.
                let mut old = serde_json::to_value(draft).unwrap();
                old["run"]["files"] = serde_json::json!(["frontend/SECRET.ts"]);
                old["run"]["activity"] = "SECRET".into();
                for key in ["message", "prompt", "diff", "sections"] {
                    old[key] = "SECRET".into();
                }
                r.open(serde_json::from_value(old).unwrap());
                for _ in 0..TABS.len() {
                    assert!(!r.lines.is_empty() && !r.lines.join(" ").contains("SECRET"));
                    r.input(&Pad { x: 1, ..default() }, 0.);
                }
            }
        }
    }
    #[test]
    fn review_separates_the_assessment_from_test_results() {
        let mut r = Reader::default();
        let mut draft = report(Status::Succeeded);
        draft.run.job.task = Task::Review;
        draft.card = station::work::briefing::Card::from_reply(
            r#"{"card":{"advice":"Revise","coverage":"Weakened","teams":["Web"],"findings":[{"topic":"Privacy","moment":"Undo","assessment":"Concern"}]},"handoff":"PRIVATE"}"#,
        );
        r.open(draft);
        let text = r.lines.join(" ");
        for visible in [
            "Agent assessment",
            "Private content",
            "On undo or redo",
            "weakened",
            "Web",
        ] {
            assert!(text.contains(visible), "{visible}");
        }
        assert!(!text.contains("PRIVATE") && !text.contains("Passed"));
    }
    #[test]
    fn suggested_browser_steps_are_separate_from_verified_results_and_approval() {
        let mut r = Reader::default();
        let mut draft = report(Status::Proposed);
        draft.card = station::work::briefing::Card::from_reply(
            r#"{"card":{"advice":"Revise","coverage":"Missing","teams":["Web"],"findings":[{"topic":"History","moment":"Undo","assessment":"Concern","steps":["OpenShared","Undo"],"effect":"InvalidUndo"}]},"handoff":"SECRET"}"#,
        );
        r.open(draft);
        assert_eq!(r.tabs().len(), 3);
        r.input(&Pad { x: -1, ..default() }, 0.);
        let visible = r.lines.join(" ");
        assert!(visible.contains("1. Open a shared document") && visible.contains("2. Undo"));
        assert!(visible.contains("Watch for") && !visible.contains("SECRET"));
        assert!(!r.can_apply());
        r.open(report(Status::Succeeded));
        assert_eq!(r.tabs().len(), 2);
        assert_eq!(r.tab, 0);
    }

    #[test]
    fn impact_is_required_and_confirmed_separately() {
        let mut r = Reader::default();
        let mut details = report(Status::Proposed);
        details.run.impact.services = vec![Role::Web, Role::Postgres];
        r.open(details);
        let x = Pad {
            cross: true,
            ..default()
        };
        assert!(r.input(&x, 0.).is_none() && r.confirm.is_none());
        r.input(&Pad { x: 1, ..default() }, 0.);
        assert!(r.can_apply());
        assert_eq!(r.lines[1], "Web    /    Postgres");
        r.input(
            &Pad {
                cycle: 1,
                ..default()
            },
            0.,
        );
        assert_eq!(r.lines[r.scroll as usize], "Stored data");
        assert!(r.input(&x, 0.).is_none());
        assert!(matches!(r.input(&x, 0.), Some(Decision::Apply)));
    }
    #[test]
    fn open_the_exact_proposal_behind_a_review_trial_or_test() {
        let mut reader = Reader::default();
        let mut board = Board::default();
        let mut sibling = report(Status::Proposed).run;
        sibling.id = "other".into();
        board.runs = vec![sibling, report(Status::Proposed).run];
        for task in [Task::Review, Task::TryApp, Task::Browser, Task::TestWorker] {
            let mut result = report(Status::Succeeded);
            result.run.id = "check".into();
            result.run.job.task = task;
            result.run.trial = Some(station::work::Trial {
                proposal: "run".into(),
                base: "trial".into(),
            });
            reader.open(result);
            assert_eq!(reader.proposal_row(&board), Some(1));
            assert!(!reader.can_apply());
            board.runs.reverse();
            assert_eq!(reader.proposal_row(&board), Some(0));
            assert_eq!(reader.proposal_row(&Board::default()), None);
            board.runs.reverse();
            let mut revision = reader.report.take().unwrap();
            revision.run.job.task = Task::Repair;
            reader.open(revision);
            assert_eq!(reader.proposal_row(&board), None);
        }
    }
    #[test]
    fn following_a_proposal_review_prepares_a_revision_for_the_original_team() {
        let mut s = Station::workspace();
        s.apply(station::Command {
            revision: 0,
            edit: station::Edit::Dock(Role::Web),
        })
        .unwrap();
        let mut jobs = Jobs::default();
        for (state, revising) in [(Status::Proposed, true), (Status::Applied, false)] {
            let mut d = desk::Desk::default();
            let mut previous = report(state).run;
            previous.job.subject = Some(1);
            let mut review = report(Status::Succeeded);
            review.run.id = "review".into();
            review.run.job.task = Task::Review;
            review.run.trial = Some(station::work::Trial {
                proposal: previous.id.clone(),
                base: "base".into(),
            });
            let mut reader = Reader::default();
            reader.open(review);
            assert!(reader.lines.iter().all(|l| !l.contains("This test")));
            d.panel.update(Board {
                models: vec![Model {
                    id: "demo".into(),
                    efforts: vec!["medium".into()],
                }],
                runs: vec![previous],
                ..default()
            });
            d.panel.reader = Some(reader);
            jobs.read(
                &mut d,
                &s,
                &Pad {
                    connected: true,
                    triangle: true,
                    ..default()
                },
                0.,
            );
            let request = d.panel.pending.as_ref().unwrap();
            assert_eq!(request.job.task, Task::Repair);
            assert_eq!(request.job.subject, revising.then_some(1));
            assert_eq!(request.report_from.as_deref(), Some("review"));
            assert_eq!(request.revise, revising);
            assert_eq!(d.can_retarget(&s), !revising);
            assert!(jobs.launched.is_none());
        }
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
        assert_eq!(r.follow_up(), Some((Task::Test, "run")));
    }
    #[test]
    fn trying_a_proposal_uses_the_focused_draft_and_awaits_confirmation() {
        let mut jobs = Jobs::default();
        let mut d = desk::Desk::default();
        let s = Station::workspace();
        let mut proposal = report(Status::Proposed);
        proposal.run.job.subject = Some(5);
        d.panel.board.runs.push(proposal.run.clone());
        let mut reader = Reader::default();
        reader.open(proposal);
        d.panel.reader = Some(reader);
        let pad = Pad {
            connected: true,
            detail: true,
            ..default()
        };
        jobs.read(&mut d, &s, &pad, 0.);
        assert!(d.panel.pending.is_none());
        d.panel.board.trial_address = "separate".into();
        jobs.read(&mut d, &s, &pad, 0.);
        assert_eq!(d.panel.tab, Tab::Docker);
        let request = d.panel.pending.as_ref().unwrap();
        assert_eq!(request.job.task, Task::TryApp);
        assert_eq!(request.report_from.as_deref(), Some("run"));
        assert_eq!(d.panel.focus(d.row).unwrap().subject, Some(5));
        assert!(request.job.subject.is_none() && !request.revise);
        assert!(jobs.launched.is_none() && d.panel.reader.is_none());
    }

    #[test]
    fn focused_failures_are_visible_even_when_another_check_passed() {
        let mut reader = Reader::default();
        let mut proposal = report(Status::Proposed);
        proposal.run.impact.shared = true;
        reader.open(proposal);
        reader.tab = 1;
        let mut board = Board::default();
        let run = |task, status| {
            let mut check = report(status).run;
            check.job.task = task;
            check.job.revision = 4;
            check.trial = Some(station::work::Trial {
                proposal: "run".into(),
                base: String::new(),
            });
            check
        };
        board.runs = vec![
            run(Task::Browser, Status::Succeeded),
            run(Task::TestWorker, Status::Failed),
            run(Task::Browser, Status::Failed),
        ];
        reader.confirm = Some(Decision::Apply);
        reader.track_trial(&board, 4);
        assert!(reader.confirm.is_none());
        assert!(reader.verification.is_none());
        assert_eq!(reader.focused.len(), 2);
        assert!(reader.has_result(Verification::Current(Status::Failed)));
        assert!(
            reader
                .lines
                .iter()
                .any(|l| l.contains("Worker") && l.contains("Failed"))
        );
        assert!(
            reader
                .lines
                .iter()
                .any(|l| l.contains("No recent full test"))
        );
        board.runs.insert(0, run(Task::Test, Status::Succeeded));
        reader.track_trial(&board, 4);
        assert!(reader.focused.is_empty());
        board.runs.insert(0, run(Task::TestApi, Status::Failed));
        reader.track_trial(&board, 4);
        assert!(reader.has_result(Verification::Current(Status::Failed)));
        board.source = "new input".into();
        reader.track_trial(&board, 4);
        assert!(!reader.has_result(Verification::Current(Status::Failed)));
        assert!(reader.has_result(Verification::Earlier));
    }

    #[test]
    fn testing_proposals_requires_a_separate_confirmation_and_honors_the_target() {
        let mut jobs = Jobs::default();
        let mut d = desk::Desk::default();
        let s = Station::workspace();
        d.scope = Some(2);
        let mut r = Reader::default();
        r.open(report(Status::Proposed));
        let mut test = report(Status::Succeeded).run;
        test.job.task = Task::Test;
        test.trial = Some(station::work::Trial {
            proposal: "run".into(),
            base: "start".into(),
        });
        test.job.revision = s.revision;
        d.panel.board.runs.push(test);
        d.panel.board.source = "start".into();
        r.track_trial(&d.panel.board, s.revision);
        assert_eq!(
            r.verification,
            Some(Verification::Current(Status::Succeeded))
        );
        r.confirm = Some(Decision::Apply);
        r.track_trial(&d.panel.board, s.revision + 1);
        assert!(r.verification == Some(Verification::Earlier) && r.confirm.is_none());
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
        let pending = d.panel.pending.unwrap();
        assert_eq!(pending.job.task, Task::Test);
        assert_eq!(pending.report_from.as_deref(), Some("run"));
        assert!(pending.job.subject.is_none() && pending.job.module.is_none());
        assert_eq!(d.panel.tab, Tab::Docker);
        assert!(jobs.launched.is_none());
    }
    #[test]
    fn independent_review_targets_the_proposal_even_from_a_different_service() {
        let mut jobs = Jobs::default();
        let mut d = desk::Desk::default();
        d.scope = Some(2);
        d.panel.module = Some("Other".into());
        d.panel.update(Board {
            models: vec![Model {
                id: "sample".into(),
                efforts: vec!["medium".into()],
            }],
            ..default()
        });
        let mut r = Reader::default();
        r.open(report(Status::Proposed));
        d.panel.reader = Some(r);
        jobs.read(
            &mut d,
            &Station::workspace(),
            &Pad {
                connected: true,
                center: true,
                cross: true,
                ..default()
            },
            0.,
        );
        let prepared = d.panel.pending.unwrap();
        assert!(prepared.job.subject.is_none() && prepared.job.module.is_none());
        assert_eq!(prepared.job.task, Task::Review);
        assert_eq!(prepared.report_from.as_deref(), Some("run"));
        assert!(jobs.launched.is_none());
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
