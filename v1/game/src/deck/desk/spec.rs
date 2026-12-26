//! The spec is a view of the same requirements the services own. The
//! D-pad traverses the document and X returns to the matching Design row.
use super::*;
use jobs::Tab;
use station::project::Specification;

impl Desk {
    pub fn current_rule(&self) -> Option<usize> {
        let section = self.spec.sections.get(self.section)?;
        (self.row < section.rules.len()).then_some(section.first + self.row)
    }

    pub fn find_observation(&mut self, verdict: Option<station::work::playtest::Verdict>) -> bool {
        let Some(session) = self.panel.playtest.as_ref() else {
            return false;
        };
        let Some(section) = self.spec.sections.get(self.section) else {
            return false;
        };
        let start = self.current_rule().map_or(section.first, |i| i + 1);
        for offset in 0..self.spec.rule_count {
            let rule = (start + offset) % self.spec.rule_count;
            if session.result(&self.panel.board, rule) == verdict
                && let Some((section, _)) = self.spec.rule(rule)
                && let Some(index) = self.spec.locate(&section.scope)
            {
                self.select_section(index, rule - section.first);
                return true;
            }
        }
        false
    }

    pub(super) fn read_spec(&mut self, s: &Station) {
        let mut scope = self.rule_scope();
        let mut row = 0;
        if self.panel.tab == Tab::Brief {
            match self.fields(s).get(self.row) {
                Some(Field::Service(id)) => scope = RuleScope::Service(*id),
                Some(Field::Route(link)) => scope = RuleScope::Route(*link),
                Some(Field::Installed(i))
                    if let Some(id) = self.scope
                        && let Some(m) = self.installed(s, *i) =>
                {
                    scope = RuleScope::Module(id, m.name.clone());
                }
                Some(Field::Note(i)) => row = *i,
                _ => {}
            }
        }
        self.spec = Specification::read(s);
        self.panel.tab = Tab::Spec;
        let index = self.spec.locate(&scope).unwrap_or(0);
        self.select_section(index, row);
    }

    fn select_section(&mut self, index: usize, row: usize) {
        let Some(page) = self.spec.sections.get(index) else {
            return;
        };
        self.section = index;
        self.row = row.min(page.rules.len().saturating_sub(1));
        self.panel.module = None;
        self.panel.route = None;
        self.scope = match &page.scope {
            RuleScope::Project => None,
            RuleScope::Service(id) => Some(*id),
            RuleScope::Module(id, name) => {
                self.panel.module = Some(name.clone());
                Some(*id)
            }
            RuleScope::Route(link) => {
                self.panel.route = Some(*link);
                Some(link.from)
            }
        };
        self.from_project = self.scope.is_some();
    }

    fn jump_section(&mut self, step: i32, service: bool, row: usize) {
        let n = self.spec.sections.len() as i32;
        for distance in 1..=n {
            let i = (self.section as i32 + step * distance).rem_euclid(n) as usize;
            if !service
                || matches!(
                    self.spec.sections[i].scope,
                    RuleScope::Project | RuleScope::Service(_)
                )
            {
                self.select_section(i, row);
                break;
            }
        }
    }

    pub(super) fn show_in_design(&mut self, s: &Station) -> Field {
        self.panel.tab = Tab::Brief;
        let target = if self.notes(s).is_empty() {
            Field::Requirement
        } else {
            Field::Note(self.row)
        };
        let fields = self.fields(s);
        self.row = fields.iter().position(|f| *f == target).unwrap_or(0);
        fields[self.row]
    }

    pub(super) fn browse(
        &mut self,
        s: &Station,
        p: &Pad,
        view: &mut Flight,
        mic: &mut Microphone,
        dt: f32,
    ) {
        if p.cycle != 0 || p.center {
            self.jump_section(if p.center { 1 } else { p.cycle }, p.center, 0);
            return;
        }
        if p.detail || p.cross || p.square {
            let field = self.show_in_design(s);
            if p.detail {
                self.implement(field, s, view);
            } else if p.square || field == Field::Requirement {
                self.row = 0;
                self.record(Field::Requirement, mic);
            } else if let Field::Note(i) = field {
                self.edit_rule(s, i);
            }
            return;
        }
        if p.right != Vec2::ZERO {
            view.orbit(p.right, dt);
        }
        let count = self.notes(s).len().max(1);
        // Offset by one so crossing a section boundary is distinguishable
        // from staying on the only rule in a single-rule section.
        self.row += 1;
        self.move_row(p, count + 2);
        if self.row == 0 {
            self.jump_section(-1, false, usize::MAX);
        } else if self.row > count {
            self.jump_section(1, false, 0);
        } else {
            self.row -= 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn city() -> Station {
        let mut s = Station::workspace();
        for edit in [
            Edit::Dock(Role::Web),
            Edit::Dock(Role::Api),
            Edit::Requirement(None, "First rule".into()),
            Edit::Requirement(None, "Second rule".into()),
            Edit::AddModule(
                1,
                Module {
                    name: "Gallery".into(),
                    equipment: Equipment::Dish,
                    requirements: vec![],
                },
            ),
            Edit::ModuleNote(1, "Gallery".into(), "Compare images".into()),
        ] {
            s.apply(station::Command {
                revision: s.revision,
                edit,
            })
            .unwrap();
        }
        s.apply(station::Command {
            revision: s.revision,
            edit: Edit::RouteNote(s.links[0], "Share on request".into()),
        })
        .unwrap();
        s
    }

    #[test]
    fn move_between_rules_sections_and_services_without_duplicating_a_link() {
        let mut d = Desk::default();
        let s = city();
        d.enter(None, &s);
        d.read_spec(&s);
        let mut view = Flight::default();
        let mut mic = Microphone::default();
        let mut go =
            |d: &mut Desk, y: i32| d.browse(&s, &Pad { y, ..default() }, &mut view, &mut mic, 0.);
        go(&mut d, 1);
        assert_eq!(d.notes(&s)[d.row], "Second rule");
        go(&mut d, 1);
        assert!(d.notes(&s).is_empty());
        assert_eq!(d.scope, Some(1));
        go(&mut d, -1);
        assert_eq!(d.notes(&s)[d.row], "Second rule");
        d.jump_section(1, true, 0);
        d.jump_section(1, false, 0);
        assert_eq!(d.bay(&s), Some((1, 0)));
        go(&mut d, 1);
        assert!(d.diagram(&s) == crate::scene::Diagram::Route(s.links[0]));
        assert_eq!(d.show_in_design(&s), Field::Note(0));
        assert_eq!(d.notes(&s)[0], "Share on request");
        d.read_spec(&s);
        d.jump_section(1, true, 0);
        assert_eq!(d.scope, Some(2));
    }

    #[test]
    fn implement_from_a_spec_preserves_the_selected_rule_and_module() {
        let mut d = Desk::default();
        let s = city();
        d.enter(Some(1), &s);
        d.row = d
            .fields(&s)
            .iter()
            .position(|f| *f == Field::Installed(0))
            .unwrap();
        d.panel.board.models.push(station::work::Model {
            id: "demo".into(),
            efforts: vec!["medium".into()],
        });
        d.panel.model = "demo".into();
        d.panel.effort = "medium".into();
        d.read_spec(&s);
        assert_eq!(d.notes(&s)[0], "Compare images");
        d.browse(
            &s,
            &Pad {
                detail: true,
                ..default()
            },
            &mut Flight::default(),
            &mut Microphone::default(),
            0.,
        );
        d.voice = Some(Field::Instruction);
        d.draft = Some("Keep the original photo visible".into());
        assert!(d.attach_instruction());
        let focus = d.panel.pending.unwrap();
        assert_eq!(focus.job.subject, Some(1));
        assert_eq!(focus.job.module.as_deref(), Some("Gallery"));
        assert_eq!(
            d.spec.rule(focus.rule_index.unwrap()).unwrap().1,
            "Compare images"
        );
        assert_eq!(
            focus.instruction.as_deref(),
            Some("Keep the original photo visible")
        );
    }
}
