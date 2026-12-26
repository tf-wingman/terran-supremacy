//! A person's observations belong to a particular browser deployment.
//! These marks never count as automated checks or approval.
use super::{Board, Run, Status, Task};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum Site {
    Preview,
    Trial,
}

impl Site {
    pub fn name(self) -> &'static str {
        match self {
            Self::Preview => "Preview",
            Self::Trial => "Trial",
        }
    }
    pub fn address(self, board: &Board) -> &str {
        match self {
            Self::Preview => &board.address,
            Self::Trial => &board.trial_address,
        }
    }
    /// A stop, a failed deployment or an in-progress replacement invalidates
    /// the last successful target, even if its original URL is unchanged.
    pub fn deployment(self, board: &Board) -> Option<&Run> {
        match self {
            Self::Preview => board
                .runs
                .iter()
                .find(|r| {
                    matches!(
                        r.job.task,
                        Task::Build | Task::Upgrade | Task::Stop | Task::Discard
                    )
                })
                .filter(|r| {
                    matches!(r.job.task, Task::Build | Task::Upgrade)
                        && r.status == Status::Succeeded
                }),
            Self::Trial => board.browser_trial(),
        }
    }
    pub fn other(self) -> Self {
        match self {
            Self::Trial => Self::Preview,
            Self::Preview => Self::Trial,
        }
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq, Serialize, Deserialize)]
pub enum Verdict {
    Works,
    Issue,
}

#[derive(Debug, Clone, Eq, PartialEq, Serialize, Deserialize)]
pub struct Observation {
    pub run: String,
    pub revision: i64,
    pub rule: usize,
    pub verdict: Verdict,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Mark {
    pub site: Site,
    pub run: String,
    pub revision: i64,
    pub rule: usize,
    pub expected: Option<Verdict>,
    pub verdict: Option<Verdict>,
}

impl Board {
    pub fn observed(&self, run: &str, revision: i64, rule: usize) -> Option<Verdict> {
        self.observations
            .iter()
            .find(|o| o.run == run && o.revision == revision && o.rule == rule)
            .map(|o| o.verdict)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::work::Job;

    #[test]
    fn preview_and_trial_results_are_separate_and_end_when_replaced() {
        let run = |task, id: &str, status| Run {
            id: id.to_string(),
            trial: None,
            elapsed: 0,
            source: None,
            job: Job {
                revision: 1,
                task,
                subject: None,
                route: None,
                module: None,
                model: String::new(),
                effort: String::new(),
            },
            scope: String::new(),
            status,
            phase: None,
            impact: Default::default(),
        };
        let mut board = Board {
            runs: vec![
                run(Task::TryApp, "trial", Status::Succeeded),
                run(Task::Build, "live", Status::Succeeded),
            ],
            observations: vec![Observation {
                run: "live".into(),
                revision: 1,
                rule: 0,
                verdict: Verdict::Works,
            }],
            ..Default::default()
        };
        assert_eq!(Site::Preview.deployment(&board).unwrap().id, "live");
        assert_eq!(Site::Trial.deployment(&board).unwrap().id, "trial");
        assert_eq!(board.observed("live", 1, 0), Some(Verdict::Works));
        assert_eq!(board.observed("trial", 1, 0), None);
        assert_eq!(board.observed("live", 2, 0), None);
        board
            .runs
            .insert(0, run(Task::Upgrade, "update", Status::Running));
        assert!(Site::Preview.deployment(&board).is_none());
        assert!(Site::Trial.deployment(&board).is_some());
        board
            .runs
            .insert(0, run(Task::Discard, "stop", Status::Failed));
        assert!(Site::Trial.deployment(&board).is_none());
    }
}
