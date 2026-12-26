//! A reader's index of the accepted design. No build artifacts, agent
//! responses, or transient instructions are part of this document.
use super::{RuleScope, Station};

#[derive(Debug, Default)]
pub struct Specification {
    pub sections: Vec<Section>,
    pub rule_count: usize,
}

#[derive(Debug)]
pub struct Section {
    pub scope: RuleScope,
    pub title: String,
    pub rules: Vec<String>,
    pub first: usize,
}

impl Specification {
    fn add(&mut self, scope: RuleScope, title: String, rules: &[String]) {
        self.sections.push(Section {
            scope,
            title,
            rules: rules.to_vec(),
            first: self.rule_count,
        });
        self.rule_count += rules.len();
    }

    /// Follow each service with its responsibilities and outgoing connections.
    /// Include empty sections so the reader can see where decisions are missing.
    pub fn read(city: &Station) -> Self {
        let mut spec = Self::default();
        let Some(project) = &city.project else {
            return spec;
        };
        spec.add(RuleScope::Project, city.name.clone(), &project.requirements);
        for node in &city.structures {
            let id = node.id;
            if city.role(id).is_none() {
                continue;
            }
            spec.add(RuleScope::Service(id), node.name.clone(), &node.notes);
            for module in &node.modules {
                spec.add(
                    RuleScope::Module(id, module.name.clone()),
                    format!("{}   /   {}", node.name, module.name),
                    &module.requirements,
                );
            }
            for &edge in city
                .links
                .iter()
                .filter(|l| l.from == id && city.role(l.to).is_some())
            {
                spec.add(
                    RuleScope::Route(edge),
                    city.route_name(edge),
                    city.route_notes(edge),
                );
            }
        }
        spec
    }

    /// Render a fresh text document without persisting an independent copy.
    /// Keep numbering identical to the Spec tab even for empty sections.
    pub fn text(city: &Station) -> String {
        use std::fmt::Write;
        let spec = Self::read(city);
        let mut out = format!(
            "{}\nDesign revision {:03}    /    Sections {}    /    Rules {}\n",
            city.name,
            city.revision,
            spec.sections.len(),
            spec.rule_count
        );
        for section in &spec.sections {
            let heading = match section.scope {
                RuleScope::Project => "Project requirements".to_owned(),
                RuleScope::Service(id) => {
                    let role = city.role(id).expect("spec indexes project roles").name();
                    let tech = &city
                        .get(id)
                        .expect("spec indexes existing services")
                        .specialization;
                    if role == section.title {
                        format!("Service    /    {role}    /    {tech}")
                    } else {
                        format!(
                            "Service    /    {}    /    {role}    /    {tech}",
                            section.title
                        )
                    }
                }
                _ => format!("{}    /    {}", section.kind(), section.title),
            };
            writeln!(out, "\n{heading}").unwrap();
            if section.rules.is_empty() {
                out.push_str("    No requirements recorded.\n");
            }
            for (i, text) in section.rules.iter().enumerate() {
                writeln!(out, "    {:02}. {text}", section.first + i + 1).unwrap();
            }
        }
        out
    }

    /// Indexes only have meaning inside a specific design revision. A
    /// section without rules occupies no indexes.
    pub fn rule(&self, index: usize) -> Option<(&Section, &str)> {
        let i = self
            .sections
            .partition_point(|s| s.first <= index)
            .checked_sub(1)?;
        let section = &self.sections[i];
        Some((section, section.rules.get(index - section.first)?))
    }

    pub fn locate(&self, scope: &RuleScope) -> Option<usize> {
        self.sections
            .iter()
            .position(|section| &section.scope == scope)
    }
}

impl Section {
    pub fn kind(&self) -> &'static str {
        match self.scope {
            RuleScope::Project => "Project",
            RuleScope::Service(_) => "Service",
            RuleScope::Module(_, _) => "Module",
            RuleScope::Route(link) => link.relation.name(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Edit, Equipment, Module, project::Role};

    #[test]
    fn empty_sections_and_shared_connections_have_one_position_in_the_spec() {
        let mut s = Station::workspace();
        assert!(Specification::read(&Station::default()).sections.is_empty());
        assert_eq!(Specification::read(&s).sections.len(), 1);
        for edit in [
            Edit::Dock(Role::Web),
            Edit::Dock(Role::Api),
            Edit::Requirement(None, "All devices".into()),
            Edit::Requirement(Some(1), "New".into()),
            Edit::AddModule(
                1,
                Module {
                    name: "Gallery".into(),
                    equipment: Equipment::Dish,
                    requirements: vec![],
                },
            ),
            Edit::ModuleNote(1, "Gallery".into(), "Compare portraits".into()),
        ] {
            s.edit(edit).unwrap();
        }
        let link = s.links[0];
        s.edit(Edit::RouteNote(link, "Send my selection".into()))
            .unwrap();
        s.edit(Edit::RouteNote(link, "Ask before sending".into()))
            .unwrap();
        let spec = Specification::read(&s);
        assert_eq!(spec.rule_count, 5);
        assert_eq!(spec.sections.len(), 5);
        let at = spec.locate(&RuleScope::Route(link)).unwrap();
        assert_eq!(spec.sections[at].first, 3);
        assert_eq!(spec.rule(3).unwrap().1, "Send my selection");
        assert_eq!(spec.rule(4).unwrap().0.scope, RuleScope::Route(link));
        assert!(spec.rule(5).is_none());
        assert_eq!(spec.sections[at].title, "Web → API");
        assert_eq!(
            spec.sections[at].rules,
            ["Send my selection", "Ask before sending"]
        );
        assert_eq!(spec.sections[at - 1].rules, ["Compare portraits"]);
        assert!(spec.sections[at + 1].rules.is_empty());
        let text = Specification::text(&s);
        for line in [
            "Project requirements",
            "Service    /    Web    /    TypeScript",
            "Module    /    Web   /   Gallery",
            "03. Compare portraits",
            "Depends on    /    Web → API",
            "04. Send my selection",
            "05. Ask before sending",
            "Service    /    API    /    Python",
            "No requirements recorded.",
        ] {
            assert_eq!(text.matches(line).count(), 1, "{text}");
        }
        assert!(!text.contains("Dish") && !text.contains("frontend/"));
        s.edit(Edit::Rename(1, "Client".into())).unwrap();
        let renamed = Specification::text(&s);
        assert!(
            renamed.contains("Client → API")
                && renamed.contains("Client    /    Web    /    TypeScript")
        );
        assert_eq!(renamed.matches("04. Send my selection").count(), 1);
        s.edit(Edit::Disconnect(link)).unwrap();
        assert_eq!(Specification::read(&s).rule_count, 3);
        assert!(!Specification::text(&s).contains("Send my selection"));
    }
}
