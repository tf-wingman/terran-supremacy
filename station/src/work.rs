//! Controller protocol shared by the cockpit and the local IDE.
use crate::{Id, Station, project::Role};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
pub mod briefing;
pub mod playtest;

/// Independent service and module jobs share the workbench slots.
pub const MAX_ACTIVE: usize = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Task {
    Contract,
    Implement,
    Review,
    Repair,
    Shared,
    Research,
    Build,
    TryApp,
    EndTrial,
    Images,
    Test,
    TestSchema,
    TestApi,
    TestWorker,
    TestPublic,
    Browser,
    Upgrade,
    Logs,
    Stop,
    Discard,
}

impl Task {
    pub fn name(self) -> &'static str {
        match self {
            Self::Contract => "Plan contracts",
            Self::Implement => "Implement",
            Self::Review => "Audit behavior",
            Self::Repair => "Fix failures",
            Self::Shared => "Build foundation",
            Self::Research => "Research options",
            Self::Build => "Build and start",
            Self::TryApp => "Try in browser",
            Self::EndTrial => "End browser trial",
            Self::Images => "Check images",
            Self::Test => "Run tests",
            Self::TestSchema => "Test schema only",
            Self::TestApi => "Test API only",
            Self::TestWorker => "Test Worker only",
            Self::TestPublic => "Test public workflows",
            Self::Browser => "Test browser only",
            Self::Upgrade => "Upgrade and start",
            Self::Logs => "Collect diagnostics",
            Self::Stop => "Stop containers",
            Self::Discard => "Discard build",
        }
    }

    pub fn agent(self) -> bool {
        matches!(
            self,
            Self::Contract
                | Self::Implement
                | Self::Review
                | Self::Research
                | Self::Repair
                | Self::Shared
        )
    }

    pub fn read_only_agent(self) -> bool {
        matches!(self, Self::Review | Self::Research)
    }

    /// These operations own a separate Compose project, with a private,
    /// immutable staging directory and no preview ports or volumes.
    pub fn disposable(self) -> bool {
        matches!(
            self,
            Self::Test
                | Self::TestSchema
                | Self::TestApi
                | Self::TestWorker
                | Self::TestPublic
                | Self::Browser
                | Self::Images
        )
    }

    /// These actions can run against a private draft, without updating the
    /// working tree or deploying the draft over the current application.
    pub fn accepts_proposal(self) -> bool {
        self.disposable() || matches!(self, Self::Review | Self::TryApp)
    }

    pub fn browser_trial(self) -> bool {
        matches!(self, Self::TryApp | Self::EndTrial)
    }

    pub fn alongside(self, other: Self) -> bool {
        // Browser trials, automated checks and live deployments have separate
        // identities. Keep deployment and cleanup exclusive with new trials.
        if self.browser_trial() || other.browser_trial() {
            let sibling = if self.browser_trial() { other } else { self };
            return sibling.agent() || sibling.disposable();
        }
        // An audit or research job reads a private copy of its starting tree.
        // It consumes a worker slot but never owns a writable directory.
        (self.disposable() && other.agent())
            || (self.agent() && other.disposable())
            || (self.agent()
                && other.agent()
                && (self.read_only_agent() || other.read_only_agent()))
    }

    pub fn writable(self, role: Option<Role>, path: &str) -> bool {
        match self {
            Self::Contract => path == "CONTRACT.md",
            Self::Shared => role.is_some_and(|r| {
                r.owns(path)
                    && r.module_root()
                        .is_some_and(|root| path != root && !path.starts_with(&format!("{root}/")))
            }),
            Self::Implement | Self::Repair => role.is_none_or(|r| r.owns(path)),
            _ => false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Model {
    pub id: String,
    pub efforts: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Job {
    pub revision: i64,
    pub task: Task,
    pub subject: Option<Id>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub route: Option<crate::Link>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub module: Option<String>,
    pub model: String,
    pub effort: String,
}

/// A short instruction for this run goes into the recorded input only.
/// Keep the persistent architecture and the public run list free of it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Launch {
    #[serde(flatten)]
    pub job: Job,
    /// A zero-based index in the accepted specification at job.revision.
    /// Separate from the optional voice instruction and retained on splits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rule_index: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instruction: Option<String>,
    /// A specific report selected in Runs. Only the server resolves its text.
    #[serde(
        alias = "repair_from",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub report_from: Option<String>,
    /// Include a pending proposal in this repair. The server verifies the
    /// report, owner and proposal before giving the team a private copy.
    #[serde(default)]
    pub revise: bool,
}

impl Launch {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.revise && (self.job.task != Task::Repair || self.report_from.is_none()) {
            return Err("Choose a proposal test or review to revise");
        }
        if let Some(id) = &self.report_from
            && ((!self.job.task.accepts_proposal()
                && !matches!(self.job.task, Task::Repair | Task::Implement))
                || id.len() != 36
                || !id.bytes().all(|c| c.is_ascii_hexdigit() || c == b'-'))
        {
            return Err("Choose a completed report that supports this action");
        }
        if self.rule_index.is_some() && !self.job.task.agent() {
            return Err("Choose a Codex action to use this requirement");
        }
        if let Some(note) = self.instruction.as_deref() {
            if !self.job.task.agent() {
                return Err("Run instructions are for Codex only");
            }
            if !crate::valid_text(note, 500) {
                return Err("Use one short instruction of up to 500 characters");
            }
        }
        Ok(())
    }
}

/// Freeze ownership at launch. A graph edit during a run must not change
/// its write boundary or allow a new worker into the same directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Scope {
    Project,
    Service(Role),
    Route(Role, Role),
    Module(Role, String),
}

impl Scope {
    pub fn independent(&self, other: &Self) -> bool {
        use Scope::*;
        match (self, other) {
            (Project, _) | (_, Project) => false,
            (Route(a, b), scope) | (scope, Route(a, b)) => {
                Service(*a).independent(scope) && Service(*b).independent(scope)
            }
            (Module(a, x), Module(b, y)) => a != b || x != y,
            (Service(a), Service(b) | Module(b, _)) | (Module(b, _), Service(a)) => a != b,
        }
    }
    pub fn writable(&self, task: Task, path: &str) -> bool {
        match self {
            Self::Project => task.writable(None, path),
            Self::Service(role) => task.writable(Some(*role), path),
            Self::Route(from, to) => {
                task.writable(Some(*from), path) || task.writable(Some(*to), path)
            }
            Self::Module(role, dir) => {
                task.writable(Some(*role), path)
                    && path
                        .strip_prefix(dir)
                        .is_some_and(|tail| tail.starts_with('/'))
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Status {
    Running,
    Proposed,
    Applied,
    Rejected,
    Succeeded,
    Failed,
    Canceled,
}

impl Status {
    pub fn name(self) -> &'static str {
        match self {
            Self::Running => "Running",
            Self::Proposed => "Needs review",
            Self::Applied => "Applied",
            Self::Rejected => "Declined",
            Self::Succeeded => "Complete",
            Self::Failed => "Failed",
            Self::Canceled => "Canceled",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Trial {
    pub proposal: String,
    pub base: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Run {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trial: Option<Trial>,
    /// Whole seconds spent in the worker. Stops on completion, before review.
    #[serde(default)]
    pub elapsed: u64,
    #[serde(default)]
    pub source: Option<String>,
    pub job: Job,
    pub scope: String,
    pub status: Status,
    #[serde(default)]
    pub phase: Option<Phase>,
    #[serde(default)]
    pub impact: Impact,
}

/// Facts computed by Terran. No untrusted names, diagnostics or file contents.
#[derive(Default, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Impact {
    pub services: Vec<Role>,
    pub shared: bool,
    pub tests: bool,
    pub dependencies: bool,
    pub deployment: bool,
    pub upgrade: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Phase {
    Inspect,
    Develop,
    Package,
    PrepareData,
    CheckData,
    CheckApi,
    CheckWorker,
    Start,
    Public,
    Browser,
    Cleanup,
    Upgrade,
    Diagnostics,
}

impl Phase {
    pub fn label(self) -> &'static str {
        match self {
            Self::Inspect => "Reviewing the current design",
            Self::Develop => "Preparing changes",
            Self::Package => "Building service images",
            Self::PrepareData => "Preparing data services",
            Self::CheckData => "Checking the database",
            Self::CheckApi => "Testing the API",
            Self::CheckWorker => "Testing background jobs",
            Self::Start => "Starting services",
            Self::Public => "Testing user workflows",
            Self::Browser => "Testing in a browser",
            Self::Cleanup => "Removing temporary test data",
            Self::Upgrade => "Upgrading stored data",
            Self::Diagnostics => "Collecting diagnostics",
        }
    }
}

impl Run {
    pub fn label(&self) -> &'static str {
        if self.trial.is_some() {
            match self.job.task {
                Task::Review => "Review proposal",
                Task::Repair => "Revise proposal",
                Task::TryApp => "Try proposal",
                Task::Browser => "Browser on proposal",
                Task::TestWorker => "Worker on proposal",
                Task::TestApi => "API on proposal",
                Task::TestPublic => "Workflows on proposal",
                Task::TestSchema => "Schema on proposal",
                Task::Images => "Images on proposal",
                _ => "Test proposal",
            }
        } else {
            self.job.task.name()
        }
    }
    pub fn duration(&self) -> String {
        format!("{:02}:{:02}", self.elapsed / 60, self.elapsed % 60)
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Board {
    #[serde(default)]
    pub source: String,
    pub address: String,
    #[serde(default)]
    pub trial_address: String,
    /// Optional actions supported by this approved version.
    #[serde(default)]
    pub available: Vec<Task>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub observations: Vec<playtest::Observation>,
    pub runs: Vec<Run>,
    pub models: Vec<Model>,
}

impl Board {
    /// A pending revision is a complete alternative to the older draft.
    /// Keep both in history until the player decides. Declining a revision
    /// makes the preceding proposal current again.
    pub fn newer_draft(&self, run: &Run) -> bool {
        run.status == Status::Proposed
            && self.runs.iter().any(|r| {
                r.job.task == Task::Repair
                    && r.status == Status::Proposed
                    && r.trial.as_ref().is_some_and(|t| t.proposal == run.id)
            })
    }
    pub fn needs_review(&self, run: &Run) -> bool {
        run.status == Status::Proposed && !self.newer_draft(run)
    }

    /// Only the last browser operation can own this address. A new attempt,
    /// including a failed one, may already have removed the previous copy.
    pub fn browser_trial(&self) -> Option<&Run> {
        self.runs
            .iter()
            .find(|r| r.job.task.browser_trial() || r.job.task == Task::Discard)
            .filter(|r| r.job.task == Task::TryApp && r.status == Status::Succeeded)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Report {
    pub run: Run,
    #[serde(default)]
    pub checks: Vec<Check>,
    #[serde(default)]
    pub card: Option<briefing::Card>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Check {
    pub phase: Phase,
    pub passed: bool,
    pub count: Option<u32>,
}

impl Check {
    pub fn owner(&self) -> Option<Role> {
        match self.phase {
            Phase::CheckData => Some(Role::Postgres),
            Phase::CheckApi => Some(Role::Api),
            Phase::CheckWorker => Some(Role::Worker),
            Phase::Browser => Some(Role::Web),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub enum Decision {
    Apply,
    Reject,
    Cancel,
}

impl Role {
    pub fn module_root(self) -> Option<&'static str> {
        match self {
            Self::Web => Some("frontend/src/modules"),
            Self::Api => Some("backend/modules"),
            Self::Worker => Some("worker/modules"),
            _ => None,
        }
    }
}

impl Station {
    pub fn assignment(&self, job: &Job) -> Result<Scope, &'static str> {
        if job.task == Task::Shared
            && (job.module.is_some()
                || job
                    .subject
                    .and_then(|id| self.role(id))
                    .and_then(Role::module_root)
                    .is_none())
        {
            return Err("Select an entire code service for shared work");
        }
        if job.revision != self.revision {
            return Err("Station changed. Review and retry");
        }
        if let Some(route) = job.route {
            if !matches!(
                job.task,
                Task::Implement | Task::Repair | Task::Review | Task::Research
            ) || job.module.is_some()
                || !job
                    .subject
                    .is_some_and(|id| id == route.from || id == route.to)
                || !self.links.contains(&route)
            {
                return Err("Choose an existing service connection");
            }
            let role = |id| self.role(id).ok_or("Connect two project services");
            return Ok(Scope::Route(role(route.from)?, role(route.to)?));
        }
        if job.subject.is_none() && job.module.is_none() {
            return Ok(Scope::Project);
        }
        if !job.task.agent() || job.task == Task::Contract {
            return Err("This task needs project scope");
        }
        let id = job.subject.ok_or("Select the module's service")?;
        let role = self.role(id).ok_or("Select a project service")?;
        match &job.module {
            // Data modules describe one responsibility in a shared store.
            // Reserve the owning service so two writers cannot race its schema.
            Some(name) if matches!(role, Role::Postgres | Role::Redis) => self
                .get(id)
                .filter(|node| node.modules.iter().any(|m| m.name == *name))
                .map(|_| Scope::Service(role))
                .ok_or("Select an installed data module"),
            Some(name) => self
                .module_directory(id, name)
                .map(|dir| Scope::Module(role, dir))
                .ok_or("Select an installed module with a unique source folder"),
            None => Ok(Scope::Service(role)),
        }
    }

    /// Code modules can be developed independently. The data services keep
    /// a single schema and queue protocol under the owning team's control.
    pub fn module_directory(&self, id: Id, name: &str) -> Option<String> {
        let prefix = self.role(id)?.module_root()?;
        let modules = &self.get(id)?.modules;
        let slug = |label: &str| {
            label
                .split(|c: char| !c.is_ascii_alphanumeric())
                .filter(|part| !part.is_empty())
                .map(str::to_ascii_lowercase)
                .collect::<Vec<_>>()
                .join("_")
        };
        let key = slug(name);
        if !key.starts_with(|c: char| c.is_ascii_alphabetic()) {
            return None;
        }
        let mut matches = modules.iter().filter(|m| slug(&m.name) == key);
        if matches.next()?.name != name || matches.next().is_some() {
            return None;
        }
        Some(format!("{prefix}/{key}"))
    }

    /// Preserve all service intent and edges so teams can agree on interfaces.
    /// Camera angles, hardware, generated text and secrets have no place here.
    pub fn design(&self, job: &Job) -> Result<Value, &'static str> {
        let project = self
            .project
            .as_ref()
            .ok_or("Open a software workspace first")?;
        self.assignment(job)?;
        let services: Vec<_> = self
            .structures
            .iter()
            .map(|node| {
                json!({
                    "id": node.id,
                    "name": node.name,
                    "role": self.role(node.id),
                    "directory": self.role(node.id).map(Role::directory),
                    "technology": node.specialization,
                    "modules": node.modules.iter().map(|m| &m.name).collect::<Vec<_>>(),
                    "moduleRequirements":node.modules.iter().filter(|m|!m.requirements.is_empty())
                        .map(|m|(&m.name,&m.requirements)).collect::<std::collections::BTreeMap<_,_>>(),
                    "moduleDirectories": node.modules.iter().filter_map(|m|
                        self.module_directory(node.id,&m.name).map(|dir|(&m.name,dir))
                    ).collect::<std::collections::BTreeMap<_,_>>(),
                    "requirements": node.notes
                })
            })
            .collect();
        Ok(json!({
            "project": self.name, "requirements": project.requirements,
            "revision": self.revision, "services": services,
            "dependencies": self.links, "selectedService": job.subject,
            "routeRequirements": project.routes,
            "selectedModule":job.module, "selectedRoute":job.route,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_snapshot_readers_can_share_another_agents_write_scope() {
        for reader in [Task::Review, Task::Research] {
            for writer in [Task::Contract, Task::Shared, Task::Implement, Task::Repair] {
                assert!(reader.alongside(writer));
                assert!(writer.alongside(reader));
                assert!(!writer.alongside(Task::Repair));
            }
            assert!(reader.alongside(Task::Review));
            for preview in [
                Task::Build,
                Task::Stop,
                Task::Logs,
                Task::Upgrade,
                Task::Discard,
            ] {
                assert!(!reader.alongside(preview));
                assert!(!preview.alongside(reader));
            }
        }
    }

    #[test]
    fn targeted_checks_can_use_a_proposal_but_lifecycle_actions_cannot() {
        use Task::*;
        let mut request = Launch {
            job: Job {
                revision: 1,
                task: Test,
                subject: None,
                module: None,
                route: None,
                model: String::new(),
                effort: String::new(),
            },
            report_from: Some("a".repeat(36)),
            rule_index: None,
            revise: false,
            instruction: None,
        };
        for task in [
            Test, Browser, TestApi, TestWorker, TestPublic, TestSchema, Images, Review, TryApp,
        ] {
            request.job.task = task;
            assert!(request.validate().is_ok() && task.accepts_proposal());
        }
        for task in [Build, Upgrade, Discard, Logs, Stop, EndTrial] {
            request.job.task = task;
            assert!(request.validate().is_err() && !task.accepts_proposal());
        }
    }

    #[test]
    fn browser_trials_can_run_beside_checks_and_agents_but_cannot_replace_one_another() {
        for a in [Task::TryApp, Task::EndTrial] {
            for b in [Task::Test, Task::Browser, Task::Implement, Task::Review] {
                assert!(a.alongside(b) && b.alongside(a));
            }
            for b in [
                Task::TryApp,
                Task::EndTrial,
                Task::Discard,
                Task::Upgrade,
                Task::Build,
            ] {
                assert!(!a.alongside(b) && !b.alongside(a));
            }
        }
    }
    #[test]
    fn a_disposable_stack_can_run_beside_agents_but_never_another_check() {
        for other in [
            Task::Implement,
            Task::Shared,
            Task::Contract,
            Task::Repair,
            Task::Review,
            Task::Research,
        ] {
            assert!(Task::Test.alongside(other));
            assert!(Task::Images.alongside(other));
            assert!(Task::Browser.alongside(other));
            assert!(other.alongside(Task::Test));
            for task in [
                Task::TestSchema,
                Task::TestApi,
                Task::TestWorker,
                Task::TestPublic,
            ] {
                assert!(task.alongside(other));
                assert!(!task.alongside(Task::Test));
            }
            assert!(!other.alongside(Task::Discard));
            assert!(!other.alongside(Task::Upgrade));
        }
        for other in [
            Task::Test,
            Task::Browser,
            Task::Images,
            Task::Build,
            Task::Logs,
            Task::Stop,
            Task::Upgrade,
            Task::Discard,
        ] {
            assert!(!Task::Test.alongside(other));
            assert!(!Task::Images.alongside(other));
            assert!(!Task::Browser.alongside(other));
        }
    }
    use crate::{Edit, Equipment, Module};

    #[test]
    fn briefing_contains_only_accepted_software_facts_from_the_current_revision() {
        let mut city = Station::workspace();
        city.dock(Role::Web).unwrap();
        city.dock(Role::Api).unwrap();
        city.edit(Edit::Requirement(None, "Private by default".into()))
            .unwrap();
        city.edit(Edit::AddModule(
            2,
            Module {
                name: "Accounts".into(),
                requirements: vec![],
                equipment: Equipment::Dish,
            },
        ))
        .unwrap();
        let mut job = Job {
            task: Task::Implement,
            revision: 0,
            subject: Some(2),
            route: None,
            module: None,
            model: String::new(),
            effort: String::new(),
        };
        let view = city.design(&job).unwrap();
        assert_eq!(view["dependencies"][0]["to"], 2);
        assert_eq!(view["services"][1]["modules"][0], "Accounts");
        assert_eq!(view["requirements"][0], "Private by default");
        assert!(!view.to_string().contains("Dish"));
        job.module = Some("Accounts".into());
        city.edit(Edit::ModuleNote(
            2,
            "Accounts".into(),
            "Show recovery".into(),
        ))
        .unwrap();
        city.edit(Edit::RefitModule(2, "Accounts".into(), Equipment::Solar))
            .unwrap();
        assert_eq!(
            city.design(&job).unwrap()["services"][1]["moduleRequirements"]["Accounts"][0],
            "Show recovery"
        );
        assert!(
            city.edit(Edit::ModuleNote(2, "Accounts".into(), String::new()))
                .is_err()
        );
        city.edit(Edit::ForgetModuleNote(2, "Accounts".into(), 0))
            .unwrap();
        assert!(
            city.edit(Edit::ForgetModuleNote(2, "Accounts".into(), 0))
                .is_err()
        );
        let scope = city.assignment(&job).unwrap();
        assert!(scope.writable(Task::Implement, "backend/modules/accounts/user.py"));
        assert!(!scope.writable(Task::Implement, "backend/modules/accounts_old/user.py"));
        assert!(!scope.writable(Task::Repair, "backend/api.py"));
        assert!(!scope.writable(Task::Review, "backend/modules/accounts/user.py"));
        assert_eq!(city.design(&job).unwrap()["selectedModule"], "Accounts");
        job.module = Some("Accounts/../".into());
        assert!(city.design(&job).is_err());
        job.module = None;
        job.revision += 1;
        assert!(city.design(&job).is_err());
    }

    #[test]
    fn only_installed_unambiguous_module_names_get_independent_paths() {
        let mut s = Station::workspace();
        s.dock(Role::Web).unwrap();
        s.dock(Role::Postgres).unwrap();
        let install = |s: &mut Station, id, name: &str| {
            s.edit(Edit::AddModule(
                id,
                Module {
                    name: name.into(),
                    requirements: vec![],
                    equipment: Equipment::Solar,
                },
            ))
            .unwrap()
        };
        install(&mut s, 1, "Image tools");
        assert_eq!(
            s.module_directory(1, "Image tools").as_deref(),
            Some("frontend/src/modules/image_tools")
        );
        assert!(s.module_directory(1, "../Image tools").is_none());
        assert!(s.module_directory(1, "Unknown").is_none());
        install(&mut s, 2, "Tables");
        assert!(s.module_directory(2, "Tables").is_none());
        install(&mut s, 1, "Image-tools");
        assert!(s.module_directory(1, "Image tools").is_none());
        assert!(s.module_directory(1, "Image-tools").is_none());
    }

    #[test]
    fn data_modules_keep_their_identity_but_share_a_single_writer() {
        let mut city = Station::workspace();
        for (id, role) in [(1, Role::Postgres), (2, Role::Redis)] {
            city.dock(role).unwrap();
            city.edit(Edit::AddModule(
                id,
                Module {
                    name: "Records".into(),
                    equipment: Equipment::Solar,
                    requirements: vec![],
                },
            ))
            .unwrap();
            let mut job = Job {
                task: Task::Implement,
                revision: city.revision,
                subject: Some(id),
                route: None,
                module: Some("Records".into()),
                model: "demo".into(),
                effort: "medium".into(),
            };
            let scope = city.assignment(&job).unwrap();
            assert_eq!(scope, Scope::Service(role));
            assert_eq!(city.design(&job).unwrap()["selectedModule"], "Records");
            assert!(!scope.independent(&Scope::Service(role)));
            assert!(!scope.writable(Task::Implement, "backend/app.py"));
            assert!(!scope.writable(Task::Implement, "frontend/app.ts"));
            job.module = Some("Missing".into());
            assert!(city.assignment(&job).is_err());
        }
    }
    #[test]
    fn jobs_on_a_connection_reserve_only_the_two_endpoints() {
        let mut s = Station::workspace();
        for role in Role::ALL {
            s.edit(crate::Edit::Dock(role)).unwrap();
        }
        let edge = s
            .links
            .iter()
            .find(|l| s.role(l.from) == Some(Role::Web))
            .copied()
            .unwrap();
        let mut job = Job {
            task: Task::Implement,
            revision: 0,
            subject: Some(edge.to),
            route: Some(edge),
            module: None,
            model: "fixture".into(),
            effort: "medium".into(),
        };
        let scope = s.assignment(&job).unwrap();
        assert_eq!(scope, Scope::Route(Role::Web, Role::Api));
        assert_eq!(s.design(&job).unwrap()["selectedRoute"], json!(edge));
        for (path, allowed) in [
            ("frontend/page", true),
            ("backend/search", true),
            ("backend/db/s", false),
            ("worker/jobs", false),
            ("CONTRACT.md", false),
        ] {
            assert_eq!(scope.writable(job.task, path), allowed);
            assert!(!scope.writable(Task::Review, path));
        }
        for (other, free) in [
            (Scope::Service(Role::Web), false),
            (Scope::Module(Role::Api, "search".into()), false),
            (Scope::Route(Role::Api, Role::Postgres), false),
            (Scope::Route(Role::Redis, Role::Worker), true),
            (Scope::Project, false),
            (Scope::Service(Role::Postgres), true),
        ] {
            assert_eq!(scope.independent(&other), free);
            assert_eq!(other.independent(&scope), free);
        }
        job.subject = Some(edge.from);
        assert_eq!(s.assignment(&job).unwrap(), scope);
        job.module = Some("Other".into());
        assert!(s.assignment(&job).is_err());
        job.module = None;
        for task in [Task::Shared, Task::Contract, Task::Test] {
            job.task = task;
            assert!(s.assignment(&job).is_err());
        }
        job.task = Task::Repair;
        job.subject = None;
        assert!(s.assignment(&job).is_err());
        job.subject = Some(edge.from);
        s.edit(crate::Edit::Disconnect(edge)).unwrap();
        assert!(s.assignment(&job).is_err());
    }

    #[test]
    fn assign_only_disjoint_writes_concurrently() {
        let a = Scope::Module(Role::Web, "frontend/src/modules/calendar".into());
        let b = Scope::Module(Role::Web, "frontend/src/modules/search".into());
        assert!(a.independent(&b));
        assert!(!a.independent(&a));
        assert!(!a.independent(&Scope::Service(Role::Web)));
        assert!(!Scope::Project.independent(&a));
        assert!(a.independent(&Scope::Service(Role::Api)));
    }
    #[test]
    fn a_one_run_instruction_is_optional_and_only_valid_for_agent_jobs() {
        let mut r: Launch = serde_json::from_value(json!({
            "task":"Review", "revision":1, "model":"local", "effort":"medium"
        }))
        .unwrap();
        assert!(r.validate().is_ok() && r.instruction.is_none());
        r.report_from = Some("00000000-0000-0000-0000-000000000001".into());
        assert!(r.validate().is_ok());
        r.job.task = Task::Repair;
        assert!(r.validate().is_ok());
        let old: Launch = serde_json::from_value(json!({
            "task":"Repair", "revision":1, "model":"local", "effort":"medium",
            "repair_from":r.report_from
        }))
        .unwrap();
        assert_eq!(old.report_from, r.report_from);
        r.job.task = Task::Implement;
        assert!(r.validate().is_ok());
        r.job.task = Task::Test;
        assert!(r.validate().is_ok());
        r.job.task = Task::Build;
        assert!(r.validate().is_err());
        r.job.task = Task::Research;
        assert!(r.validate().is_err());
        r.report_from = None;
        for text in [" ".into(), "x".repeat(501), "one\ntwo".into()] {
            r.instruction = Some(text);
            assert!(r.validate().is_err());
        }
        r.rule_index = Some(2);
        r.instruction = Some("Check exports".into());
        assert!(r.validate().is_ok());
        let v = serde_json::to_value(&r).unwrap();
        assert_eq!(v["instruction"], "Check exports");
        assert_eq!(v["rule_index"], 2);
        r.instruction = None;
        assert!(
            serde_json::to_value(&r.job)
                .unwrap()
                .get("instruction")
                .is_none()
        );
        r.job.task = Task::Build;
        assert!(r.validate().is_err());
    }
    #[test]
    fn planner_and_auditor_cannot_edit_sources() {
        assert!(Task::Shared.writable(Some(Role::Web), "frontend/src/index.tsx"));
        assert!(!Task::Shared.writable(Some(Role::Web), "frontend/src/modules/schedule/Page.tsx"));
        assert!(!Task::Shared.writable(Some(Role::Web), "backend/server.py"));
        assert!(!Task::Shared.writable(None, "frontend/index.html"));
        assert!(Task::Contract.writable(None, "CONTRACT.md"));
        assert!(!Task::Contract.writable(None, "frontend/index.html"));
        assert!(!Task::Review.writable(None, "CONTRACT.md"));
        assert!(!Task::Research.writable(Some(Role::Web), "frontend/app.ts"));
        assert!(!Task::Repair.writable(Some(Role::Web), "backend/routes.py"));
    }
}
