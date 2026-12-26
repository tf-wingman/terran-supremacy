//! A new software project starts without sample services or sample requirements.
mod specification;
use crate::{Edit, Id, Kind, Link, Point, Relation, Sky, Station};
use serde::{Deserialize, Serialize};
pub use specification::{Section, Specification};
use std::collections::BTreeMap;

/// A rule belongs to exactly one part of the architecture. Module names are
/// unique inside a service. Its peers can have modules with the same name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum RuleScope {
    Project,
    Service(Id),
    Module(Id, String),
    Route(Link),
}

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
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub routes: Vec<RouteSpec>,
    #[serde(default)]
    pub services: BTreeMap<Role, Id>,
}

/// A behavior shared by the two ends of a directed connection. Store by
/// identity so a rename or a move keeps the brief attached to its route.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RouteSpec {
    pub link: Link,
    pub requirements: Vec<String>,
}

impl Station {
    pub fn route_name(&self, link: Link) -> String {
        let name = |id| self.get(id).map_or("?", |s| s.name.as_str());
        format!("{} → {}", name(link.from), name(link.to))
    }
    pub fn route_notes(&self, link: Link) -> &[String] {
        self.project
            .as_ref()
            .and_then(|p| p.routes.iter().find(|r| r.link == link))
            .map_or(&[], |r| r.requirements.as_slice())
    }

    pub(super) fn revise(
        &mut self,
        scope: RuleScope,
        index: usize,
        text: String,
    ) -> Result<(), &'static str> {
        if !crate::valid_text(&text, 500) {
            return Err("Notes must be 1 to 500 characters");
        }
        let notes = match scope {
            RuleScope::Project => self.requirements_mut(None)?,
            RuleScope::Service(id) => self.requirements_mut(Some(id))?,
            RuleScope::Module(id, name) => {
                let node = self.require(id)?;
                let i = node.module_index(&name)?;
                &mut node.modules[i].requirements
            }
            RuleScope::Route(link) => {
                let project = self.project.as_mut().ok_or("No project open")?;
                let route = project
                    .routes
                    .iter_mut()
                    .find(|r| r.link == link)
                    .ok_or("Route no longer exists")?;
                &mut route.requirements
            }
        };
        let original = notes.get_mut(index).ok_or("Requirement no longer exists")?;
        if original == text.trim() {
            return Err("Requirement is unchanged");
        }
        *original = text.trim().into();
        Ok(())
    }

    pub(super) fn record_route(&mut self, link: Link, text: String) -> Result<(), &'static str> {
        if !self.links.contains(&link) {
            return Err("Route no longer exists");
        }
        if !crate::valid_text(&text, 500) {
            return Err("Notes must be 1 to 500 characters");
        }
        let routes = &mut self.project.as_mut().ok_or("No project open")?.routes;
        if let Some(route) = routes.iter_mut().find(|r| r.link == link) {
            if route.requirements.len() >= 64 {
                return Err("Note limit reached");
            }
            route.requirements.push(text.trim().into());
        } else {
            routes.push(RouteSpec {
                link,
                requirements: vec![text.trim().into()],
            });
        }
        Ok(())
    }

    pub(super) fn forget_route(&mut self, link: Link, index: usize) -> Result<(), &'static str> {
        let routes = &mut self.project.as_mut().ok_or("No project open")?.routes;
        let route = routes
            .iter_mut()
            .find(|r| r.link == link && index < r.requirements.len())
            .ok_or("Requirement no longer exists")?;
        route.requirements.remove(index);
        routes.retain(|r| !r.requirements.is_empty());
        Ok(())
    }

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
    fn revise_one_rule_in_place_with_a_single_revision_at_any_level() {
        let mut s = Station::workspace();
        s.edit(Edit::Dock(Role::Web)).unwrap();
        s.edit(Edit::Dock(Role::Api)).unwrap();
        let link = s.links[0];
        s.edit(Edit::AddModule(
            1,
            crate::Module {
                name: "Inbox".into(),
                equipment: crate::Equipment::Dish,
                requirements: vec![],
            },
        ))
        .unwrap();
        s.edit(Edit::ModuleNote(1, "Inbox".into(), "Read".into()))
            .unwrap();
        s.edit(Edit::Requirement(None, "Welcome".into())).unwrap();
        s.edit(Edit::Requirement(None, "Finish".into())).unwrap();
        s.edit(Edit::Requirement(Some(2), "Save".into())).unwrap();
        s.edit(Edit::RouteNote(link, "Fetch".into())).unwrap();
        for (scope, text) in [
            (RuleScope::Project, "Begin"),
            (RuleScope::Service(2), "Save once"),
            (RuleScope::Module(1, "Inbox".into()), "Mark read"),
            (RuleScope::Route(link), "Fetch on demand"),
        ] {
            let revision = s.revision;
            let original = s.clone();
            for (at, index, value) in [
                (revision - 1, 0, text),
                (revision, 1_000, text),
                (revision, 0, "  "),
                (revision, 0, &"x".repeat(501)),
            ] {
                let edit = Edit::Revise(scope.clone(), index, value.into());
                assert!(s.apply(Command { revision: at, edit }).is_err());
                assert_eq!(s, original);
            }
            s.apply(Command {
                revision,
                edit: Edit::Revise(scope.clone(), 0, format!(" {text} ")),
            })
            .unwrap();
            assert_eq!(s.revision, revision + 1);
            assert!(s.edit(Edit::Revise(scope, 0, text.into())).is_err());
        }
        assert_eq!(
            s.project.as_ref().unwrap().requirements,
            ["Begin", "Finish"]
        );
        assert_eq!(s.get(2).unwrap().notes, ["Save once"]);
        assert_eq!(s.get(1).unwrap().modules[0].requirements, ["Mark read"]);
        assert_eq!(s.route_notes(link), ["Fetch on demand"]);
    }

    #[test]
    fn directed_requirements_follow_a_route_until_it_is_removed() {
        let mut city = Station::workspace();
        city.edit(Edit::Dock(Role::Web)).unwrap();
        city.edit(Edit::Dock(Role::Api)).unwrap();
        let legacy = serde_json::to_string(&city).unwrap();
        assert!(!legacy.contains("\"routes\""));
        let mut city: Station = serde_json::from_str(&legacy).unwrap();
        let link = city.links[0];
        let reverse = Link {
            from: link.to,
            to: link.from,
            ..link
        };
        let before = city.clone();
        assert!(city.edit(Edit::RouteNote(reverse, "Retry".into())).is_err());
        assert!(city.edit(Edit::RouteNote(link, " ".into())).is_err());
        assert!(city.edit(Edit::RouteNote(link, "x".repeat(501))).is_err());
        assert_eq!(before, city);
        city.edit(Edit::RouteNote(link, "  Show progress ".into()))
            .unwrap();
        city.edit(Edit::Connect(reverse)).unwrap();
        city.edit(Edit::RouteNote(reverse, "Notify once".into()))
            .unwrap();
        city.edit(Edit::Rename(link.to, "Gateway".into())).unwrap();
        assert_eq!(city.route_notes(link), ["Show progress"]);
        assert!(city.edit(Edit::ForgetRouteNote(link, 1)).is_err());
        city.edit(Edit::ForgetRouteNote(link, 0)).unwrap();
        assert!(city.route_notes(link).is_empty());
        city.edit(Edit::RouteNote(link, "New note".into())).unwrap();
        city.edit(Edit::Disconnect(link)).unwrap();
        city.edit(Edit::Connect(link)).unwrap();
        assert!(city.route_notes(link).is_empty());
        assert_eq!(city.route_notes(reverse), ["Notify once"]);
        city.edit(Edit::Remove(link.from)).unwrap();
        assert!(city.project.unwrap().routes.is_empty());
    }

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
