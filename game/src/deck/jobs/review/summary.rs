//! Build the review from station facts only. Raw agent replies, output,
//! diagnostics and instructions are never text sources for the cockpit.
use super::{Details, Status, Task};
use station::{project::Role, work::Run};

pub(crate) fn outcome(r: &Run) -> &'static str {
    use Status::*;
    use Task::*;
    if r.status == Running
        && let Some(phase) = r.phase
    {
        return phase.label();
    }
    match r.status {
        Running if r.job.task.read_only_agent() => "Investigating the selected area",
        Running if r.job.task.agent() => "Preparing a proposal",
        Running if r.job.task.disposable() => "Checking a separate copy",
        Running => "Operation in progress",
        Failed if r.job.task.agent() => "The agent stopped before completing the assignment.",
        Failed if r.job.task.disposable() => "Check failed. The live preview was left alone.",
        Failed => "Operation failed. Check the preview before continuing.",
        Proposed => "A proposal is ready. Nothing has been applied.",
        Applied => "Approved. This change still needs testing and deployment.",
        Rejected => "Declined. No change was made.",
        Canceled => "Work canceled.",
        Succeeded => match r.job.task {
            Test => "All scheduled checks passed on a fresh copy.",
            TestSchema => "The database checks passed.",
            TestApi => "The API checks passed.",
            TestWorker => "The background processing checks passed.",
            TestPublic => "The public workflows passed.",
            Browser => "The browser checks passed.",
            Build | Upgrade => "The preview started and responded.",
            Images => "The services built successfully. The preview is unchanged.",
            Stop => "The preview stopped. Project data was kept.",
            Discard => "The build and its data were discarded. The brief was kept.",
            Research => "Research complete. It can guide a new assignment.",
            Review => "Review complete. Findings are available to a repair team.",
            Logs => "Diagnostics collected for a repair team.",
            _ => "The agent finished without proposing a change.",
        },
    }
}

pub(super) fn render(r: &Details, impact: bool) -> (Vec<String>, Vec<usize>) {
    let run = &r.run;
    let mut lines = vec![];
    let mut headings = vec![];
    let mut section = |title: &str, text: &str| {
        if !lines.is_empty() {
            lines.push(String::new());
        }
        headings.push(lines.len());
        lines.push(title.to_owned());
        lines.extend(text.lines().map(str::to_owned));
    };
    let proposal = run.status == Status::Proposed;
    if !impact {
        section("Outcome", outcome(run));
        if !r.checks.is_empty() {
            let evidence = r
                .checks
                .iter()
                .map(|check| {
                    let state = if check.passed { "Passed" } else { "Failed" };
                    let count = check
                        .count
                        .map_or_else(String::new, |n| format!("    /    {n}"));
                    format!("{state}    /    {}{count}", check.phase.label())
                })
                .collect::<Vec<_>>();
            section("Verified stages", &evidence.join("\n"));
            if let Some(role) = r.checks.iter().find(|c| !c.passed).and_then(|c| c.owner()) {
                section(
                    "Suggested team",
                    &format!(
                        "{}    /    Use L1 or R1 on the next screen to choose the team.",
                        role.name()
                    ),
                );
            }
        }
        let step = match run.status {
            Status::Proposed => "Move right to review impact before accepting or declining.",
            Status::Failed if run.job.task.agent() => {
                "Check the assignment and try a smaller scope."
            }
            Status::Failed => {
                "Choose the service to investigate. Triangle attaches the evidence to a repair."
            }
            Status::Succeeded if run.job.task == Task::Research => {
                "Use Triangle to assign the research. Add a decision by voice."
            }
            Status::Succeeded if matches!(run.job.task, Task::Review | Task::Logs) => {
                "Triangle prepares a repair. The agent will receive the original report."
            }
            Status::Applied => "Check the latest test result in Docker before starting a preview.",
            Status::Succeeded if run.job.task == Task::Test => {
                "Compare this run with the approved version before starting a preview."
            }
            Status::Succeeded if matches!(run.job.task, Task::Build | Task::Upgrade) => {
                "Try the product in the browser. Record any issue on its station."
            }
            Status::Succeeded if run.job.task.disposable() => {
                "Run the full checks before publishing the preview."
            }
            _ => "Return to Runs to follow the other teams.",
        };
        section("Next action", step);
    } else if run.impact.shared || !run.impact.services.is_empty() {
        let mut affected = run
            .impact
            .services
            .iter()
            .copied()
            .map(Role::name)
            .collect::<Vec<_>>();
        if run.impact.shared {
            affected.push("Shared project");
        }
        section("Affected services", &affected.join("    /    "));
        if affected.contains(&Role::Postgres.name()) {
            section(
                "Stored data",
                "Database work is included. Rehearse any upgrade on a separate copy.",
            );
        }
        if run.impact.upgrade {
            section("Upgrade", "Changes include a database upgrade.");
        }
        if run.impact.deployment {
            section("Deployment", "The way services are packaged may change.");
        }
        if run.impact.dependencies {
            section("Dependencies", "The list of required packages may change.");
        }
        if proposal {
            section(
                "Verification",
                if run.impact.tests {
                    "This proposal touches checks. Their results are still unknown."
                } else {
                    "No change to known checks detected. Verify the behavior before release."
                },
            );
            section(
                "Decision",
                "Accept updates the working version. Test it before deployment.\nDecline keeps the current version and leaves the preview alone.",
            );
        }
    } else if run.job.task.disposable() {
        section(
            "Isolation",
            "These checks use a separate environment. They cannot update the live preview.",
        );
    } else if run.job.task.read_only_agent() {
        section(
            "Access",
            "Read-only investigation. The agent cannot change the project.",
        );
    } else {
        section("Assignment", run.job.task.name());
    }
    (lines, headings)
}
