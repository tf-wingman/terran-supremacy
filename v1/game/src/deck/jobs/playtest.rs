//! Record a human observation from the active browser deployment.
//! The game never opens the product or runs tests to infer a verdict.
use super::*;
use station::work::playtest::{Mark, Observation, Site, Verdict};

#[derive(Clone)]
pub struct Session {
    pub site: Site,
    pub run: String,
    pub revision: i64,
}

impl Session {
    fn start(board: &Board, revision: i64, site: Site) -> Option<Self> {
        let run = site.deployment(board)?.id.clone();
        Some(Self {
            site,
            run,
            revision,
        })
    }
    pub fn current(&self, board: &Board, revision: i64) -> bool {
        self.revision == revision
            && self
                .site
                .deployment(board)
                .is_some_and(|r| r.id == self.run)
    }
    pub fn result(&self, board: &Board, rule: usize) -> Option<Verdict> {
        board.observed(&self.run, self.revision, rule)
    }
    pub fn counts(&self, board: &Board) -> (usize, usize) {
        let mut works = 0;
        let mut issues = 0;
        for o in board
            .observations
            .iter()
            .filter(|o| o.revision == self.revision && o.run == self.run)
        {
            match o.verdict {
                Verdict::Works => works += 1,
                Verdict::Issue => issues += 1,
            }
        }
        (works, issues)
    }
    fn toggle(&self, board: &Board, rule: usize, verdict: Verdict) -> Mark {
        let expected = self.result(board, rule);
        Mark {
            site: self.site,
            run: self.run.clone(),
            revision: self.revision,
            rule,
            expected,
            verdict: (expected != Some(verdict)).then_some(verdict),
        }
    }
}

impl Jobs {
    pub fn start_playtest(&mut self, d: &mut desk::Desk, revision: i64, sync: &mut SyncState) {
        let board = &d.panel.board;
        d.panel.playtest = Session::start(board, revision, Site::Preview)
            .or_else(|| Session::start(board, revision, Site::Trial));
        if d.panel.playtest.is_none() {
            sync.show("Start a preview or browser trial first");
        }
    }

    pub fn playtest_input(
        &mut self,
        d: &mut desk::Desk,
        s: &Station,
        p: &Pad,
        sync: &mut SyncState,
    ) -> bool {
        let Some(session) = &d.panel.playtest else {
            return false;
        };
        let board = &d.panel.board;
        if !session.current(board, s.revision) {
            d.panel.playtest = None;
            sync.show("Browser review changed. Reopen it to continue.");
            return true;
        }
        if !p.connected || p.circle || p.options {
            d.panel.playtest = None;
            return true;
        }
        if d.panel.busy {
            return true;
        }
        if p.x != 0 {
            if let Some(next) = Session::start(board, s.revision, session.site.other()) {
                d.panel.playtest = Some(next);
            } else {
                sync.show("No other browser deployment");
            }
            return true;
        }
        if p.detail || p.center {
            let next = if p.center { Some(Verdict::Issue) } else { None };
            if !d.find_observation(next) {
                sync.show(if p.center {
                    "No issues marked"
                } else {
                    "All rules have a verdict"
                });
            }
            return true;
        }
        if !(p.square || p.cross || p.triangle) {
            return false;
        }
        let Some(rule) = d.current_rule() else {
            sync.show("Choose a rule to review");
            return true;
        };
        if p.triangle {
            if session.result(board, rule) != Some(Verdict::Issue) {
                sync.show("Mark an issue with Square first");
            } else if let Err(e) = prepare_repair(d, s, rule) {
                sync.show(e);
            }
            return true;
        }
        let change = session.toggle(
            board,
            rule,
            if p.cross {
                Verdict::Works
            } else {
                Verdict::Issue
            },
        );
        let req = link::post("/api/playtest", serde_json::to_vec(&change).unwrap());
        self.recording = Some((change, send(req, |_| Ok(()))));
        d.panel.busy = true;
        true
    }
    pub(super) fn poll_recording(&mut self, panel: &mut Panel, sync: &mut SyncState) {
        let Some(Ok(result)) = self.recording.as_ref().map(|(_, rx)| rx.try_recv()) else {
            return;
        };
        let (mark, _) = self.recording.take().unwrap();
        panel.busy = false;
        self.board = None;
        self.refresh = 0.;
        match result {
            Err(e) => sync.show(e),
            Ok(()) => {
                panel.board.observations.retain(|o| {
                    o.run != mark.run || o.revision != mark.revision || o.rule != mark.rule
                });
                if let Some(verdict) = mark.verdict {
                    panel.board.observations.push(Observation {
                        run: mark.run,
                        revision: mark.revision,
                        rule: mark.rule,
                        verdict,
                    });
                }
                sync.show(match mark.verdict {
                    Some(Verdict::Works) => "Marked as working",
                    Some(Verdict::Issue) => "Issue recorded. Triangle prepares a repair.",
                    None => "Verdict cleared",
                });
            }
        }
    }
}

fn prepare_repair(d: &mut desk::Desk, s: &Station, rule: usize) -> Result<(), &'static str> {
    let panel = &mut d.panel;
    let session = panel
        .playtest
        .as_ref()
        .ok_or("Choose a browser deployment")?;
    let deployment = session
        .site
        .deployment(&panel.board)
        .filter(|r| r.id == session.run && session.revision == s.revision)
        .ok_or("Browser review changed. Reopen it to continue.")?;
    let report_id = deployment.id.clone();
    let revise = deployment
        .trial
        .as_ref()
        .and_then(|trial| panel.run(&trial.proposal))
        .filter(|original| original.status == Status::Proposed)
        .map(|original| original.job.clone());
    if let Some(job) = &revise {
        if !matches!(job.task, Task::Implement | Task::Repair) {
            return Err("Use the original foundation or planning action");
        }
        if job.revision != s.revision {
            return Err("The diagram has changed. Review this trial in Runs.");
        }
    }
    if panel.model().is_none() || panel.effort.is_empty() {
        return Err("Choose a Codex model first");
    }
    if let Some(job) = &revise {
        d.scope = job.subject;
        panel.module = job.module.clone();
        panel.route = job.route;
    }
    panel.playtest = None;
    panel.tab = Tab::Codex;
    panel.error = None;
    d.row = panel
        .tasks()
        .iter()
        .position(|&task| task == Task::Repair)
        .unwrap();
    panel.select(d.row, s.revision, d.scope);
    let request = panel.pending.as_mut().ok_or("Choose a Codex model first")?;
    request.rule_index = Some(rule);
    request.report_from = Some(report_id);
    request.revise = revise.is_some();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use station::work::{Run, Trial};

    fn run(id: &str, task: Task) -> Run {
        Run {
            id: id.into(),
            trial: None,
            elapsed: 0,
            source: None,
            job: Job {
                task,
                revision: 0,
                subject: None,
                module: None,
                route: None,
                model: String::new(),
                effort: String::new(),
            },
            scope: String::new(),
            status: Status::Succeeded,
            phase: None,
            impact: Default::default(),
        }
    }

    #[test]
    fn feedback_only_prepares_a_repair_with_the_selected_rule_and_deployment() {
        let city = Station::workspace();
        let mut desk = desk::Desk::default();
        desk.panel.update(Board {
            models: vec![Model {
                id: "demo".into(),
                efforts: vec!["medium".into()],
            }],
            runs: vec![run("live", Task::Build)],
            ..default()
        });
        desk.panel.playtest = Session::start(&desk.panel.board, city.revision, Site::Preview);
        prepare_repair(&mut desk, &city, 7).unwrap();
        let request = desk.panel.pending.take().unwrap();
        assert!(!request.revise && desk.panel.playtest.is_none());
        assert_eq!(request.report_from.as_deref(), Some("live"));
        assert_eq!(request.rule_index, Some(7));
        assert_eq!(request.job.task, Task::Repair);

        let mut draft = run("draft", Task::Implement);
        draft.status = Status::Proposed;
        draft.job.subject = Some(3);
        draft.job.module = Some("Poster".into());
        let mut trial = run("site", Task::TryApp);
        trial.trial = Some(Trial {
            proposal: draft.id.clone(),
            base: "approved".into(),
        });
        desk.panel.board.runs = vec![trial, draft];
        desk.panel.playtest = Session::start(&desk.panel.board, city.revision, Site::Trial);
        prepare_repair(&mut desk, &city, 4).unwrap();
        let revision = desk.panel.pending.take().unwrap();
        assert!(revision.revise);
        assert_eq!(revision.job.subject, Some(3));
        assert_eq!(revision.job.module.as_deref(), Some("Poster"));
        assert_eq!(revision.rule_index, Some(4));
        assert_eq!(revision.report_from.as_deref(), Some("site"));
    }

    #[test]
    fn jumping_between_issues_and_untested_rules_moves_the_diagram() {
        let mut city = Station::workspace();
        for edit in [
            Edit::Dock(Role::Web),
            Edit::Requirement(None, "Welcome".into()),
            Edit::Requirement(Some(1), "Name a draft".into()),
        ] {
            city.apply(station::Command {
                revision: city.revision,
                edit,
            })
            .unwrap();
        }
        let mut d = desk::Desk::default();
        d.spec = station::project::Specification::read(&city);
        d.panel.board.runs = vec![run("app", Task::Build)];
        let session = Session::start(&d.panel.board, city.revision, Site::Preview).unwrap();
        assert!(
            session
                .toggle(&d.panel.board, 1, Verdict::Issue)
                .expected
                .is_none()
        );
        d.panel.board.observations.push(Observation {
            run: "app".into(),
            revision: city.revision,
            rule: 1,
            verdict: Verdict::Issue,
        });
        assert_eq!(session.counts(&d.panel.board), (0, 1));
        assert!(
            session
                .toggle(&d.panel.board, 1, Verdict::Issue)
                .verdict
                .is_none()
        );
        d.panel.playtest = Some(session);
        assert!(d.find_observation(Some(Verdict::Issue)));
        assert_eq!(d.scope, Some(1));
        assert_eq!(d.current_rule(), Some(1));
        assert!(d.find_observation(None));
        assert_eq!(d.scope, None);
        assert_eq!(d.current_rule(), Some(0));
        assert!(!d.find_observation(Some(Verdict::Works)));
    }
}
