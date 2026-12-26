//! Keep read requests independent of controller actions. A status refresh must
//! never consume a button press or undo the operator's current selection.
use super::*;
pub mod playtest;
pub mod review;
pub mod teams;
use station::work::{Board, Job, Launch, Model, Status, Task};

type Reply<T> = Receiver<Result<T, String>>;
fn send<T: Send + 'static>(
    mut req: ehttp::Request,
    parse: fn(&[u8]) -> Result<T, String>,
) -> Reply<T> {
    let (tx, rx) = mpsc::channel();
    req.timeout = Some(Duration::from_secs(30));
    ehttp::fetch(req, move |r| {
        let result = r.map_err(|_| "Workbench unreachable".into()).and_then(|r| {
            if !r.ok {
                return Err(station::notice::operator(r.text(), "Workbench request failed").into());
            }
            parse(&r.bytes)
        });
        let _ = tx.send(result);
    });
    rx
}

#[derive(Default)]
pub struct Jobs {
    recording: Option<(station::work::playtest::Mark, Reply<()>)>,
    review: review::Review,
    focus: Option<String>,
    board: Option<Reply<Board>>,
    launched: Option<teams::Dispatch>,
    refresh: f32,
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Brief,
    Codex,
    Runs,
    Docker,
    Spec,
}
impl Tab {
    pub const ALL: [Self; 5] = [
        Self::Brief,
        Self::Codex,
        Self::Runs,
        Self::Docker,
        Self::Spec,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::Brief => "Design",
            Self::Codex => "Codex",
            Self::Runs => "Runs",
            Self::Docker => "Docker",
            Self::Spec => "Spec",
        }
    }
    pub fn width(self) -> f32 {
        if self == Self::Spec { 626. } else { 464. }
    }

    pub fn diagram_left(self) -> f32 {
        37. + self.width() + 45.
    }

    pub fn step(self, step: i32) -> Self {
        Self::ALL[(self as i32 + step).rem_euclid(Self::ALL.len() as i32) as usize]
    }
}

#[derive(Default)]
pub struct Panel {
    pub playtest: Option<playtest::Session>,
    pub teams: Option<teams::Teams>,
    pub module: Option<String>,
    pub route: Option<Link>,
    pub reader: Option<review::Reader>,
    pub tab: Tab,
    pub board: Board,
    pub model: String,
    pub effort: String,
    pub pending: Option<Launch>,
    pub busy: bool,
    pub error: Option<String>,
}

impl Panel {
    fn run(&self, id: &str) -> Option<&station::work::Run> {
        self.board.runs.iter().find(|r| r.id == id)
    }

    fn owner<'a>(&'a self, run: &'a station::work::Run) -> &'a Job {
        run.trial
            .as_ref()
            .and_then(|trial| self.run(&trial.proposal))
            .map_or(&run.job, |p| &p.job)
    }

    /// A review compares the whole application privately, while the
    /// controller and camera should still point at the proposed feature.
    pub fn focus(&self, row: usize) -> Option<&Job> {
        if let Some(request) = &self.pending {
            if request.job.task.accepts_proposal()
                && let Some(parent) = request.report_from.as_deref().and_then(|id| self.run(id))
            {
                return Some(&parent.job);
            }
            return Some(&request.job);
        }
        if self.tab != Tab::Runs {
            return None;
        }
        self.board.runs.get(row).map(|run| self.owner(run))
    }

    pub fn model(&self) -> Option<&Model> {
        self.board.models.iter().find(|m| m.id == self.model)
    }

    fn update(&mut self, board: Board) {
        self.board = board;
        if self.model().is_none() {
            self.model = self
                .board
                .models
                .first()
                .map(|m| m.id.clone())
                .unwrap_or_default();
        }
        self.select_effort();
    }

    fn select_effort(&mut self) {
        if let Some(m) = self.model()
            && !m.efforts.contains(&self.effort)
        {
            self.effort = m
                .efforts
                .iter()
                .find(|e| *e == "medium")
                .or_else(|| m.efforts.first())
                .cloned()
                .unwrap_or_default();
        }
    }
    pub fn counts(&self) -> (usize, usize) {
        self.counts_for(None)
    }
    fn next_proposal(&self, row: usize) -> Option<usize> {
        let runs = &self.board.runs;
        let start = (row + 1).min(runs.len());
        (start..runs.len())
            .chain(0..start)
            .find(|&i| self.board.needs_review(&runs[i]))
    }
    pub fn counts_for(&self, service: Option<Id>) -> (usize, usize) {
        let mut active = 0;
        let mut waiting = 0;
        for run in &self.board.runs {
            if !matches!(run.status, Status::Running | Status::Proposed) {
                continue;
            }
            let owner = self.owner(run);
            if let Some(id) = service
                && owner.subject != service
                && !owner.route.is_some_and(|l| id == l.from || id == l.to)
            {
                continue;
            }
            match run.status {
                Status::Running => active += 1,
                Status::Proposed if !self.board.newer_draft(run) => waiting += 1,
                _ => {}
            }
        }
        (active, waiting)
    }
    pub fn tasks(&self) -> Vec<Task> {
        use Task::*;
        match self.tab {
            Tab::Codex => vec![Contract, Implement, Review, Repair, Shared, Research],
            Tab::Docker => {
                let mut actions = vec![Build, Test, Logs, Stop, Images];
                for task in [
                    Upgrade, Browser, TestApi, TestWorker, TestPublic, TestSchema,
                ] {
                    if self.board.available.contains(&task) {
                        actions.push(task);
                    }
                }
                if !self.board.trial_address.is_empty() {
                    actions.extend([TryApp, EndTrial]);
                }
                actions.push(Discard);
                actions
            }
            _ => Vec::new(),
        }
    }
    pub fn choosing_check(&self) -> bool {
        self.tab == Tab::Docker
            && !self.board.trial_address.is_empty()
            && self
                .pending
                .as_ref()
                .is_some_and(|r| r.report_from.is_some() && r.job.task.disposable())
    }

    fn cycle_check(&mut self, step: i32) -> Option<usize> {
        let all = self.tasks();
        let checks: Vec<_> = all
            .iter()
            .copied()
            .filter(|t| t.disposable() && *t != Task::Images)
            .chain([Task::Images])
            .collect();
        let job = &mut self.pending.as_mut()?.job;
        let i = checks.iter().position(|t| t == &job.task).unwrap_or(0);
        job.task = checks[(i as i32 + step).rem_euclid(checks.len() as i32) as usize];
        all.iter().position(|t| t == &job.task)
    }

    pub fn length(&self) -> usize {
        match self.tab {
            Tab::Codex => self.tasks().len() + 2,
            Tab::Runs => self.board.runs.len(),
            _ => self.tasks().len(),
        }
    }
    pub(super) fn select(&mut self, row: usize, revision: i64, scope: Option<Id>) {
        if let Some(&task) = self.tasks().get(row) {
            if task == Task::Shared
                && (self.route.is_some() || self.module.is_some() || scope.is_none())
            {
                self.error = Some("Select an entire code service with L1 or R1.".into());
                return;
            }
            if task.agent() && (self.model().is_none() || self.effort.is_empty()) {
                self.error = Some("Codex unavailable. Check the local worker sign-in.".into());
                return;
            }
            self.pending = Some(Launch {
                report_from: None,
                revise: false,
                instruction: None,
                rule_index: None,
                job: Job {
                    revision,
                    route: if task.agent() && task != Task::Contract {
                        self.route
                    } else {
                        None
                    },
                    module: if task.agent() && task != Task::Contract {
                        self.module.clone()
                    } else {
                        None
                    },
                    task,
                    subject: if task.agent() && task != Task::Contract {
                        scope
                    } else {
                        None
                    },
                    model: if task.agent() {
                        self.model.clone()
                    } else {
                        String::new()
                    },
                    effort: if task.agent() {
                        self.effort.clone()
                    } else {
                        String::new()
                    },
                },
            });
        } else if self.tab == Tab::Codex {
            if row == self.tasks().len() {
                let models = &self.board.models;
                if let Some(i) = models.iter().position(|m| m.id == self.model) {
                    self.model = models[(i + 1) % models.len()].id.clone();
                    self.select_effort();
                }
            } else if let Some(m) = self.model()
                && let Some(i) = m.efforts.iter().position(|e| e == &self.effort)
            {
                self.effort = m.efforts[(i + 1) % m.efforts.len()].clone();
            }
        }
    }
}

impl Jobs {
    pub fn poll(&mut self, deck: &mut Deck, sync: &mut SyncState, dt: f32) {
        let d = &mut deck.desk;
        let panel = &mut d.panel;
        self.poll_recording(panel, sync);
        if self.review.poll(panel, sync) {
            self.refresh = 0.;
            self.board = None;
        }
        if self.launched.as_mut().is_some_and(teams::Dispatch::poll) {
            self.launched
                .take()
                .unwrap()
                .finish(panel, &mut self.focus, &mut d.row, sync);
            self.refresh = 0.;
            self.board = None;
        }
        if let Some(Ok(result)) = self.board.as_ref().map(Receiver::try_recv) {
            self.board = None;
            match result {
                Ok(board) => {
                    if panel.tab == Tab::Runs
                        && let Some(selected) = self
                            .focus
                            .take()
                            .or_else(|| panel.board.runs.get(d.row).map(|r| r.id.clone()))
                    {
                        d.row = board
                            .runs
                            .iter()
                            .position(|r| r.id == selected)
                            .unwrap_or(0);
                    }
                    panel.update(board);
                    self.review.update(panel);
                }
                Err(e) => panel.error = Some(e),
            }
            self.refresh = if panel.counts().0 > 0 {
                1.6
            } else if deck.page == Page::Desk {
                3.
            } else {
                6.
            };
        }
        self.refresh -= dt;
        if self.refresh <= 0. && self.board.is_none() && sync.online {
            self.board = Some(send(
                ehttp::Request::get(format!("{}/api/work", link::base())),
                |b| serde_json::from_slice(b).map_err(|_| "Invalid job history".into()),
            ));
        }
    }
    pub fn action(&mut self, desk: &mut desk::Desk, s: &Station, p: &Pad) {
        let panel = &mut desk.panel;
        if panel.busy {
            return;
        }
        if p.cycle != 0
            && panel.choosing_check()
            && let Some(row) = panel.cycle_check(p.cycle)
        {
            desk.row = row;
            return;
        }
        if p.center && panel.pending.is_some() {
            if let Some(teams) = teams::Teams::open(desk, s) {
                desk.panel.pending = None;
                desk.panel.teams = Some(teams);
                desk.panel.error = None;
            }
            return;
        }
        if let Some(request) = &panel.pending {
            let job = &request.job;
            if job.revision != s.revision {
                panel.pending = None;
                panel.error = Some("Station changed. Review again.".into());
            } else if if matches!(job.task, Task::Discard | Task::Upgrade | Task::EndTrial) {
                p.square
            } else {
                p.cross
            } {
                let request = request.clone();
                self.launch(panel, s, vec![request]);
            }
            return;
        }
        if panel.tab == Tab::Runs && p.square {
            if let Some(row) = panel.next_proposal(desk.row) {
                desk.row = row;
                panel.error = None;
            }
            return;
        }
        desk.move_row(p, desk.panel.length());
        let panel = &mut desk.panel;
        if p.y != 0 || p.cross {
            panel.error = None;
        }
        if p.cross {
            if panel.tab == Tab::Runs {
                if let Some(id) = panel.board.runs.get(desk.row).map(|r| r.id.clone()) {
                    self.review.show(panel, &id);
                }
            } else {
                panel.select(desk.row, s.revision, desk.scope);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_route_assignment_tracks_both_teams_and_stays_out_of_docker_and_planning() {
        let link = Link {
            from: 1,
            to: 2,
            relation: Relation::Uses,
        };
        let mut p = Panel {
            tab: Tab::Codex,
            route: Some(link),
            ..default()
        };
        p.update(Board {
            models: vec![Model {
                id: "sample".into(),
                efforts: vec!["medium".into()],
            }],
            ..default()
        });
        p.select(1, 5, Some(2));
        let job = p.pending.take().unwrap().job;
        assert_eq!(job.route, Some(link));
        p.board.runs.push(station::work::Run {
            id: "sample".into(),
            trial: None,
            source: None,
            scope: "Web".into(),
            elapsed: 0,
            job,
            status: Status::Running,
            phase: None,
            impact: default(),
        });
        assert_eq!(p.counts_for(Some(1)), (1, 0));
        assert_eq!(p.counts_for(Some(2)), (1, 0));
        assert_eq!(p.counts_for(Some(3)), (0, 0));
        p.board.runs[0].status = Status::Proposed;
        let mut review = p.board.runs[0].clone();
        review.job.task = Task::Review;
        review.id = "review".into();
        review.job.route = None;
        review.job.subject = None;
        review.status = Status::Running;
        review.trial = Some(station::work::Trial {
            proposal: "sample".into(),
            base: "approved".into(),
        });
        p.board.runs.insert(0, review);
        p.tab = Tab::Runs;
        assert_eq!(p.focus(0).unwrap().route, Some(link));
        assert_eq!(p.counts_for(Some(1)), (1, 1));
        assert_eq!(p.counts_for(Some(2)), (1, 1));
        p.tab = Tab::Codex;
        assert!(p.focus(0).is_none());
        p.select(4, 5, Some(2));
        assert!(p.pending.is_none());
        p.select(0, 5, Some(2));
        assert!(p.pending.take().unwrap().job.route.is_none());
        p.tab = Tab::Docker;
        p.select(0, 5, Some(2));
        assert!(p.pending.take().unwrap().job.route.is_none());
    }

    #[test]
    fn cycle_only_safe_checks_without_losing_the_proposal_or_accepting_it() {
        let mut d = desk::Desk::default();
        let mut jobs = Jobs::default();
        let s = Station::workspace();
        d.panel.tab = Tab::Docker;
        d.panel.board.trial_address = "separate".into();
        d.panel.board.available = vec![Task::Browser, Task::TestWorker, Task::Upgrade];
        d.panel.select(1, s.revision, None);
        assert!(!d.panel.choosing_check());
        d.panel.pending.as_mut().unwrap().report_from = Some("proposal".into());
        for (cycle, expected) in [
            (1, Task::Browser),
            (1, Task::TestWorker),
            (1, Task::Images),
            (1, Task::Test),
            (-1, Task::Images),
        ] {
            jobs.action(
                &mut d,
                &s,
                &Pad {
                    connected: true,
                    cycle,
                    cross: true,
                    ..default()
                },
            );
            let request = d.panel.pending.as_ref().unwrap();
            assert_eq!(request.report_from.as_deref(), Some("proposal"));
            assert_eq!(request.job.task, expected);
            assert_eq!(d.panel.tasks()[d.row], expected);
            assert!(jobs.launched.is_none());
        }
    }
    #[test]
    fn select_jobs_by_role_and_keep_the_selected_model_across_polls() {
        let board = Board {
            models: vec![
                Model {
                    id: "one".into(),
                    efforts: vec!["low".into(), "medium".into()],
                },
                Model {
                    id: "two".into(),
                    efforts: vec!["high".into()],
                },
            ],
            ..default()
        };
        let mut panel = Panel {
            tab: Tab::Codex,
            ..default()
        };
        panel.update(board.clone());
        panel.module = Some("Calendar".into());
        panel.select(1, 5, Some(2));
        let job = panel.pending.take().unwrap().job;
        assert_eq!(job.task, Task::Implement);
        assert_eq!(job.subject, Some(2));
        assert_eq!(job.module.as_deref(), Some("Calendar"));
        assert_eq!(job.effort, "medium");
        panel.select(panel.tasks().len(), 5, Some(2));
        panel.update(board);
        panel.select(0, 5, Some(2));
        let job = panel.pending.take().unwrap().job;
        assert_eq!(job.subject, None);
        assert!(job.module.is_none());
        assert_eq!(job.model, "two");
        assert_eq!(job.effort, "high");
        panel.tab = Tab::Docker;
        panel.select(4, 8, Some(2));
        let job = panel.pending.take().unwrap().job;
        assert_eq!(job.subject, None);
        assert!(job.model.is_empty());
        assert_eq!(job.task, Task::Images);
        panel.select(5, 8, Some(2));
        let job = panel.pending.take().unwrap().job;
        assert_eq!(job.task, Task::Discard);
    }

    #[test]
    fn list_only_supported_docker_suites_and_keep_purge_last() {
        use Task::*;
        let mut panel = Panel {
            tab: Tab::Docker,
            ..Default::default()
        };
        panel.board.available = vec![TestWorker, TestApi, Browser, TestPublic, Discard, Build];
        assert_eq!(
            panel.tasks()[5..],
            [Browser, TestApi, TestWorker, TestPublic, Discard]
        );
        panel.board.available.push(TestSchema);
        assert_eq!(panel.tasks()[9..], [TestSchema, Discard]);
        panel.select(7, 4, Some(1));
        let job = panel.pending.unwrap().job;
        assert_eq!(job.task, TestWorker);
        assert!(job.subject.is_none() && job.module.is_none());
    }
    #[test]
    fn browser_checks_follow_the_approved_test_image() {
        let mut d = desk::Desk::default();
        d.panel.tab = Tab::Docker;
        assert!(!d.panel.tasks().contains(&Task::Browser));
        d.panel.board.available.push(Task::Browser);
        for row in [5, 6] {
            d.panel.select(row, 3, Some(1));
            let job = d.panel.pending.take().unwrap().job;
            assert_eq!(job.task, Task::Browser);
            assert!(job.subject.is_none());
            assert_eq!(d.panel.tasks().last(), Some(&Task::Discard));
            d.panel.board.available.push(Task::Upgrade);
        }
    }
    #[test]
    fn a_database_driver_adds_a_separately_confirmed_upgrade() {
        let mut d = desk::Desk::default();
        d.panel.tab = Tab::Docker;
        let s = Station::workspace();
        let mut jobs = Jobs::default();
        assert!(!d.panel.tasks().contains(&Task::Upgrade));
        d.panel.board.available.push(Task::Upgrade);
        let row = d
            .panel
            .tasks()
            .iter()
            .position(|t| *t == Task::Upgrade)
            .unwrap();
        d.panel.select(row, s.revision, Some(1));
        jobs.action(
            &mut d,
            &s,
            &Pad {
                cross: true,
                ..default()
            },
        );
        let request = d.panel.pending.as_ref().unwrap();
        assert!(jobs.launched.is_none() && request.job.subject.is_none());
        assert_eq!(request.job.task, Task::Upgrade);
    }
    #[test]
    fn discard_and_stale_revisions_do_not_launch_on_cross() {
        let mut d = desk::Desk::default();
        d.panel.tab = Tab::Docker;
        let mut jobs = Jobs::default();
        let mut s = Station::workspace();
        d.panel.select(5, s.revision, None);
        let p = Pad {
            cross: true,
            ..default()
        };
        jobs.action(&mut d, &s, &p);
        assert!(jobs.launched.is_none() && d.panel.pending.is_some());
        s.revision += 1;
        jobs.action(
            &mut d,
            &s,
            &Pad {
                square: true,
                ..default()
            },
        );
        assert!(jobs.launched.is_none() && d.panel.pending.is_none());
    }
}
