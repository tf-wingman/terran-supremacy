//! Shared rules. Coordinates are construction units in a Y-up orbital worksite.
pub mod brief;
mod modules;
pub mod notice;
pub mod project;
pub mod work;
pub use modules::{DECK_PITCH, Equipment, MAX_MODULES, Module, RING_TILT, WING_PITCH, ring_radius};
use serde::{Deserialize, Serialize};

pub type Id = u32;
pub type Point = [f32; 3];
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum Sky {
    #[default]
    BlackHole,
    WhiteHole,
    NeutronStar,
    Earth,
    Sun,
}

impl Sky {
    pub const ALL: [Self; 5] = [
        Self::BlackHole,
        Self::WhiteHole,
        Self::NeutronStar,
        Self::Earth,
        Self::Sun,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::BlackHole => "Black hole",
            Self::WhiteHole => "White hole",
            Self::NeutronStar => "Neutron star",
            Self::Earth => "Earth",
            Self::Sun => "Sun",
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum Kind {
    Frontend,
    Backend,
    Database,
}

impl Kind {
    pub const ALL: [Self; 3] = [Self::Frontend, Self::Backend, Self::Database];
    pub fn name(self) -> &'static str {
        match self {
            Self::Frontend => "Frontend",
            Self::Backend => "Backend",
            Self::Database => "Database",
        }
    }
    pub fn choices(self) -> &'static [&'static str] {
        match self {
            Self::Frontend => &["TypeScript", "Slint", "Electron"],
            Self::Backend => &["Rust", "Python", "TypeScript", "Go"],
            Self::Database => &["PostgreSQL", "Redis", "SQLite"],
        }
    }
}

// A legacy standalone module already has an identity and routes. Keep it as
// a dedicated service on load. New construction commands accept only Kind.
fn saved_kind<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Kind, D::Error> {
    use serde::de::IntoDeserializer;
    let name = String::deserialize(d)?;
    if name == "Module" {
        Ok(Kind::Backend)
    } else {
        Kind::deserialize(name.into_deserializer())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Structure {
    pub id: Id,
    pub name: String,
    #[serde(deserialize_with = "saved_kind")]
    pub kind: Kind,
    pub specialization: String,
    pub position: Point,
    pub notes: Vec<String>,
    #[serde(default)]
    pub modules: Vec<Module>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum Relation {
    Uses,
    Reads,
    Writes,
    Publishes,
}

impl Relation {
    pub const ALL: [Self; 4] = [Self::Uses, Self::Reads, Self::Writes, Self::Publishes];
    pub fn name(self) -> &'static str {
        match self {
            Self::Uses => "Depends on",
            Self::Reads => "Reads from",
            Self::Writes => "Writes to",
            Self::Publishes => "Publishes to",
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub struct Link {
    pub from: Id,
    pub to: Id,
    pub relation: Relation,
}

/// A new structure and its first directed relationship share a single revision.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub struct Attachment {
    pub anchor: Id,
    pub relation: Relation,
    pub from_new: bool,
}

impl Attachment {
    pub fn link(self, new: Id) -> Link {
        let (from, to) = if self.from_new {
            (new, self.anchor)
        } else {
            (self.anchor, new)
        };
        Link {
            from,
            to,
            relation: self.relation,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Station {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<project::Project>,
    pub revision: i64,
    pub sky: Sky,
    pub structures: Vec<Structure>,
    pub links: Vec<Link>,
    next_id: Id,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Command {
    pub revision: i64,
    pub edit: Edit,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum Edit {
    Dock(project::Role),
    ProjectName(String),
    Requirement(Option<Id>, String),
    Forget(Option<Id>, usize),
    ModuleNote(Id, String, String),
    ForgetModuleNote(Id, String, usize),
    RouteNote(Link, String),
    ForgetRouteNote(Link, usize),
    Revise(project::RuleScope, usize, String),
    Add(Kind, String, Point),
    Attach(Kind, String, Point, Attachment),
    Move(Id, Point),
    Rename(Id, String),
    Note(Id, String),
    AddModule(Id, Module),
    RefitModule(Id, String, Equipment),
    RemoveModule(Id, String),
    Remove(Id),
    Connect(Link),
    Disconnect(Link),
    Sky(Sky),
}

impl Default for Station {
    fn default() -> Self {
        use Kind::*;
        use Relation::*;
        let mut s = Station {
            name: "Port Meridian".into(),
            project: None,
            revision: 0,
            sky: Sky::default(),
            structures: vec![],
            links: vec![],
            next_id: 1,
        };
        use Equipment::*;
        for (name, kind, tech, pos, note, modules) in [
            (
                "Harbor Core",
                Backend,
                "Rust",
                [0., 0., 0.],
                "Coordinate ships and docking reservations. Prevent overlapping bookings.",
                &[
                    ("API", Dish),
                    ("Reservations", Solar),
                    ("Scheduling", Radiator),
                    ("Authentication", Dish),
                    ("Notifications", Solar),
                    ("Monitoring", Radiator),
                ][..],
            ),
            (
                "User App",
                Frontend,
                "TypeScript",
                [-3.25, -1.75, 13.75],
                "Let crews reserve a berth and track arrivals.",
                &[
                    ("Arrivals", Dish),
                    ("Booking", Solar),
                    ("Profile", Radiator),
                ],
            ),
            (
                "Postgres",
                Database,
                "PostgreSQL",
                [13.5, -2., 2.5],
                "Store berths, ships and reservation history.",
                &[
                    ("Berths", Radiator),
                    ("Ships", Solar),
                    ("Reservations", Dish),
                    ("Backups", Radiator),
                ],
            ),
            (
                "Admin App",
                Frontend,
                "TypeScript",
                [-17.75, 2.25, 1.25],
                "Let the harbor master manage assignments and delays.",
                &[("Dashboard", Solar), ("Permissions", Dish)],
            ),
            (
                "Redis",
                Database,
                "Redis",
                [15., -2.5, -16.75],
                "Cache berth availability. Confirm reservations against Postgres.",
                &[("Availability", Radiator), ("Invalidation", Dish)],
            ),
        ] {
            s.edit(Edit::Add(kind, tech.into(), pos)).unwrap();
            let node = s.structures.last_mut().unwrap();
            node.name = name.into();
            node.notes.push(note.into());
            for &(label, equipment) in modules {
                node.add_module(Module {
                    name: label.into(),
                    requirements: vec![],
                    equipment,
                })
                .unwrap();
            }
        }
        for (from, to, relation) in [(2, 1, Uses), (4, 1, Uses), (1, 3, Writes), (1, 5, Reads)] {
            s.edit(Edit::Connect(Link { from, to, relation })).unwrap();
        }
        s
    }
}

pub fn valid_text(value: &str, max: usize) -> bool {
    !value.trim().is_empty() && value.chars().count() <= max && !value.chars().any(char::is_control)
}

impl Station {
    pub fn next_structure_id(&self) -> Id {
        self.next_id
    }
    pub fn get(&self, id: Id) -> Option<&Structure> {
        self.structures.iter().find(|s| s.id == id)
    }
    fn require(&mut self, id: Id) -> Result<&mut Structure, &'static str> {
        self.structures
            .iter_mut()
            .find(|s| s.id == id)
            .ok_or("Structure no longer exists")
    }
    pub fn touching(&self, id: Id) -> impl Iterator<Item = &Link> {
        self.links
            .iter()
            .filter(move |l| l.from == id || l.to == id)
    }
    fn size(&self, kind: Kind, moving: Option<Id>) -> Point {
        moving
            .and_then(|id| self.get(id))
            .map_or_else(|| kind.clearance(0), Structure::clearance)
    }
    /// Six docking directions, with room for both services and their modules.
    pub fn ports(&self, anchor: Id, kind: Kind, moving: Option<Id>) -> Option<[Point; 6]> {
        let base = self.get(anchor)?;
        let other = self.size(kind, moving);
        Some(std::array::from_fn(|i| {
            let axis = [1, 0, 2][i % 3];
            let gap = (base.clearance()[axis] + other[axis] + 1.5).max([9., 6.5, 8.][axis]);
            let mut p = base.position;
            p[axis] += if i < 3 { gap } else { -gap };
            p.map(|v| (v * 4.).round() * 0.25)
        }))
    }
    pub fn next_port(
        &self,
        anchor: Id,
        kind: Kind,
        moving: Option<Id>,
        p: Point,
        step: i32,
    ) -> Option<Point> {
        let ports = self.ports(anchor, kind, moving)?;
        let start = ports
            .iter()
            .position(|v| *v == p)
            .map_or(if step > 0 { 5 } else { 0 }, |i| i as i32);
        (1..=6)
            .map(|i| ports[(start + i * step.signum()).rem_euclid(6) as usize])
            .find(|position| self.placement(kind, moving, *position).is_ok())
    }
    pub fn placement(
        &self,
        kind: Kind,
        moving: Option<Id>,
        point: Point,
    ) -> Result<(), &'static str> {
        self.fits(self.size(kind, moving), moving, point)
    }
    pub fn can_expand(&self, id: Id) -> Result<(), &'static str> {
        let n = self.get(id).ok_or("Service no longer exists")?;
        if n.modules.len() >= MAX_MODULES {
            return Err("Service module limit reached");
        }
        self.fits(n.kind.clearance(n.modules.len() + 1), Some(id), n.position)
            .map_err(|_| "No room to expand. Move this service or its neighbor first.")
    }
    fn fits(&self, hull: Point, moving: Option<Id>, point: Point) -> Result<(), &'static str> {
        if point.iter().any(|n| !n.is_finite() || n.abs() > 120.) {
            return Err("Outside the construction zone");
        }
        for s in &self.structures {
            if Some(s.id) == moving {
                continue;
            }
            let other = s.clearance();
            if (0..3).all(|i| (s.position[i] - point[i]).abs() < hull[i] + other[i]) {
                return Err("Move farther from nearby structures");
            }
        }
        Ok(())
    }
    pub fn apply(&mut self, command: Command) -> Result<(), &'static str> {
        if self.revision != command.revision {
            return Err("Station changed. Review and retry");
        }
        self.edit(command.edit)?;
        self.revision += 1;
        Ok(())
    }
    fn edit(&mut self, edit: Edit) -> Result<(), &'static str> {
        match edit {
            Edit::Dock(role) => return self.dock(role),
            Edit::Sky(sky) => self.sky = sky,
            Edit::Attach(kind, specialization, position, attachment) => {
                self.require(attachment.anchor)?;
                if self.links.len() >= 192 {
                    return Err("Route capacity reached");
                }
                // The new ID is unused, so this route cannot be a duplicate or a self-link.
                let link = attachment.link(self.next_id);
                self.edit(Edit::Add(kind, specialization, position))?;
                self.links.push(link);
            }
            Edit::Add(kind, specialization, position) => {
                if self.structures.len() >= 64 {
                    return Err("Station capacity reached");
                }
                if !kind.choices().contains(&specialization.as_str()) {
                    return Err("Invalid specialization");
                }
                self.placement(kind, None, position)?;
                let id = self.next_id;
                self.next_id += 1;
                let name = format!("{} {id:02}", kind.name());
                self.structures.push(Structure {
                    id,
                    kind,
                    name,
                    specialization,
                    position,
                    notes: vec![],
                    modules: vec![],
                });
            }
            Edit::Move(id, p) => {
                let kind = self.require(id)?.kind;
                self.placement(kind, Some(id), p)?;
                self.require(id)?.position = p;
            }
            Edit::Rename(id, name) => {
                if !valid_text(&name, 32) {
                    return Err("Choose a name of 1 to 32 characters");
                }
                self.require(id)?.name = name.trim().into();
            }
            Edit::ProjectName(name) => {
                if self.project.is_none() || !valid_text(&name, 48) {
                    return Err("Choose a project name of 1 to 48 characters");
                }
                self.name = name.trim().into();
            }
            Edit::Revise(scope, index, text) => return self.revise(scope, index, text),
            Edit::Note(id, note) => return self.edit(Edit::Requirement(Some(id), note)),
            Edit::RouteNote(link, note) => return self.record_route(link, note),
            Edit::ForgetRouteNote(link, index) => return self.forget_route(link, index),
            Edit::Requirement(id, note) => {
                if !valid_text(&note, 500) {
                    return Err("Notes must be 1 to 500 characters");
                }
                let notes = self.requirements_mut(id)?;
                if notes.len() >= 64 {
                    return Err("Note limit reached");
                }
                notes.push(note.trim().into());
            }
            Edit::Forget(id, index) => {
                let notes = self.requirements_mut(id)?;
                if index >= notes.len() {
                    return Err("Requirement no longer exists");
                }
                notes.remove(index);
            }
            Edit::ModuleNote(id, name, note) => {
                if !valid_text(&note, 500) {
                    return Err("Notes must be 1 to 500 characters");
                }
                let node = self.require(id)?;
                let index = node.module_index(&name)?;
                let notes = &mut node.modules[index].requirements;
                if notes.len() >= 32 {
                    return Err("Module note limit reached");
                }
                notes.push(note.trim().into());
            }
            Edit::ForgetModuleNote(id, name, index) => {
                let node = self.require(id)?;
                let i = node.module_index(&name)?;
                let notes = &mut node.modules[i].requirements;
                if index >= notes.len() {
                    return Err("Requirement no longer exists");
                }
                notes.remove(index);
            }
            Edit::AddModule(id, section) => {
                self.can_expand(id)?;
                self.require(id)?.add_module(section)?
            }
            Edit::RefitModule(id, name, equipment) => {
                let node = self.require(id)?;
                let index = node.module_index(&name)?;
                node.modules[index].equipment = equipment;
            }
            Edit::RemoveModule(id, name) => {
                let node = self.require(id)?;
                let index = node.module_index(&name)?;
                node.modules.remove(index);
            }
            Edit::Remove(id) => {
                self.require(id)?;
                if let Some(project) = &mut self.project {
                    project.services.retain(|_, node| *node != id);
                    project
                        .routes
                        .retain(|r| r.link.from != id && r.link.to != id);
                }
                self.structures.retain(|s| s.id != id);
                self.links.retain(|l| l.from != id && l.to != id);
            }
            Edit::Connect(link) => {
                self.require(link.from)?;
                self.require(link.to)?;
                if link.from == link.to {
                    return Err("Choose another structure");
                }
                if self
                    .links
                    .iter()
                    .any(|l| l.from == link.from && l.to == link.to)
                {
                    return Err("Route already exists");
                }
                if self.links.len() >= 192 {
                    return Err("Route capacity reached");
                }
                self.links.push(link);
            }
            Edit::Disconnect(link) => {
                if !self.links.contains(&link) {
                    return Err("Route no longer exists");
                }
                self.links.retain(|l| *l != link);
                if let Some(project) = &mut self.project {
                    project.routes.retain(|r| r.link != link);
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn starter_station_is_connected_across_three_axes() {
        let s = Station::default();
        for n in &s.structures {
            assert!(s.touching(n.id).next().is_some());
            s.can_expand(n.id).unwrap();
        }
        for axis in 0..3 {
            assert!(s.structures.iter().any(|node| node.position[axis] != 0.));
        }
    }
    #[test]
    fn starter_leaves_room_for_the_full_backend_ring() {
        let mut s = Station::default();
        for index in s.get(1).unwrap().modules.len()..MAX_MODULES {
            s.edit(Edit::AddModule(
                1,
                Module {
                    name: format!("Task {index}"),
                    requirements: vec![],
                    equipment: Equipment::Dish,
                },
            ))
            .unwrap();
        }
        assert_eq!(s.get(1).unwrap().modules.len(), MAX_MODULES);
        assert!(s.can_expand(1).is_err());
    }

    #[test]
    fn legacy_pods_keep_their_identity_but_cannot_be_placed() {
        let pod = serde_json::json!({"id":8,"name":"Telemetry","kind":"Module",
            "specialization":"Monitoring","position":[0.,-6.5,0.],"notes":["Latency"]});
        let old: Structure = serde_json::from_value(pod).unwrap();
        assert_eq!((old.id, old.kind), (8, Kind::Backend));
        assert_eq!(old.notes, ["Latency"]);
        assert!(
            serde_json::from_str::<Edit>(r#"{"Add":["Module","Monitoring",[0,0,0]]}"#).is_err()
        );
    }
    #[test]
    fn every_service_can_branch_in_six_directions() {
        let mut s = Station::default();
        s.structures.truncate(1);
        s.links.clear();
        for kind in Kind::ALL {
            let mut p = [0.; 3];
            let mut found = Vec::new();
            for _ in 0..6 {
                p = s.next_port(1, kind, None, p, 1).unwrap();
                assert!(!found.contains(&p));
                found.push(p);
            }
            for axis in 0..3 {
                assert!(found.iter().any(|p| p[axis] > 0.));
                assert!(found.iter().any(|p| p[axis] < 0.));
            }
        }
        let p = s.next_port(1, Kind::Frontend, None, [0.; 3], 1).unwrap();
        let new = s.next_structure_id();
        s.edit(Edit::Add(Kind::Frontend, "Slint".into(), p))
            .unwrap();
        assert_ne!(s.next_port(1, Kind::Frontend, None, [0.; 3], 1), Some(p));
        assert_eq!(
            s.next_port(1, Kind::Frontend, Some(new), [0.; 3], 1),
            Some(p)
        );
        let above = s.next_port(new, Kind::Backend, None, p, 1).unwrap();
        assert!(above[1] > p[1]);
        assert!(s.placement(Kind::Frontend, None, [6., 0., 0.]).is_err());
    }

    #[test]
    fn expansion_and_relocation_use_the_entire_service_envelope() {
        for (kind, axis) in [(Kind::Frontend, 0), (Kind::Backend, 2), (Kind::Database, 1)] {
            let mut city = Station::default();
            city.structures.clear();
            city.links.clear();
            let id = city.next_id;
            city.edit(Edit::Add(kind, kind.choices()[0].into(), [0.; 3]))
                .unwrap();
            let mut near = [0.; 3];
            near[axis] = kind.clearance(0)[axis] + Kind::Backend.clearance(0)[axis] + 0.1;
            city.edit(Edit::Add(Kind::Backend, "Go".into(), near))
                .unwrap();
            let expand = Edit::AddModule(
                id,
                Module {
                    name: "Users".into(),
                    requirements: vec![],
                    equipment: Equipment::Solar,
                },
            );
            let before = city.clone();
            assert!(
                city.apply(Command {
                    revision: 0,
                    edit: expand.clone()
                })
                .is_err()
            );
            assert_eq!(city, before);
            city.edit(Edit::Move(id, [35.; 3])).unwrap();
            city.edit(expand).unwrap();
            assert!(city.edit(Edit::Move(id, [0.; 3])).is_err());
            let dock = city.next_port(id + 1, kind, Some(id), near, 1).unwrap();
            city.edit(Edit::Move(id, dock)).unwrap();
            city.edit(Edit::RemoveModule(id, "Users".into())).unwrap();
            city.edit(Edit::Move(id, [0.; 3])).unwrap();
        }
    }

    #[test]
    fn attachment_is_all_or_nothing_in_both_directions() {
        for from_new in [true, false] {
            let mut s = Station::default();
            let before = s.clone();
            let new = s.next_structure_id();
            let attach = |anchor, position| Command {
                revision: 0,
                edit: Edit::Attach(
                    Kind::Backend,
                    "Go".into(),
                    position,
                    Attachment {
                        anchor,
                        relation: Relation::Uses,
                        from_new,
                    },
                ),
            };
            let point = [0., 18., 0.];
            assert!(s.apply(attach(900, point)).is_err());
            assert!(s.apply(attach(1, s.get(1).unwrap().position)).is_err());
            assert_eq!(s, before);
            s.apply(attach(1, point)).unwrap();
            assert_eq!(s.revision, 1);
            let route = s.touching(new).next().unwrap();
            assert_eq!(
                (route.from, route.to),
                if from_new { (new, 1) } else { (1, new) }
            );
        }
    }

    #[test]
    fn stale_and_invalid_edits_leave_no_trace() {
        let mut s = Station::default();
        let before = s.clone();
        for edit in [
            Edit::Move(1, [f32::NAN; 3]),
            Edit::Add(Kind::Backend, "Rust".into(), [0.; 3]),
            Edit::Connect(s.links[0]),
            Edit::Connect(Link {
                from: 1,
                to: 42,
                relation: Relation::Reads,
            }),
            Edit::Note(2, " ".into()),
        ] {
            assert!(s.apply(Command { revision: 0, edit }).is_err());
        }
        assert!(
            s.apply(Command {
                revision: 1,
                edit: Edit::Remove(1)
            })
            .is_err()
        );
        assert_eq!(s, before);
    }
    #[test]
    fn moving_preserves_identity_removing_retires_it() {
        let mut s = Station::default();
        let before = s.clone();
        s.apply(Command {
            revision: 0,
            edit: Edit::Move(1, [30.; 3]),
        })
        .unwrap();
        assert_eq!(s.links, before.links);
        assert_eq!(s.get(1).unwrap().notes, before.get(1).unwrap().notes);
        s.apply(Command {
            revision: 1,
            edit: Edit::Remove(1),
        })
        .unwrap();
        assert_eq!(s.touching(1).count(), 0);
        s.apply(Command {
            revision: 2,
            edit: Edit::Add(Kind::Backend, "Rust".into(), [0.; 3]),
        })
        .unwrap();
        assert!(s.get(1).is_none());
        assert!(s.get(before.next_structure_id()).is_some());
        assert_eq!(
            serde_json::from_str::<Station>(&serde_json::to_string(&s).unwrap()).unwrap(),
            s
        );
    }
}
