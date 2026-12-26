//! Build the review from station facts only. Raw agent replies, output,
//! diagnostics and instructions are never text sources for the cockpit.
use super::{Details, Status, Task, Verification};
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
        Failed if r.job.task.browser_trial() => {
            "The trial operation failed. The live app was left alone."
        }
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
            TryApp => "The browser trial started on fresh data. The live app is unchanged.",
            EndTrial => "The trial ended and its temporary data was removed.",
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

pub(super) fn render(
    r: &Details,
    tab: usize,
    verification: Option<Verification>,
    focused: &[(Task, Verification)],
) -> (Vec<String>, Vec<usize>) {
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
    if tab == 2 {
        section(
            "Suggested browser checks",
            "Use disposable data. These steps have not been run by the reviewer.",
        );
        for finding in r
            .card
            .iter()
            .flat_map(|c| &c.findings)
            .filter(|f| !f.steps.is_empty())
        {
            let title = format!(
                "{}    /    {}    /    {}",
                finding.assessment.label(),
                finding.topic.label(),
                finding.moment.label()
            );
            let mut steps = finding
                .steps
                .iter()
                .enumerate()
                .map(|(i, step)| format!("{}. {}", i + 1, step.label()))
                .collect::<Vec<_>>();
            if finding.effect != station::work::briefing::Effect::None {
                steps.push(format!("Watch for    /    {}", finding.effect.label()));
            }
            section(&title, &steps.join("\n"));
        }
    } else if tab == 0 {
        section("Outcome", outcome(run));
        if let Some(card) = &r.card {
            section("Agent assessment", card.advice.label());
            if !card.findings.is_empty() {
                let findings = card
                    .findings
                    .iter()
                    .map(|f| {
                        format!(
                            "{}    /    {}    /    {}",
                            f.assessment.label(),
                            f.topic.label(),
                            f.moment.label()
                        )
                    })
                    .collect::<Vec<_>>();
                section("Product behavior", &findings.join("\n"));
            }
            section("Agent view of test coverage", card.coverage.label());
            if !card.teams.is_empty() {
                let teams = card
                    .teams
                    .iter()
                    .copied()
                    .map(Role::name)
                    .collect::<Vec<_>>();
                section("Teams to involve", &teams.join("    /    "));
            }
        }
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
            Status::Proposed => {
                "R3 prepares a browser trial. Triangle tests a copy. L3 asks for review. Move right to decide."
            }
            Status::Succeeded if run.job.task == Task::TryApp => {
                "Try the app at the trial address in Runs. Press Triangle to send feedback by voice."
            }
            Status::Succeeded if run.trial.is_some() && run.job.task == Task::Review => {
                "Triangle sends this assessment to the original team if the proposal is pending."
            }
            Status::Succeeded if run.trial.is_some() && run.job.task != Task::Test => {
                "Only this check ran. Return to the proposal for full tests before deployment."
            }
            Status::Succeeded if run.trial.is_some() => {
                "Return to the proposal to decide. The approved version is unchanged."
            }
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
            if run.trial.is_some() && run.job.task == Task::Repair {
                section(
                    "Revision",
                    "Accepting this version replaces its earlier drafts. Declining keeps them available.",
                );
            }
            if run.impact.tests {
                section("Coverage", "The proposal includes changes to checks.");
            }
            if !focused.is_empty() {
                let rows = focused
                    .iter()
                    .map(|(task, result)| {
                        let state = match result {
                            Verification::Current(Status::Succeeded) => "Passed",
                            Verification::Current(status) => status.name(),
                            Verification::Earlier => "Earlier version",
                        };
                        format!("{state}    /    {}", task.name())
                    })
                    .collect::<Vec<_>>();
                section("Individual checks", &rows.join("\n"));
            }
            let status = match verification {
                Some(Verification::Earlier) => {
                    "The project has changed since this test. Run it again."
                }
                Some(Verification::Current(Status::Running)) => "Testing a separate copy now.",
                Some(Verification::Current(Status::Succeeded)) => {
                    "The proposal passed its scheduled checks on this version."
                }
                Some(Verification::Current(Status::Failed)) => {
                    "Proposal checks failed. Open the test in Runs before deciding."
                }
                Some(_) => "The last proposal test did not finish.",
                None => "No recent full test. Triangle prepares a check on a separate copy.",
            };
            section("Full test", status);
            section(
                "Decision",
                "Accept updates the working version. Test it before deployment.\nDecline keeps the current version and leaves the preview alone.",
            );
        }
    } else if run.job.task == Task::TryApp {
        section(
            "Browser trial",
            "This copy uses its own data and sign-in. Replacing or ending the trial deletes that temporary data.",
        );
    } else if run.trial.is_some() && run.job.task == Task::Review {
        section(
            "Access",
            "The reviewer can compare both versions. Neither version can be changed.",
        );
    } else if run.trial.is_some() {
        section(
            "Isolation",
            "Test on a private copy. The approved version and preview stay unchanged.",
        );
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
