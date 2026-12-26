//! The last observed test and deployment events, never a claim that a port
//! is reachable. Compare complete source fingerprints, even at one revision.
use super::*;
use station::work::{Board, Run};

struct Event {
    text: String,
    color: C,
}

fn describe(run: Option<&Run>, current: &str) -> Event {
    let Some(run) = run else {
        return Event {
            text: "No recent run".into(),
            color: GREY,
        };
    };
    let task = run.job.task;
    let (action, color) = match (run.status, task) {
        (Status::Succeeded, Task::Stop) => ("Stopped", GREY),
        (Status::Succeeded, Task::Discard) => ("Discarded", GREY),
        (Status::Succeeded, Task::Test) => ("Passed", MINT),
        (Status::Succeeded, _) => ("Started", MINT),
        (Status::Running, _) => ("Running", AMBER),
        (Status::Failed, _) => ("Failed", ROSE),
        (other, _) => (other.name(), GREY),
    };
    if matches!(task, Task::Stop | Task::Discard) {
        return Event {
            text: format!("{}    /    {action}", task.name()),
            color,
        };
    }
    let (source, state) = match run.source.as_deref() {
        Some(s) if !s.is_empty() && s == current => ("Current version", MINT),
        Some(s) if !s.is_empty() => ("Earlier version", AMBER),
        _ => ("Unknown version", GREY),
    };
    Event {
        text: format!("{action}    /    {source}"),
        color: if color == MINT { state } else { color },
    }
}

fn events(board: &Board) -> [Event; 2] {
    let test = board
        .runs
        .iter()
        .take_while(|r| r.job.task != Task::Discard || r.status != Status::Succeeded)
        .find(|r| r.job.task == Task::Test && r.trial.is_none());
    let preview = board.runs.iter().find(|r| {
        matches!(
            r.job.task,
            Task::Build | Task::Upgrade | Task::Stop | Task::Discard
        )
    });
    [
        describe(test, &board.source),
        describe(preview, &board.source),
    ]
}

impl Glass {
    pub(super) fn release_status(&self, board: &Board, x: f32, bottom: f32, w: f32) {
        let y = bottom - 116.;
        if y < 84. || board.source.is_empty() {
            return;
        }
        self.pane(x, y, w, 116.);
        self.text(
            x + 25.,
            y + 23.,
            A::LEFT_CENTER,
            "RELEASE STATUS",
            14.,
            AMBER,
        );
        if board.browser_trial().is_some() {
            self.text(
                x + w - 25.,
                y + 23.,
                A::RIGHT_CENTER,
                &format!("TRIAL    /    {}", board.trial_address),
                14.,
                MINT,
            );
        }
        self.line([x + 25., y + 42.], [x + w - 25., y + 42.], 1., pale(55));
        for (i, event) in events(board).into_iter().enumerate() {
            let y = y + 62. + 28. * i as f32;
            self.text(
                x + 25.,
                y,
                A::LEFT_CENTER,
                ["Full tests", "Last deployment"][i],
                16.,
                GREY,
            );
            self.circle(x + 183., y, 3., event.color);
            self.text(x + 198., y, A::LEFT_CENTER, &event.text, 16., event.color);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use station::work::Job;
    fn run(task: Task, source: &str) -> Run {
        Run {
            trial: None,
            id: String::new(),
            job: Job {
                revision: 5,
                task,
                subject: None,
                route: None,
                module: None,
                model: String::new(),
                effort: String::new(),
            },
            elapsed: 1,
            source: Some(source.into()),
            scope: String::new(),
            status: Status::Succeeded,
            phase: None,
            impact: default(),
        }
    }
    #[test]
    fn proposed_work_cannot_certify_or_obscure_a_release() {
        let mut trial = run(Task::Test, "candidate");
        trial.trial = Some(station::work::Trial {
            proposal: "example".into(),
            base: "approved".into(),
        });
        let mut board = Board {
            source: "approved".into(),
            runs: vec![trial],
            ..Default::default()
        };
        assert_eq!(events(&board)[0].text, "No recent run");
        board.runs.push(run(Task::Test, "approved"));
        assert_eq!(events(&board)[0].color, MINT);
    }
    #[test]
    fn browser_trials_never_replace_release_evidence_or_claim_an_old_address() {
        let mut board = Board {
            runs: vec![run(Task::TryApp, "candidate"), run(Task::Test, "source")],
            ..Default::default()
        };
        assert!(board.browser_trial().is_some());
        assert_eq!(events(&board)[1].text, "No recent run");
        let mut next = run(Task::TryApp, "another");
        next.status = Status::Failed;
        board.runs.insert(0, next);
        assert!(board.browser_trial().is_none());
        board.runs.insert(0, run(Task::TryApp, "new"));
        board.runs.insert(0, run(Task::EndTrial, "source"));
        assert!(board.browser_trial().is_none());
        assert_eq!(events(&board)[1].text, "No recent run");
    }

    #[test]
    fn only_full_tests_and_live_events_identify_a_release() {
        let source = "0000000000b";
        let mut board = Board {
            source: source.into(),
            runs: vec![
                run(Task::Browser, source),
                run(Task::Images, source),
                run(Task::Test, "0000000000a"),
                run(Task::Upgrade, source),
            ],
            ..Default::default()
        };
        let [test, preview] = events(&board);
        assert_eq!(test.color, AMBER);
        assert_eq!(test.text, "Passed    /    Earlier version");
        assert_eq!(preview.color, MINT);
        board.runs.insert(0, run(Task::Build, source));
        board.runs[0].status = Status::Failed;
        assert_eq!(events(&board)[1].color, ROSE);
        board.runs.insert(0, run(Task::Stop, source));
        assert!(events(&board)[1].text.contains("Stopped"));
        board.runs.insert(0, run(Task::Discard, source));
        let [test, preview] = events(&board);
        assert_eq!(test.text, "No recent run");
        assert!(preview.text.contains("Discarded"));
    }
}
