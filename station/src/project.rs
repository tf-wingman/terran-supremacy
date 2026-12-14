//! A new software project starts without sample services or sample requirements.
use crate::{Edit, Id, Kind, Link, Point, Relation, Sky, Station};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Stable roles bind the diagram to a process and its writable source area.
/// Renaming a service never renames or moves its files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Role {
    Api,
    Web,
    Postgres,
    Redis,
    Worker,
}

impl Role {
    pub const ALL: [Self; 5] = [
        Self::Api,
        Self::Web,
        Self::Postgres,
        Self::Redis,
        Self::Worker,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Api => "API",
            Self::Web => "Web",
            Self::Postgres => "Postgres",
            Self::Redis => "Redis",
            Self::Worker => "Worker",
        }
    }

    pub fn directory(self) -> &'static str {
        match self {
            Self::Web => "frontend",
            Self::Api => "backend",
            Self::Postgres => "backend/db",
            Self::Redis => "queue",
            Self::Worker => "worker",
        }
    }

    pub fn service(self) -> (Kind, &'static str, Point) {
        match self {
            Self::Api => (Kind::Backend, "Python", [0.; 3]),
            Self::Web => (Kind::Frontend, "TypeScript", [-3., -2., 14.]),
            Self::Postgres => (Kind::Database, "PostgreSQL", [15., -2., 3.]),
            Self::Redis => (Kind::Database, "Redis", [13., 4., -13.]),
            Self::Worker => (Kind::Backend, "Python", [-17., 5., -5.]),
        }
    }

    pub fn owns(self, path: &str) -> bool {
        path.strip_prefix(self.directory())
            .is_some_and(|tail| tail.starts_with('/'))
            && !(self == Self::Api && Self::Postgres.owns(path))
    }
}

#[derive(Default, Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Project {
    pub requirements: Vec<String>,
    #[serde(default)]
    pub services: BTreeMap<Role, Id>,
}

impl Station {
    pub fn role(&self, id: Id) -> Option<Role> {
        self.project
            .as_ref()?
            .services
            .iter()
            .find_map(|(&role, &n)| (n == id).then_some(role))
    }

    /// Join a known software service in any order. Only create new dependencies
    /// incident on this service, preserving edits made to existing routes.
    pub(super) fn dock(&mut self, role: Role) -> Result<(), &'static str> {
        use Relation::*;
        use Role::*;
        let mut draft = self.clone();
        let id = draft.next_id;
        let project = draft
            .project
            .as_mut()
            .ok_or("Open a software workspace first")?;
        if project.services.insert(role, id).is_some() {
            return Err("This service is already connected");
        }
        let services = project.services.clone();
        let (kind, tech, position) = role.service();
        draft.edit(Edit::Add(kind, tech.into(), position))?;
        draft.edit(Edit::Rename(id, role.name().into()))?;
        for (source, destination, relation) in [
            (Web, Api, Uses),
            (Api, Postgres, Writes),
            (Api, Redis, Publishes),
            (Worker, Postgres, Writes),
            (Worker, Redis, Reads),
        ] {
            if (source == role || destination == role)
                && let (Some(&from), Some(&to)) =
                    (services.get(&source), services.get(&destination))
            {
                draft.edit(Edit::Connect(Link { from, to, relation }))?;
            }
        }
        *self = draft;
        Ok(())
    }

    pub fn workspace() -> Self {
        Self {
            name: "Untitled project".into(),
            project: Some(Project::default()),
            revision: 0,
            sky: Sky::default(),
            structures: Vec::new(),
            links: Vec::new(),
            next_id: 1,
        }
    }

    pub(super) fn requirements_mut(
        &mut self,
        id: Option<Id>,
    ) -> Result<&mut Vec<String>, &'static str> {
        match id {
            Some(id) => Ok(&mut self.require(id)?.notes),
            None => Ok(&mut self.project.as_mut().ok_or("No project open")?.requirements),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Command, Edit, Kind};

    #[test]
    fn docker_roles_keep_their_identity_and_routes_in_any_build_order() {
        for roles in [Role::ALL, {
            let mut r = Role::ALL;
            r.reverse();
            r
        }] {
            let mut city = Station::workspace();
            for role in roles {
                city.dock(role).unwrap();
                assert!(city.dock(role).is_err());
            }
            assert_eq!(city.links.len(), 5);
            let db = city.project.as_ref().unwrap().services[&Role::Postgres];
            assert_eq!(city.touching(db).count(), 2);
            city.edit(Edit::Rename(db, "Customers".into())).unwrap();
            assert_eq!(city.role(db), Some(Role::Postgres));
            city.edit(Edit::Remove(db)).unwrap();
            assert_eq!(city.role(db), None);
            city.dock(Role::Postgres).unwrap();
            assert_eq!(city.links.len(), 5);
            let p = "backend/db/bookshop.sql";
            assert_eq!(
                roles.into_iter().filter(|r| r.owns(p)).collect::<Vec<_>>(),
                [Role::Postgres]
            );
        }
    }

    #[test]
    fn failed_docking_does_not_install_a_role() {
        let mut city = Station::workspace();
        city.edit(Edit::Add(Kind::Backend, "Go".into(), [0.; 3]))
            .unwrap();
        let old = city.clone();
        assert!(city.dock(Role::Api).is_err());
        assert_eq!(city, old);
    }

    #[test]
    fn requirements_have_distinct_project_and_service_scopes() {
        let mut city = Station::workspace();
        for edit in [
            Edit::ProjectName(" Aquarium ".into()),
            Edit::Requirement(None, "Track populations".into()),
            Edit::Add(Kind::Backend, "Python".into(), [0.; 3]),
            Edit::Requirement(Some(1), "Store daily samples".into()),
        ] {
            city.apply(Command {
                revision: city.revision,
                edit,
            })
            .unwrap();
        }
        let first = city.clone();
        for (revision, edit) in [
            (2, Edit::Forget(None, 0)),
            (4, Edit::Forget(Some(1), 1)),
            (4, Edit::ProjectName("".into())),
            (4, Edit::Requirement(None, "a\nb".into())),
        ] {
            assert!(city.apply(Command { revision, edit }).is_err());
            assert_eq!(city, first);
        }
        city.apply(Command {
            revision: 4,
            edit: Edit::Forget(None, 0),
        })
        .unwrap();
        assert_eq!(city.name, "Aquarium");
        assert!(city.project.as_ref().unwrap().requirements.is_empty());
        assert_eq!(city.get(1).unwrap().notes, ["Store daily samples"]);
    }

    #[test]
    fn existing_stations_round_trip_without_a_project() {
        let existing = Station::default();
        let value = serde_json::to_value(&existing).unwrap();
        assert!(value.get("project").is_none());
        assert_eq!(serde_json::from_value::<Station>(value).unwrap(), existing);
    }
}
