//! Protocol for the short, operator-readable part of a check. Match only the
//! envelope written by the orchestrator. Never include text from child logs.
use station::work::{Check, Phase, Status, Task};

fn passed(label: &str) -> Option<Check> {
    let (name, count) = match label.split_once(" (") {
        None => (label, None),
        Some((name, result)) => {
            let n = result
                .strip_suffix(" tests)")
                .or_else(|| result.strip_suffix(" test)"))?;
            (name, Some(n.parse::<u32>().ok()?))
        }
    };
    let phase = match name {
        "SQL" => Phase::CheckData,
        "api" => Phase::CheckApi,
        "worker" => Phase::CheckWorker,
        "service startup" => Phase::Start,
        "public workflows" => Phase::Public,
        "browser" => Phase::Browser,
        _ => return None,
    };
    Some(Check {
        phase,
        passed: true,
        count,
    })
}

fn failed(cause: &str) -> Option<Phase> {
    [
        ("Failed api checks in ", Phase::CheckApi),
        ("Failed worker checks in ", Phase::CheckWorker),
        ("Failed public checks in ", Phase::Public),
        ("Failed browser workflows in ", Phase::Browser),
        ("Failed to build frontend/checks", Phase::Browser),
        ("Failed to build worker for ", Phase::CheckWorker),
        ("Failed to build api for ", Phase::CheckApi),
        ("Checks passed but cleanup failed", Phase::Cleanup),
        ("Database checks failed", Phase::CheckData),
        ("Docker up failed", Phase::Start),
        ("Docker build failed", Phase::Package),
    ]
    .into_iter()
    .find_map(|(prefix, phase)| cause.starts_with(prefix).then_some(phase))
}

pub(super) fn checks(task: Task, status: Status, message: &str) -> Vec<Check> {
    if !task.disposable() {
        return vec![];
    }
    let mut lines = message.lines();
    let header = lines.next().unwrap_or_default();
    let mut result = vec![];
    if status == Status::Failed {
        let mut cause = header;
        if let Some(prefix) = header.strip_prefix("Stopped after passing ")
            && let Some((summary, end)) = prefix.split_once(": ")
        {
            result.extend(summary.split(", ").filter_map(passed));
            cause = end;
        }
        if let Some(phase) = failed(cause) {
            result.push(Check {
                phase,
                passed: false,
                count: None,
            });
        }
    } else if status == Status::Succeeded {
        if task == Task::TestSchema {
            result.push(Check {
                phase: Phase::CheckData,
                passed: true,
                count: None,
            });
        } else if matches!(
            header,
            "Checks passed on a fresh Docker stack"
                | "Isolated checks passed on fresh data"
                | "Browser checks passed on a fresh Docker stack"
        ) {
            result.extend(
                lines
                    .next()
                    .unwrap_or_default()
                    .split("  /  ")
                    .filter_map(passed),
            );
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn activity_is_never_a_substitute_for_test_evidence() {
        let msg = "Stopped after passing SQL, api (2 tests), worker, service startup, public workflows: Failed browser workflows in frontend/checks: Docker run failed\nprivate log";
        let records = checks(Task::Test, Status::Failed, msg);
        assert_eq!(records.len(), 6);
        assert_eq!(records[1].count, Some(2));
        assert_eq!(records[5].phase, Phase::Browser);
        assert!(!records[5].passed);
        assert!(!serde_json::to_string(&records).unwrap().contains("private"));
        assert!(checks(Task::Review, Status::Succeeded, msg).is_empty());
        assert!(checks(Task::Test, Status::Running, msg).is_empty());
        assert!(checks(Task::Test, Status::Failed, &format!("Error\n{msg}")).is_empty());
    }

    #[test]
    fn only_known_stages_with_numeric_counts_appear() {
        let msg = "Checks passed on a fresh Docker stack\nSQL  /  api (1 test)  /  worker (3 tests)  /  browser (secret tests)  /  private\nbrowser (127 tests)";
        let records = checks(Task::Test, Status::Succeeded, msg);
        assert_eq!(records.len(), 3);
        assert_eq!(records[2].count, Some(3));
    }
}
