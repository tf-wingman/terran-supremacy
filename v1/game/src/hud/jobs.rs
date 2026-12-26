mod release;
use super::*;
use crate::deck::{desk::Desk, jobs::Tab};
use station::work::{Job, Status, Task};

fn change_scope(job: &Job, s: &Station) -> Option<String> {
    if !matches!(job.task, Task::Implement | Task::Repair) {
        return None;
    }
    if let Some(link) = job.route {
        return Some(format!(
            "One agent    /    {}    /    Both services",
            s.route_name(link)
        ));
    }
    let area = match job.subject {
        None => match s.project.as_ref()?.services.len() {
            0 => "Whole project".into(),
            1 => "One service and shared work".into(),
            count => format!("All {count} services and shared work"),
        },
        Some(id) => match &job.module {
            Some(label) if s.role(id)?.module_root().is_none() => {
                format!("{}    /    {label}    /    Shared store", s.get(id)?.name)
            }
            Some(label) => format!("{}    /    {label}", s.get(id)?.name),
            None => format!("{} only", s.get(id)?.name),
        },
    };
    Some(format!("One agent    /    {area}"))
}

fn hint(task: Task) -> &'static str {
    match task {
        Task::Research => {
            "Compare options against the approved project. Add a question with Square. Get a recommendation, owner assignments and checks. Read-only, no web access."
        }
        Task::Contract => {
            "Agree how services exchange information and how to check it. Review this before independent teams start."
        }
        Task::Implement => {
            "Create or extend the software described by the station and its accepted notes. Review the impact before accepting a proposal."
        }
        Task::Shared => {
            "Choose Web, API or Worker. Build common features. Each module stays under its own team."
        }
        Task::Review => {
            "Compare the product with the brief and recent checks. Report risks without changing the product."
        }
        Task::Repair => {
            "Use recent test and runtime diagnostics to propose a repair in this scope."
        }
        Task::TryApp => {
            "Start a separate copy with fresh data. This replaces any previous browser trial. The live app stays online."
        }
        Task::EndTrial => {
            "Stop the separate trial and erase only its temporary data. The live app and approved work are unchanged."
        }
        Task::Build => {
            "Build the approved version with Docker and start the connected services. Only the web application is published."
        }
        Task::Upgrade => {
            "Stop the preview. Back up Postgres inside its volume. Rehearse the data upgrade on a restored copy, then on the project if the schemas match. Start the new build. A failed upgrade leaves the app offline. Discard removes backups."
        }
        Task::Test => {
            "Build a disposable copy with fresh databases. Run the application checks and remove the test containers."
        }
        Task::TestSchema => {
            "Run the database checks on a fresh PostgreSQL volume. Leave the live project and application containers alone."
        }
        Task::TestApi => {
            "Test API behavior with fresh data services and no live consumers. Run the full suite before deployment."
        }
        Task::TestWorker => {
            "Test background jobs with fresh data services and no live consumers. Run the full suite before deployment."
        }
        Task::TestPublic => {
            "Start the approved services on a private network and exercise public workflows through Web. Skip isolated and browser tests."
        }
        Task::Browser => {
            "Try the product in a disposable browser on fresh services without the other suites. The live preview stays online. Run all tests before deployment."
        }
        Task::Images => {
            "Build the approved Docker images without starting services. Catch dependency and compiler errors while agents work. The current preview stays online."
        }
        Task::Logs => {
            "Collect private diagnostics for a repair. Include them by choosing this run."
        }
        Task::Stop => "Stop this project's containers. Keep the build and its saved data.",
        Task::Discard => {
            "Permanently delete this project’s build, containers, images and stored data. Retain the station, notes and run history."
        }
    }
}

impl Glass {
    pub(super) fn activity_origin(&self) -> (f32, f32, f32) {
        let w = 490.;
        ((self.w - w) * 0.5 + 31., self.h - 155., w)
    }

    pub(super) fn activity(&self, p: &crate::deck::jobs::Panel) {
        let Some(latest) = p.board.runs.first() else {
            return;
        };
        let (running, waiting) = p.counts();
        let current = p
            .board
            .runs
            .iter()
            .find(|r| r.status == Status::Running)
            .or_else(|| p.board.runs.iter().find(|r| p.board.needs_review(r)))
            .unwrap_or(latest);
        let (status, color) = match current.status {
            Status::Running => (
                format!(
                    "{running} ACTIVE    /    {waiting} TO REVIEW    /    {}",
                    current.duration()
                ),
                MINT,
            ),
            Status::Proposed => (format!("{waiting} TO REVIEW"), AMBER),
            Status::Failed => ("FAILED".into(), ROSE),
            other => (other.name().to_uppercase(), GREY),
        };
        let title = format!(
            "{}    /    {}",
            shorten(&current.scope, 21),
            current.label()
        );
        let description = if current.status == Status::Running {
            shorten(crate::deck::jobs::review::outcome(current), 56)
        } else if matches!(current.job.task, Task::Build | Task::Upgrade)
            && current.status == Status::Succeeded
        {
            p.board.address.clone()
        } else {
            format!(
                "{}    /    R{:03}",
                current.status.name(),
                current.job.revision
            )
        };
        let (x, y, w) = self.activity_origin();
        self.box_at(x, y, w, 75., ink(223));
        self.box_at(x, y, 2., 75., color);
        self.circle(x + 18., y + 18., 3., color);
        self.text(x + 31., y + 18., A::LEFT_CENTER, &status, 12., color);
        self.text(x + 14., y + 39., A::LEFT_CENTER, &title, 18., WHITE);
        self.text(x + 14., y + 60., A::LEFT_CENTER, &description, 13., GREY);
        self.ps(x + w - 98., y + 24., "T");
        self.ps(x + w - 75., y + 24., "T");
        self.text(x + w - 56., y + 24., A::LEFT_CENTER, "Runs", 15., WHITE);
    }

    pub(super) fn jobs(&self, d: &Desk, s: &Station, x: f32, y: f32, h: f32) {
        let p = &d.panel;
        let runs = &p.board.runs;
        let tasks = p.tasks();
        let spacing = if p.tab == Tab::Runs { 62. } else { 48. };
        let count = (h / spacing).floor() as usize;
        let start = (d.row + 1).saturating_sub(count);
        if p.length() == 0 {
            self.text(x + 28., y + 28., A::LEFT_CENTER, "No runs yet", 18., GREY);
        }
        for i in (start..p.length()).take(count) {
            let selected = i == d.row;
            let y = y + spacing * (0.5 + (i - start) as f32);
            if p.tab == Tab::Runs {
                let run = &runs[i];
                let task = run.label();
                let (label, detail) = if run.job.subject.is_some() {
                    (run.scope.as_str(), task)
                } else {
                    (task, run.scope.as_str())
                };
                let earlier = p.board.newer_draft(run);
                let color = match run.status {
                    Status::Proposed if earlier => GREY,
                    Status::Proposed => AMBER,
                    Status::Failed => ROSE,
                    Status::Running => MINT,
                    _ => GREY,
                };
                if selected {
                    self.box_at(x + 16., y - 29., 432., 58., AMBER);
                }
                let mute = if selected { BASE } else { GREY };
                self.text(
                    x + 30.,
                    y - 10.,
                    A::LEFT_CENTER,
                    &shorten(label, 28),
                    17.,
                    if selected { BASE } else { WHITE },
                );
                self.text(
                    x + 30.,
                    y + 12.,
                    A::LEFT_CENTER,
                    &shorten(detail, 37),
                    14.,
                    mute,
                );
                self.text(
                    x + 430.,
                    y - 10.,
                    A::RIGHT_CENTER,
                    if earlier {
                        "Earlier draft"
                    } else {
                        run.status.name()
                    },
                    14.,
                    if selected { BASE } else { color },
                );
                self.text(
                    x + 430.,
                    y + 12.,
                    A::RIGHT_CENTER,
                    &run.duration(),
                    13.,
                    mute,
                );
                continue;
            }
            let (label, tag) = if let Some(task) = tasks.get(i) {
                (
                    task.name().to_string(),
                    if task == &Task::Discard {
                        "PURGE"
                    } else if task == &Task::Upgrade {
                        "DATABASE"
                    } else if *task == Task::Review
                        && selected
                        && p.pending.as_ref().is_some_and(|r| r.report_from.is_some())
                    {
                        "PROPOSAL"
                    } else if task.browser_trial() {
                        "TRIAL"
                    } else if task.disposable() && p.choosing_check() {
                        "PROPOSAL"
                    } else if !task.agent() || task == &Task::Contract || d.scope.is_none() {
                        "PROJECT"
                    } else if p.route.is_some() {
                        "LINK"
                    } else if p.module.is_some() {
                        "MODULE"
                    } else {
                        "SERVICE"
                    },
                )
            } else if i == tasks.len() {
                ("Model".into(), p.model.as_str())
            } else {
                ("Reasoning".into(), p.effort.as_str())
            };
            if selected {
                self.box_at(
                    x + 16.,
                    y - 21.,
                    432.,
                    42.,
                    if tag == "PURGE" { ROSE } else { AMBER },
                );
            }
            self.text(
                x + 30.,
                y,
                A::LEFT_CENTER,
                &shorten(&label, 28),
                18.,
                if selected { BASE } else { WHITE },
            );
            self.text(
                x + 430.,
                y,
                A::RIGHT_CENTER,
                &shorten(tag, 24),
                13.,
                if selected {
                    BASE
                } else if tag == "PURGE" {
                    ROSE
                } else {
                    GREY
                },
            );
        }

        if let Some(field) = d.voice {
            self.recording(d, field);
            return;
        }
        let mut warning = false;
        let project_edit = p.pending.as_ref().is_some_and(|r| {
            matches!(r.job.task, Task::Implement | Task::Repair) && r.job.subject.is_none()
        });
        let (headline, caption, body) = if let Some(e) = &p.error {
            warning = true;
            ("Request failed".into(), "WORKBENCH".into(), e.clone())
        } else if p.busy {
            (
                "Sending request".into(),
                "WORKBENCH".into(),
                "Waiting for the station server.".into(),
            )
        } else if p.tab == Tab::Runs {
            if let Some(r) = runs.get(d.row) {
                warning = r.status == Status::Failed;
                (
                    r.label().into(),
                    format!(
                        "R{:03}   /   {}   /   {}   /   {}",
                        r.job.revision,
                        shorten(&r.scope, 22),
                        r.status.name(),
                        r.duration()
                    ),
                    {
                        let activity = if p.board.newer_draft(r) {
                            "The team has a newer draft. Square selects the next proposal awaiting review."
                        } else {
                            crate::deck::jobs::review::outcome(r)
                        };
                        if r.job.task == Task::TryApp && r.status == Status::Succeeded {
                            if p.board
                                .browser_trial()
                                .is_some_and(|trial| trial.id == r.id)
                            {
                                format!("{activity}\n{}", p.board.trial_address)
                            } else {
                                "This was an earlier browser trial. Check the most recent trial in Runs.".into()
                            }
                        } else {
                            let version = if r.trial.is_some() {
                                "Proposal"
                            } else if r.source.as_deref() == Some(&p.board.source) {
                                "Current version"
                            } else {
                                "Earlier version"
                            };
                            format!("{activity}\n{version}")
                        }
                    },
                )
            } else {
                (
                    "Run history".into(),
                    "WORKBENCH".into(),
                    "Select an action under Codex or Docker to start a run.".into(),
                )
            }
        } else if let Some(task) = p
            .pending
            .as_ref()
            .map(|request| request.job.task)
            .or_else(|| tasks.get(d.row).copied())
        {
            warning = matches!(task, Task::Discard | Task::Upgrade | Task::EndTrial);
            let try_proposal =
                task == Task::TryApp && p.pending.as_ref().is_some_and(|r| r.report_from.is_some());
            let test_proposal =
                task.disposable() && p.pending.as_ref().is_some_and(|r| r.report_from.is_some());
            let review_proposal =
                task == Task::Review && p.pending.as_ref().is_some_and(|r| r.report_from.is_some());
            let revision = p.pending.as_ref().is_some_and(|r| r.revise);
            let label = if revision {
                "Revise this proposal?".into()
            } else if review_proposal {
                "Review this proposal?".into()
            } else if try_proposal {
                "Try this proposal?".into()
            } else if test_proposal {
                if task == Task::Test {
                    "Test this proposal?".into()
                } else {
                    format!("{}?", task.name())
                }
            } else if project_edit {
                match task {
                    Task::Implement => "Implement across the whole project?",
                    _ => "Fix failures across the whole project?",
                }
                .into()
            } else if p.pending.is_some() {
                format!("{}?", task.name())
            } else {
                task.name().into()
            };
            let scope = if !review_proposal
                && (!task.agent() || task == Task::Contract || d.scope.is_none())
            {
                s.name.clone()
            } else {
                d.title(s)
            };
            let dest = if task.agent() {
                format!("{}   /   {}", p.model, p.effort)
            } else if task.browser_trial() {
                p.board.trial_address.clone()
            } else if task.disposable() {
                "Isolated checks".into()
            } else {
                p.board.address.clone()
            };
            let mut body = hint(task).to_string();
            if let Some(note) = p.pending.as_ref().and_then(|r| r.instruction.as_ref()) {
                body = format!("This run only   /   {note}");
            }
            if let Some(request) = &p.pending
                && let Some(i) = request.rule_index
                && request.job.revision == s.revision
                && let Some((page, text)) = d.spec.rule(i)
            {
                let rule = format!(
                    "Rule {:02}   /   {}\n{text}",
                    i + 1,
                    shorten(&page.title, 38)
                );
                body = if request.instruction.is_none() {
                    rule
                } else {
                    format!("{rule}\n\n{body}")
                };
            }
            if let Some(id) = p.pending.as_ref().and_then(|r| r.report_from.as_ref()) {
                let description = runs.iter().find(|r| r.id == *id).map_or_else(
                    || "Earlier report".into(),
                    |r| {
                        format!(
                            "{}   /   {}   /   R{:03}",
                            shorten(&r.scope, 20),
                            r.label(),
                            r.job.revision
                        )
                    },
                );
                if p.pending
                    .as_ref()
                    .is_some_and(|r| r.instruction.is_none() && r.rule_index.is_none())
                {
                    body = if revision {
                        "Give the original team its draft and this report. The team can propose a replacement. Your preview stays live."
                    } else if review_proposal {
                        "An independent agent compares the proposed behavior and checks with the approved version. This is read-only."
                    } else if try_proposal {
                        "Start this proposal with fresh data. Any previous trial and its temporary data will be removed. The working version and live app stay unchanged."
                    } else if test_proposal {
                        if task == Task::Test {
                            "Run all scheduled checks on a disposable copy with this proposal. Keep the approved version and the preview unchanged."
                        } else {
                            "Run only the selected check on a copy of this proposal. This result can guide a repair. Use full tests before deployment."
                        }
                    } else if task == Task::Implement {
                        "Use this research and the current version. Add your decision with Square."
                    } else {
                        "Propose a fix using this report and the latest approved version."
                    }
                    .into();
                }
                body = format!("Attached   /   {description}\n{body}");
            }
            if let Some(area) = p.pending.as_ref().and_then(|r| change_scope(&r.job, s)) {
                body = format!("{area}\n{body}");
            }
            (
                label,
                format!("{}    /    {}", shorten(&scope, 24), dest),
                body,
            )
        } else {
            ("Codex settings".to_owned(),format!("{} AVAILABLE MODELS",p.board.models.len()),"Press Cross to cycle through supported options. The choice applies to the next job.".to_owned())
        };
        let w = 604.;
        let x = self.w - w - 36.;
        let lines = self
            .p
            .layout(
                body.clone(),
                FontId::proportional(18. * self.k),
                WHITE,
                (w - 50.) * self.k,
            )
            .size()
            .y
            / self.k;
        let height = (lines + 130.).max(228.);
        let y = self.h - height - 78.;
        if p.tab == Tab::Docker {
            self.release_status(&p.board, x, y - 14., w);
        }
        self.pane(x, y, w, height);
        self.text(
            x + 25.,
            y + 30.,
            A::LEFT_CENTER,
            &shorten(&caption, 64),
            14.,
            if warning { ROSE } else { AMBER },
        );
        self.text(x + 25., y + 75., A::LEFT_CENTER, &headline, 29., WHITE);
        self.paragraph(
            self.rect(x + 25., y + 106., w - 50., height - 114.),
            &body,
            18.,
            WHITE,
            0.,
        );
        if let Some(request) = &p.pending {
            if request.job.task.agent() {
                let mut controls = vec![
                    (
                        "X",
                        if project_edit {
                            "Run on whole project"
                        } else {
                            "Run"
                        },
                    ),
                    (
                        "S",
                        if request.instruction.is_some() {
                            "Replace instruction"
                        } else {
                            "Add voice instruction"
                        },
                    ),
                ];
                if d.can_retarget(s) {
                    controls.push(("L1 R1", "Scope"));
                }
                if let Some(label) = crate::deck::jobs::teams::Teams::split_label(d, s) {
                    controls.push(("L3", label));
                }
                controls.push(("O", "Cancel"));
                self.legend(&controls);
                return;
            }
            if p.choosing_check() {
                self.legend(&[
                    ("L1 R1", "Choose check"),
                    ("X", "Run on proposal"),
                    ("O", "Cancel"),
                ]);
                return;
            }
            self.legend(&[
                if request.job.task == Task::Discard {
                    ("S", "Delete build and data")
                } else if request.job.task == Task::EndTrial {
                    ("S", "End trial and erase trial data")
                } else if request.job.task == Task::Upgrade {
                    ("S", "Back up and upgrade")
                } else {
                    ("X", "Confirm")
                },
                ("O", "Cancel"),
            ]);
        } else if p.tab == Tab::Runs {
            let mut legend = vec![("D-PAD", "Tabs and rows"), ("X", "Inspect"), ("O", "Back")];
            if p.counts().1 > 0 {
                legend.insert(2, ("S", "Next review"));
            }
            self.legend(&legend);
        } else {
            let mut legend = vec![
                ("L1 R1", "Scope"),
                ("D-PAD", "Tabs and rows"),
                ("X", "Choose"),
                ("O", "Back"),
            ];
            if p.tab == Tab::Codex && !d.modules(s).is_empty() {
                legend.insert(1, ("L3", "Module"));
                if d.can_split_modules(s) && p.module.is_none() && p.route.is_none() {
                    legend.insert(4, ("S", "Assign modules"));
                }
            }
            self.legend(&legend);
        }
    }
}
