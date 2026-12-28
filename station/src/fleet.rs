//! Stable design snapshots, approval records and worker reports.
use crate::{Diagram, Id, Library, Provider};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Brief {
    pub project_id: Id,
    pub project: String,
    pub revision: i64,
    /// Empty means the entire page. Locked selection includes internal routes.
    pub selection: Vec<Id>,
    pub diagram: Diagram,
    /// Names for the outside ends of explicitly selected boundary links.
    pub context: Vec<(Id, String)>,
}

impl Brief {
    pub fn capture(library: &Library, diagram_id: Id, selection: &[Id]) -> Result<Self, String> {
        let (project, source) = library
            .diagram(diagram_id)
            .ok_or("Diagram no longer exists")?;
        let mut diagram = source.clone();
        let mut ids = selection.to_vec();
        let mut context = vec![];
        if ids.is_empty() {
            if !source.locked {
                return Err("Lock the diagram first".into());
            }
        } else {
            ids.sort_unstable();
            ids.dedup();
            for id in &ids {
                if !source.locked(*id) || (source.node(*id).is_none() && source.link(*id).is_none())
                {
                    return Err("Lock every selected item first".into());
                }
            }
            diagram.nodes.retain(|n| ids.binary_search(&n.id).is_ok());
            diagram.links.retain(|e| ids.binary_search(&e.id).is_ok());
            for e in &diagram.links {
                for id in [e.from, e.to] {
                    if diagram.node(id).is_none() && !context.iter().any(|(i, _)| *i == id) {
                        let n = source.node(id).ok_or("Missing connection endpoint")?;
                        context.push((n.id, n.label.clone()));
                    }
                }
            }
        }
        if diagram.nodes.is_empty() && diagram.links.is_empty() {
            return Err("Add a node before requesting a plan".into());
        }
        Ok(Self {
            project_id: project.id,
            project: project.name.clone(),
            revision: library.revision,
            selection: ids,
            diagram,
            context,
        })
    }

    /// Ancillary edits outside a selected scope must not cancel an active build.
    pub fn protected(&self, library: &Library) -> bool {
        let Some((project, d)) = library.diagram(self.diagram.id) else {
            return false;
        };
        if project.id != self.project_id {
            return false;
        }
        if self.selection.is_empty() {
            return &self.diagram == d;
        }
        self.diagram
            .nodes
            .iter()
            .all(|n| d.locked(n.id) && d.node(n.id) == Some(n))
            && self
                .diagram
                .links
                .iter()
                .all(|l| d.locked(l.id) && d.link(l.id) == Some(l))
    }

    pub fn overlaps(&self, other: &Self) -> bool {
        self.diagram.id == other.diagram.id
            && (self.selection.is_empty()
                || other.selection.is_empty()
                || self.selection.iter().any(|id| other.selection.contains(id)))
    }
}

impl Diagram {
    /// Selecting a group implicitly includes the connectors between those nodes.
    pub fn scope(&self, selection: &[Id]) -> Vec<Id> {
        let mut ids = selection.to_vec();
        for link in &self.links {
            if selection.contains(&link.from) && selection.contains(&link.to) {
                ids.push(link.id)
            }
        }
        ids.sort_unstable();
        ids.dedup();
        ids
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Documents {
    pub scope: String,
    pub specification: String,
    pub plan: String,
    pub directives: String,
    pub checks: String,
}
impl Documents {
    pub fn sections(&self) -> [(&'static str, &str); 5] {
        [
            ("Scope", &self.scope),
            ("Specification", &self.specification),
            ("Plan", &self.plan),
            ("Directives", &self.directives),
            ("Checks", &self.checks),
        ]
    }
    pub fn valid(&self) -> bool {
        self.sections()
            .iter()
            .all(|(_, s)| !s.trim().is_empty() && s.len() <= 32768 && !s.contains('\0'))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Phase {
    Planning,
    Review,
    Building,
    Complete,
    Failed,
    Cancelled,
}
impl Phase {
    pub fn active(self) -> bool {
        matches!(self, Self::Planning | Self::Review | Self::Building)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Run {
    pub id: Id,
    pub provider: Provider,
    pub phase: Phase,
    pub brief: Brief,
    pub instruction: String,
    pub documents: Option<Documents>,
    pub progress: String,
    pub files: Vec<String>,
    pub baseline: Option<Id>,
    pub approved_at: Option<String>,
    pub created_at: String,
    pub directory: Option<String>,
    pub preview: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RequestPlan {
    pub revision: i64,
    pub diagram: Id,
    pub selection: Vec<Id>,
    pub instruction: String,
    pub provider: Provider,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Approval {
    pub id: Id,
    /// The server compares all five sections to the saved proposal.
    pub documents: Documents,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Kind, Link, Node, Project};

    #[test]
    fn partial_snapshot_excludes_unlocked_notes_and_freezes_internal_connections() {
        let mut p = Project::new("Demo");
        let d = &mut p.diagrams[0];
        let id = d.id;
        let mut private = Node::new(Kind::Text, 0., 90.);
        private.note = "Unrelated work".into();
        d.nodes = vec![
            Node::new(Kind::App, 0., 0.),
            Node::new(Kind::Cloud, 100., 0.),
            private,
        ];
        let a = d.nodes[0].id;
        let b = d.nodes[1].id;
        d.links = vec![Link::new(a, b), Link::new(b, d.nodes[2].id)];
        let scope = d.scope(&[a, b]);
        assert_eq!(scope.len(), 3);
        d.set_lock(&scope, true);
        let mut lib = Library {
            projects: vec![p],
            revision: 0,
        };
        assert!(Brief::capture(&lib, id, &[]).is_err());
        assert!(Brief::capture(&lib, id, &[Id::now_v7()]).is_err());
        let brief = Brief::capture(&lib, id, &scope).unwrap();
        assert!(
            !serde_json::to_string(&brief)
                .unwrap()
                .contains("Unrelated work")
        );
        lib.projects[0].diagrams[0].nodes[2].note.clear();
        assert!(brief.protected(&lib));
        lib.projects[0].diagrams[0].links[0].label = "API".into();
        assert!(!brief.protected(&lib));
    }

    #[test]
    fn whole_page_protects_structure_while_other_tabs_remain_editable() {
        let mut p = Project::new("Demo");
        let d = &mut p.diagrams[0];
        let id = d.id;
        d.nodes.push(Node::new(Kind::User, 0., 0.));
        d.locked = true;
        let mut lib = Library {
            projects: vec![p],
            revision: 1,
        };
        let brief = Brief::capture(&lib, id, &[]).unwrap();
        lib.projects[0].diagrams.push(Diagram::new("Next"));
        assert!(brief.protected(&lib));
        lib.projects[0].diagrams[0].locked = false;
        assert!(!brief.protected(&lib));
    }
}
