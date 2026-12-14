//! Controller protocol shared by the cockpit and the local IDE.
use crate::{Id, Station, project::Role};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Task {
    Contract,
    Implement,
    Review,
    Repair,
    Build,
    Test,
    Logs,
    Stop,
    Discard,
}

impl Task {
    pub fn name(self) -> &'static str {
        match self {
            Self::Contract => "Plan contracts",
            Self::Implement => "Implement",
            Self::Review => "Audit code",
            Self::Repair => "Fix failures",
            Self::Build => "Build and start",
            Self::Test => "Run tests",
            Self::Logs => "Inspect logs",
            Self::Stop => "Stop containers",
            Self::Discard => "Discard build",
        }
    }

    pub fn agent(self) -> bool {
        matches!(
            self,
            Self::Contract | Self::Implement | Self::Review | Self::Repair
        )
    }

    pub fn writable(self, role: Option<Role>, path: &str) -> bool {
        match self {
            Self::Contract => path == "CONTRACT.md",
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
    pub model: String,
    pub effort: String,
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
pub struct Run {
    pub id: String,
    pub job: Job,
    pub scope: String,
    pub status: Status,
    pub activity: String,
    pub files: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Board {
    pub workspace: String,
    pub address: String,
    pub files: Vec<String>,
    pub runs: Vec<Run>,
    pub models: Vec<Model>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Report {
    pub run: Run,
    pub message: String,
    pub prompt: String,
    pub diff: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub enum Decision {
    Apply,
    Reject,
    Cancel,
}

impl Station {
    /// Preserve all service intent and edges so teams can agree on interfaces.
    /// Camera angles, hardware, generated text and secrets have no place here.
    pub fn design(&self, job: &Job) -> Result<Value, &'static str> {
        let project = self
            .project
            .as_ref()
            .ok_or("Open a software workspace first")?;
        if self.revision != job.revision {
            return Err("Station changed. Review and retry");
        }
        if let Some(id) = job.subject {
            self.role(id).ok_or("Select a project service")?;
        }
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
                    "requirements": node.notes
                })
            })
            .collect();
        Ok(json!({
            "project": self.name, "requirements": project.requirements,
            "revision": self.revision, "services": services,
            "dependencies": self.links, "selectedService": job.subject,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
                equipment: Equipment::Dish,
            },
        ))
        .unwrap();
        let mut job = Job {
            task: Task::Implement,
            revision: 0,
            subject: Some(2),
            model: String::new(),
            effort: String::new(),
        };
        let view = city.design(&job).unwrap();
        assert_eq!(view["dependencies"][0]["to"], 2);
        assert_eq!(view["services"][1]["modules"][0], "Accounts");
        assert_eq!(view["requirements"][0], "Private by default");
        assert!(!view.to_string().contains("Dish"));
        job.revision += 1;
        assert!(city.design(&job).is_err());
    }

    #[test]
    fn planner_and_auditor_cannot_edit_sources() {
        assert!(Task::Contract.writable(None, "CONTRACT.md"));
        assert!(!Task::Contract.writable(None, "frontend/index.html"));
        assert!(!Task::Review.writable(None, "CONTRACT.md"));
        assert!(!Task::Repair.writable(Some(Role::Web), "backend/routes.py"));
    }
}
