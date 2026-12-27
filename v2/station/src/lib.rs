//! The design graph is independent of Bevy, the artwork and the agent providers.
pub mod examples;
pub mod fleet;
pub mod geometry;
pub mod interchange;
mod notation;
pub use notation::{Cardinality, LinkKind, Trace};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
pub use uuid::Uuid as Id;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    User,
    App,
    Server,
    Database,
    Cloud,
    External,
    Queue,
    Cache,
    Worker,
    Rectangle,
    Ellipse,
    Decision,
    Text,
    Note,
    Process,
    Gateway,
    Model,
    Bucket,
    Wallet,
    Success,
    Failure,
    Table,
    Lifeline,
    Frame,
    Phase,
}
impl Kind {
    pub const ALL: [Self; 25] = [
        Self::User,
        Self::App,
        Self::Server,
        Self::Database,
        Self::Cloud,
        Self::External,
        Self::Queue,
        Self::Cache,
        Self::Worker,
        Self::Rectangle,
        Self::Ellipse,
        Self::Decision,
        Self::Text,
        Self::Note,
        Self::Process,
        Self::Gateway,
        Self::Model,
        Self::Bucket,
        Self::Wallet,
        Self::Success,
        Self::Failure,
        Self::Table,
        Self::Lifeline,
        Self::Frame,
        Self::Phase,
    ];
    pub fn backdrop(self) -> bool {
        matches!(self, Self::Frame | Self::Phase)
    }
    pub fn ship(self) -> bool {
        !matches!(
            self,
            Self::Rectangle
                | Self::Ellipse
                | Self::Decision
                | Self::Text
                | Self::Note
                | Self::Frame
                | Self::Phase
        )
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::User => "User",
            Self::App => "App",
            Self::Server => "Server",
            Self::Database => "Database",
            Self::Cloud => "Cloud",
            Self::External => "External",
            Self::Queue => "Queue",
            Self::Cache => "Cache",
            Self::Worker => "Worker",
            Self::Rectangle => "Rectangle",
            Self::Ellipse => "Ellipse",
            Self::Decision => "Decision",
            Self::Text => "Text",
            Self::Note => "Note",
            Self::Process => "Process",
            Self::Gateway => "Gateway",
            Self::Model => "Model",
            Self::Bucket => "Bucket",
            Self::Wallet => "Wallet",
            Self::Success => "Success",
            Self::Failure => "Failure",
            Self::Table => "Table",
            Self::Lifeline => "Lifeline",
            Self::Frame => "Frame",
            Self::Phase => "Phase",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Node {
    pub id: Id,
    pub kind: Kind,
    pub label: String,
    pub stack: String,
    pub note: String,
    /// Center in diagram units. The viewport never changes these coordinates.
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub locked: bool,
    pub detail: Option<Id>,
    pub color: u8,
}
impl Node {
    pub fn new(kind: Kind, x: f32, y: f32) -> Self {
        let (w, h) = match kind {
            Kind::Note => (186., 110.),
            Kind::Text => (145., 48.),
            Kind::Server => (158., 110.),
            Kind::Table => (260., 184.),
            Kind::Frame => (520., 300.),
            Kind::Phase => (640., 36.),
            Kind::Lifeline => (172., 480.),
            _ => (128., 94.),
        };
        Self {
            id: Id::now_v7(),
            kind,
            label: kind.name().into(),
            stack: String::new(),
            note: String::new(),
            x,
            y,
            w,
            h,
            locked: false,
            detail: None,
            color: 0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Route {
    Direct,
    Orthogonal,
    Curve,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Arrows {
    Forward,
    Both,
    None,
}

/// A fixed midpoint on a node boundary. An absent port follows the route.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Port {
    Left,
    Top,
    Right,
    Bottom,
}
impl Port {
    pub const ALL: [Self; 4] = [Self::Left, Self::Top, Self::Right, Self::Bottom];

    pub fn fraction(self) -> [f32; 2] {
        match self {
            Self::Left => [0., 0.5],
            Self::Top => [0.5, 0.],
            Self::Right => [1., 0.5],
            Self::Bottom => [0.5, 1.],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Link {
    pub id: Id,
    pub from: Id,
    pub to: Id,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_port: Option<Port>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to_port: Option<Port>,
    pub label: String,
    pub note: String,
    pub route: Route,
    pub arrows: Arrows,
    #[serde(default, skip_serializing_if = "LinkKind::is_bridge")]
    pub kind: LinkKind,
    /// Source and destination multiplicities, in that order.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cardinality: Option<[Cardinality; 2]>,
    #[serde(default, skip_serializing_if = "Trace::is_empty")]
    pub trace: Trace,
    pub color: u8,
    pub locked: bool,
    pub bend: Option<[f32; 2]>,
}
impl Link {
    pub fn new(from: Id, to: Id) -> Self {
        Self {
            id: Id::now_v7(),
            from,
            to,
            from_port: None,
            to_port: None,
            label: String::new(),
            note: String::new(),
            route: Route::Direct,
            arrows: Arrows::Forward,
            kind: LinkKind::Bridge,
            cardinality: None,
            trace: Trace::default(),
            color: 0,
            locked: false,
            bend: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Diagram {
    pub id: Id,
    pub name: String,
    pub locked: bool,
    pub nodes: Vec<Node>,
    pub links: Vec<Link>,
}
impl Diagram {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            id: Id::now_v7(),
            name: name.into(),
            locked: false,
            nodes: vec![],
            links: vec![],
        }
    }
    pub fn node(&self, id: Id) -> Option<&Node> {
        self.nodes.iter().find(|n| n.id == id)
    }
    pub fn link(&self, id: Id) -> Option<&Link> {
        self.links.iter().find(|n| n.id == id)
    }
    pub fn ids(&self) -> impl Iterator<Item = Id> + '_ {
        self.nodes
            .iter()
            .map(|n| n.id)
            .chain(self.links.iter().map(|e| e.id))
    }
    pub fn locked(&self, id: Id) -> bool {
        self.locked
            || self.node(id).is_some_and(|n| n.locked)
            || self.link(id).is_some_and(|e| e.locked)
    }
    pub fn set_lock(&mut self, ids: &[Id], lock: bool) {
        if ids.is_empty() {
            self.locked = lock;
            return;
        }
        for n in &mut self.nodes {
            if ids.contains(&n.id) {
                n.locked = lock
            }
        }
        for e in &mut self.links {
            if ids.contains(&e.id) {
                e.locked = lock
            }
        }
    }
    pub fn remove(&mut self, ids: &[Id]) {
        if self.locked {
            return;
        }
        self.nodes.retain(|n| {
            n.locked
                || !ids.contains(&n.id)
                || self
                    .links
                    .iter()
                    .any(|e| e.locked && [e.from, e.to].contains(&n.id))
        });
        let remaining: HashSet<_> = self.nodes.iter().map(|n| n.id).collect();
        self.links.retain(|e| {
            e.locked
                || (!ids.contains(&e.id)
                    && remaining.contains(&e.from)
                    && remaining.contains(&e.to))
        });
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Project {
    pub id: Id,
    pub name: String,
    /// The first diagram is the master.
    pub diagrams: Vec<Diagram>,
}
impl Project {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            id: Id::now_v7(),
            name: name.into(),
            diagrams: vec![Diagram::new("System overview")],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Library {
    pub revision: i64,
    pub projects: Vec<Project>,
}

fn name(s: &str) -> bool {
    !s.trim().is_empty() && s.len() <= 256 && !s.contains('\0')
}
fn position(v: f32) -> bool {
    v.is_finite() && v.abs() <= 1_000_000.
}
impl Library {
    pub fn diagram(&self, id: Id) -> Option<(&Project, &Diagram)> {
        self.projects
            .iter()
            .find_map(|p| p.diagrams.iter().find(|d| d.id == id).map(|d| (p, d)))
    }
    pub fn validate(&self) -> Result<(), String> {
        let mut seen = HashSet::new();
        let mut fresh = |id: Id| !id.is_nil() && seen.insert(id);
        if self.projects.is_empty() {
            return Err("Keep at least one project".into());
        }
        for p in &self.projects {
            if !fresh(p.id) || !name(&p.name) || p.diagrams.is_empty() {
                return Err("Invalid project or missing master diagram".into());
            }
            for d in &p.diagrams {
                if !fresh(d.id) || !name(&d.name) {
                    return Err("Give each diagram a name and unique ID".into());
                }
                let mut nodes = HashSet::new();
                for n in &d.nodes {
                    if !fresh(n.id)
                        || !position(n.x)
                        || !position(n.y)
                        || !(32. ..=4096.).contains(&n.w)
                        || !(24. ..=4096.).contains(&n.h)
                        || n.label.len() > 512
                        || n.note.len() > 65536
                        || n.stack.len() > 512
                        || n.label.contains('\0')
                        || n.note.contains('\0')
                        || n.stack.contains('\0')
                        || n.color > 6
                        || n.detail.is_some_and(|id| {
                            id == d.id || !p.diagrams.iter().any(|page| page.id == id)
                        })
                    {
                        return Err("Invalid node, geometry or detail diagram".into());
                    }
                    nodes.insert(n.id);
                }
                for e in &d.links {
                    if !fresh(e.id)
                        || !e.valid_notation()
                        || !nodes.contains(&e.from)
                        || !nodes.contains(&e.to)
                        || e.label.len() > 512
                        || e.note.len() > 65536
                        || e.label.contains('\0')
                        || e.note.contains('\0')
                        || e.color > 6
                        || e.bend.is_some_and(|b| !b.into_iter().all(position))
                    {
                        return Err("Invalid connector or missing endpoint".into());
                    }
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
    fn links_without_ports_keep_the_original_wire_format() {
        let mut link = Link::new(Id::now_v7(), Id::now_v7());
        let legacy = serde_json::to_value(&link).unwrap();
        assert!(legacy.get("from_port").is_none() && legacy.get("to_port").is_none());
        assert_eq!(link, serde_json::from_value(legacy).unwrap());
        link.from_port = Some(Port::Left);
        link.to_port = Some(Port::Bottom);
        let pinned = serde_json::to_value(&link).unwrap();
        assert_eq!(pinned["from_port"], "Left");
        assert_eq!(pinned["to_port"], "Bottom");
        assert_eq!(link, serde_json::from_value(pinned).unwrap());
    }
    #[test]
    fn links_and_locks_survive_roundtrip_and_deletion() {
        let mut p = Project::new("Example");
        let d = &mut p.diagrams[0];
        d.nodes = vec![
            Node::new(Kind::App, 0., 0.),
            Node::new(Kind::Server, 200., 0.),
        ];
        let a = d.nodes[0].id;
        d.links.push(Link::new(a, d.nodes[1].id));
        let link = d.links[0].id;
        d.set_lock(&[link], true);
        d.remove(&[a, link]);
        assert_eq!(d.nodes.len(), 2);
        let mut library = Library {
            revision: 0,
            projects: vec![p],
        };
        library.validate().unwrap();
        let json = serde_json::to_string(&library).unwrap();
        assert_eq!(library, serde_json::from_str(&json).unwrap());
        let d = &mut library.projects[0].diagrams[0];
        d.set_lock(&[link], false);
        d.remove(&[a]);
        assert!(d.links.is_empty());
        d.links.push(Link::new(a, d.nodes[0].id));
        assert!(library.validate().is_err());
    }
    #[test]
    fn detail_must_belong_to_the_same_project() {
        let mut a = Project::new("One");
        let b = Project::new("Two");
        let mut node = Node::new(Kind::User, 0., 0.);
        node.detail = Some(b.diagrams[0].id);
        a.diagrams[0].nodes.push(node);
        assert!(
            Library {
                revision: 0,
                projects: vec![a, b]
            }
            .validate()
            .is_err()
        );
    }
}

/// Each assignment uses one fresh session with the operator's chosen provider.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Provider {
    Codex,
    OpenCode,
}
