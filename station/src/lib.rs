//! Shared rules. Coordinates are construction units in a Y-up orbital worksite.
pub mod brief;
mod modules;
pub use modules::{Equipment, MAX_MODULES, Module};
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
    Module,
}

impl Kind {
    pub const ALL: [Self; 4] = [Self::Frontend, Self::Backend, Self::Database, Self::Module];
    pub fn name(self) -> &'static str {
        match self {
            Self::Frontend => "Frontend",
            Self::Backend => "Backend",
            Self::Database => "Database",
            Self::Module => "Module",
        }
    }
    pub fn choices(self) -> &'static [&'static str] {
        match self {
            Self::Frontend => &["TypeScript", "Slint", "Electron"],
            Self::Backend => &["Rust", "Python", "TypeScript", "Go"],
            Self::Database => &["PostgreSQL", "SQLite"],
            Self::Module => &[
                "Authentication",
                "Scheduling",
                "Notifications",
                "Search",
                "Analytics",
                "Storage",
                "Payments",
                "Messaging",
                "Monitoring",
                "AI",
            ],
        }
    }
    /// Half extents include the swept volume of the centrifuge and collectors.
    pub fn clearance(self) -> Point {
        match self {
            Self::Backend => [4., 2.5, 3.75],
            Self::Frontend => [5.65, 1.5, 3.25],
            Self::Database => [2.6, 1.7, 1.65],
            Self::Module => [2.6, 2.35, 1.75],
        }
    }
    pub fn radius(self) -> f32 {
        match self {
            Self::Backend => 2.55,
            Self::Frontend => 2.48,
            Self::Database => 2.40,
            Self::Module => 2.28,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Structure {
    pub id: Id,
    pub name: String,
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
            revision: 0,
            sky: Sky::default(),
            structures: vec![],
            links: vec![],
            next_id: 1,
        };
        for (name, kind, tech, pos, note) in [
            (
                "Harbor Core",
                Backend,
                "Rust",
                [0., 0., 0.],
                "Coordinate ships and docking reservations. Prevent overlapping bookings.",
            ),
            (
                "Arrivals",
                Frontend,
                "TypeScript",
                [-11.5, 0., 0.],
                "Display arrivals and delays to the harbor master.",
            ),
            (
                "Berth Registry",
                Database,
                "PostgreSQL",
                [9., 0., 0.],
                "Store berths and their reservation history.",
            ),
            (
                "Dock Control",
                Module,
                "Scheduling",
                [0., 0., -8.],
                "Assign an available berth to each ship.",
            ),
            (
                "Relay",
                Module,
                "Notifications",
                [9., 0., -8.],
                "Notify crews when a berth becomes available.",
            ),
            (
                "Crew Access",
                Module,
                "Authentication",
                [-11.5, 6.5, 0.],
                "Only the harbor master can override a docking assignment.",
            ),
            (
                "Telemetry",
                Module,
                "Monitoring",
                [0., -6.5, 0.],
                "Flag delays and stalled bookings for the operations team.",
            ),
            (
                "Vessel Index",
                Database,
                "SQLite",
                [0., 0., 8.],
                "Look up vessel size and clearance before confirming a berth.",
            ),
            (
                "Dispatch",
                Module,
                "Messaging",
                [9., -6.5, -8.],
                "Queue notifications while a ship is out of range.",
            ),
        ] {
            s.edit(Edit::Add(kind, tech.into(), pos)).unwrap();
            let node = s.structures.last_mut().unwrap();
            node.name = name.into();
            node.notes.push(note.into());
        }
        for (from, to, relation) in [
            (2, 1, Uses),
            (1, 3, Writes),
            (1, 4, Uses),
            (4, 5, Publishes),
            (5, 3, Reads),
            (2, 6, Uses),
            (1, 7, Publishes),
            (1, 8, Reads),
            (5, 9, Publishes),
        ] {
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
    /// Each module owns six docking directions. A connection can be extended
    /// again from the far end without needing a slot on any central structure.
    pub fn ports(&self, anchor: Id, kind: Kind) -> Option<[Point; 6]> {
        let base = self.get(anchor)?;
        Some(std::array::from_fn(|i| {
            let axis = [1, 0, 2][i % 3];
            let gap = (base.kind.clearance()[axis] + kind.clearance()[axis] + 1.5)
                .max([9., 6.5, 8.][axis]);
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
        let ports = self.ports(anchor, kind)?;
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
        if point.iter().any(|n| !n.is_finite() || n.abs() > 120.) {
            return Err("Outside the construction zone");
        }
        for s in &self.structures {
            if Some(s.id) == moving {
                continue;
            }
            let hull = kind.clearance();
            let other = s.kind.clearance();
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
                let base = if kind == Kind::Module {
                    &specialization
                } else {
                    kind.name()
                };
                let name = format!("{base} {id:02}");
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
            Edit::Note(id, note) => {
                if !valid_text(&note, 500) {
                    return Err("Notes must be 1 to 500 characters");
                }
                let notes = &mut self.require(id)?.notes;
                if notes.len() >= 32 {
                    return Err("Note limit reached");
                }
                notes.push(note.trim().into());
            }
            Edit::AddModule(id, section) => self.require(id)?.add_module(section)?,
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
        assert!(
            s.structures
                .iter()
                .all(|node| s.touching(node.id).next().is_some())
        );
        for axis in 0..3 {
            assert!(s.structures.iter().any(|node| node.position[axis] != 0.));
        }
    }
    #[test]
    fn every_module_can_branch_in_six_directions() {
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
    fn attachment_is_all_or_nothing_in_both_directions() {
        for from_new in [true, false] {
            let mut s = Station::default();
            let before = s.clone();
            let new = s.next_structure_id();
            let attach = |anchor, position| Command {
                revision: 0,
                edit: Edit::Attach(
                    Kind::Module,
                    "Search".into(),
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
