//! A controller selection creates one ordinary, independently reviewable run
//! per module. No retries or queued work after the user leaves the screen.
use super::*;
use station::work::MAX_ACTIVE;

pub struct Choice {
    subject: Id,
    pub name: String,
    pub directory: String,
    pub selected: bool,
    pub requirements: usize,
}

pub struct Teams {
    pub choices: Vec<Choice>,
    pub row: usize,
    pub confirm: bool,
    pub issue: Option<String>,
    template: Launch,
    source: String,
}

impl Teams {
    pub fn open(d: &desk::Desk, s: &Station) -> Option<Self> {
        let id = d.scope?;
        let n = s.get(id)?;
        let choices = n
            .modules
            .iter()
            .filter_map(|m| {
                Some(Choice {
                    subject: id,
                    directory: s.module_directory(id, &m.name)?,
                    name: m.name.clone(),
                    selected: false,
                    requirements: m.requirements.len(),
                })
            })
            .collect::<Vec<_>>();
        if choices.is_empty() || d.panel.model().is_none() {
            return None;
        }
        Some(Self {
            choices,
            row: 0,
            confirm: false,
            issue: None,
            template: Launch {
                job: Job {
                    task: Task::Implement,
                    model: d.panel.model.clone(),
                    effort: d.panel.effort.clone(),
                    subject: Some(id),
                    module: None,
                    revision: s.revision,
                },
                instruction: None,
                repair_from: None,
            },
            source: d.panel.board.source.clone(),
        })
    }
    pub fn template(&self) -> &Job {
        &self.template.job
    }
    pub fn count(&self) -> usize {
        self.choices.iter().filter(|c| c.selected).count()
    }
    pub fn available(board: &Board) -> usize {
        MAX_ACTIVE.saturating_sub(
            board
                .runs
                .iter()
                .filter(|r| r.status == Status::Running && r.job.task.agent())
                .count(),
        )
    }
    pub fn blocked(&self, choice: &Choice, board: &Board) -> Option<&'static str> {
        board.runs.iter().find_map(|r| {
            let same = r.job.subject.is_none()
                || (r.job.subject == Some(choice.subject)
                    && (self.template.job.subject.is_none()
                        || r.job.module.as_deref().is_none_or(|m| m == choice.name)));
            match r.status {
                Status::Running if same && !r.job.task.alongside(self.template.job.task) => {
                    Some("Busy")
                }
                Status::Proposed if same => Some("Review first"),
                _ => None,
            }
        })
    }
    fn check(&self, board: &Board) -> Result<(), &'static str> {
        if self.count() == 0 {
            return Err("Select at least one module.");
        }
        if self.count() > Self::available(board) {
            return Err("Choose fewer modules or wait for a free worker.");
        }
        if self
            .choices
            .iter()
            .any(|c| c.selected && self.blocked(c, board).is_some())
        {
            return Err("A selected module has unfinished work.");
        }
        Ok(())
    }
    fn input(&mut self, p: &Pad, board: &Board) -> Option<Vec<Launch>> {
        if self.confirm {
            if p.cross {
                if let Err(e) = self.check(board) {
                    self.confirm = false;
                    self.issue = Some(e.into());
                    return None;
                }
                return Some(
                    self.choices
                        .iter()
                        .filter(|c| c.selected)
                        .map(|c| {
                            let mut request = self.template.clone();
                            request.job.module = request.job.subject.map(|_| c.name.clone());
                            request.job.subject = Some(c.subject);
                            request
                        })
                        .collect(),
                );
            }
            return None;
        }
        self.row = (self.row as i32 + p.y).rem_euclid(self.choices.len() as i32) as usize;
        if p.y != 0 {
            self.issue = None;
        }
        if p.cross {
            let c = &self.choices[self.row];
            if !c.selected
                && let Some(why) = self.blocked(c, board)
            {
                self.issue = Some(why.into());
            } else if !c.selected && self.count() >= Self::available(board) {
                self.issue = Some("All available workers have been assigned.".into());
            } else {
                self.choices[self.row].selected = !c.selected;
                self.issue = None;
            }
        } else if p.square {
            self.issue = self.check(board).err().map(String::from);
            self.confirm = self.issue.is_none();
        }
        None
    }
}

impl Jobs {
    pub(crate) fn select_teams(&mut self, d: &mut desk::Desk, s: &Station, p: &Pad) {
        let panel = &mut d.panel;
        let team = panel.teams.as_mut().unwrap();
        if !p.connected || p.options || p.circle {
            if p.connected && p.circle && team.confirm {
                team.confirm = false;
            } else {
                panel.teams = None;
            }
        } else if team.template().revision != s.revision || team.source != panel.board.source {
            panel.teams = None;
            panel.error = Some("Station or source changed. Review assignments again.".into());
        } else if let Some(requests) = team.input(p, &panel.board) {
            panel.teams = None;
            self.launch(panel, requests);
        }
    }
}

/// Keep the identities of failed starts when the server accepts only
/// some requests. The user can inspect successes before retrying.
#[derive(Default)]
pub(super) struct Dispatch {
    pending: Vec<(Option<String>, Reply<String>)>,
    ids: Vec<String>,
    errors: Vec<String>,
}

impl Dispatch {
    pub(super) fn poll(&mut self) -> bool {
        self.pending.retain(|(name, rx)| {
            let result = match rx.try_recv() {
                Ok(r) => r,
                Err(mpsc::TryRecvError::Empty) => return true,
                Err(mpsc::TryRecvError::Disconnected) => Err("Check Runs before retrying".into()),
            };
            match result {
                Ok(id) => self.ids.push(id),
                Err(e) => self.errors.push(if let Some(n) = name {
                    format!("{n} — {e}")
                } else {
                    e
                }),
            }
            false
        });
        self.pending.is_empty()
    }
    pub(super) fn finish(
        mut self,
        panel: &mut Panel,
        focus: &mut Option<String>,
        row: &mut usize,
        sync: &mut SyncState,
    ) {
        panel.busy = false;
        if !self.ids.is_empty() {
            panel.tab = Tab::Runs;
            *row = 0;
            sync.show(if self.ids.len() == 1 {
                "Job started".into()
            } else {
                format!("{} jobs started", self.ids.len())
            });
            *focus = self.ids.pop();
        }
        if !self.errors.is_empty() {
            let message = self.errors.join("\n");
            sync.show(self.errors[0].clone());
            panel.error = Some(message);
        }
    }
}

impl Jobs {
    pub(super) fn launch(&mut self, panel: &mut Panel, requests: Vec<Launch>) {
        let pending = requests
            .into_iter()
            .map(|request| {
                let reply = send(
                    link::post("/api/work", serde_json::to_vec(&request).unwrap()),
                    |d| String::from_utf8(d.to_vec()).map_err(|_| "Invalid job id".into()),
                );
                (request.job.module, reply)
            })
            .collect();
        self.launched = Some(Dispatch {
            pending,
            ..default()
        });
        panel.pending = None;
        panel.busy = true;
        panel.error = None;
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn selection() -> (desk::Desk, Station) {
        let mut s = Station::workspace();
        let mut apply = |edit| {
            s.apply(station::Command {
                revision: s.revision,
                edit,
            })
            .unwrap()
        };
        apply(Edit::Dock(Role::Web));
        for n in 0..6 {
            apply(Edit::AddModule(
                1,
                Module {
                    name: format!("Part {n}"),
                    equipment: Equipment::Dish,
                    requirements: vec![],
                },
            ));
        }
        let mut d = desk::Desk::default();
        d.scope = Some(1);
        d.panel.update(Board {
            models: vec![Model {
                id: "local".into(),
                efforts: vec!["medium".into()],
            }],
            ..default()
        });
        (d, s)
    }
    #[test]
    fn only_confirmed_selected_modules_get_independent_jobs() {
        let (d, s) = selection();
        let mut t = Teams::open(&d, &s).unwrap();
        let board = &d.panel.board;
        let cross = Pad {
            cross: true,
            ..default()
        };
        let square = Pad {
            square: true,
            ..default()
        };
        assert!(t.input(&square, board).is_none() && !t.confirm);
        for i in 0..6 {
            t.row = i;
            assert!(t.input(&cross, board).is_none());
        }
        assert!(t.issue.is_some());
        assert_eq!(t.count(), 5);
        assert!(t.input(&square, board).is_none() && t.confirm);
        assert!(t.input(&square, board).is_none());
        let requests = t.input(&cross, board).unwrap();
        assert_eq!(requests.len(), 5);
        for (i, r) in requests.iter().enumerate() {
            assert_eq!(r.job.module.as_ref().unwrap(), &format!("Part {i}"));
            assert_eq!(r.job.task, Task::Implement);
            assert_eq!(r.job.subject, Some(1));
            let scope = s.assignment(&r.job).unwrap();
            assert!(
                requests[..i]
                    .iter()
                    .all(|q| scope.independent(&s.assignment(&q.job).unwrap()))
            );
        }
    }
    #[test]
    fn unresolved_project_proposals_and_module_owners_block_overlapping_choices() {
        let (mut d, s) = selection();
        let t = Teams::open(&d, &s).unwrap();
        let board = &mut d.panel.board;
        board.runs.push(station::work::Run {
            id: "pending".into(),
            job: t.template().clone(),
            status: Status::Proposed,
            scope: "Web".into(),
            activity: String::new(),
            files: vec![],
            source: None,
            elapsed: 0,
        });
        board.runs[0].job.subject = None;
        assert_eq!(t.blocked(&t.choices[1], board), Some("Review first"));
        board.runs[0].job.subject = Some(1);
        board.runs[0].job.module = Some(t.choices[0].name.clone());
        assert!(t.blocked(&t.choices[1], board).is_none());
        assert!(t.blocked(&t.choices[0], board).is_some());
    }
    #[test]
    fn changes_to_approved_source_cancel_unconfirmed_assignments() {
        let (mut d, s) = selection();
        d.panel.teams = Teams::open(&d, &s);
        d.panel.board.source = "new".into();
        let mut jobs = Jobs::default();
        jobs.select_teams(
            &mut d,
            &s,
            &Pad {
                connected: true,
                cross: true,
                ..default()
            },
        );
        assert!(jobs.launched.is_none() && d.panel.error.is_some() && d.panel.teams.is_none());
    }
    #[test]
    fn partial_success_preserves_failed_module_name_and_never_retries() {
        let (a, x) = mpsc::channel();
        let (b, y) = mpsc::channel();
        let mut batch = Dispatch {
            pending: vec![(Some("First".into()), x), (Some("Next".into()), y)],
            ..default()
        };
        a.send(Ok("123".into())).unwrap();
        assert!(!batch.poll());
        b.send(Err("Busy".into())).unwrap();
        assert!(batch.poll() && batch.pending.is_empty());
        assert_eq!(batch.ids, ["123"]);
        assert_eq!(batch.errors, ["Next — Busy"]);
    }
}
