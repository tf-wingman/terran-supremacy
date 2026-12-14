//! The controller selects scope and intent. Voice only supplies editable facts.
use super::*;
use crate::voice::{Microphone, Phase};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Requirement,
    Name,
    Module,
    Note(usize),
}

impl Field {
    pub fn label(self, service: bool) -> &'static str {
        match self {
            Self::Requirement => "Add requirement",
            Self::Name if service => "Rename service",
            Self::Name => "Name project",
            Self::Module => "Install module",
            Self::Note(_) => "Requirement",
        }
    }
    fn normalize(self, s: &str) -> String {
        if matches!(self, Self::Name | Self::Module) {
            s.trim()
                .trim_end_matches(['.', '!', ',', '?'])
                .trim()
                .into()
        } else {
            s.trim().into()
        }
    }
}

#[derive(Default)]
pub struct Desk {
    pub panel: jobs::Panel,
    pub scope: Option<Id>,
    pub row: usize,
    pub voice: Option<Field>,
    pub phase: Phase,
    pub seconds: f32,
    pub draft: Option<String>,
    pub error: Option<String>,
    pub remove: Option<usize>,
    revision: i64,
    held: bool,
}

impl Desk {
    pub fn enter(&mut self, scope: Option<Id>, s: &Station) {
        self.cancel();
        self.panel.tab = jobs::Tab::Brief;
        self.panel.error = None;
        self.panel.pending = None;
        self.panel.reader = None;
        self.row = 0;
        self.scope = scope.filter(|&id| s.role(id).is_some());
        self.revision = s.revision;
    }
    fn cancel(&mut self) {
        self.voice = None;
        self.phase = Phase::Idle;
        self.seconds = 0.;
        self.draft = None;
        self.error = None;
        self.remove = None;
    }
    pub fn scope_name<'a>(&self, s: &'a Station) -> &'a str {
        self.scope
            .and_then(|id| s.get(id))
            .map_or("Whole project", |n| &n.name)
    }
    pub fn notes<'a>(&self, s: &'a Station) -> &'a [String] {
        match self.scope {
            Some(id) => s.get(id).map(|n| n.notes.as_slice()),
            None => s.project.as_ref().map(|p| p.requirements.as_slice()),
        }
        .unwrap_or_default()
    }
    pub fn fields(&self, s: &Station) -> Vec<Field> {
        let mut fields = vec![Field::Requirement, Field::Name];
        if self.scope.is_some() {
            fields.push(Field::Module);
        }
        fields.extend((0..self.notes(s).len()).rev().map(Field::Note));
        fields
    }
    pub fn equipment(&self, s: &Station) -> Equipment {
        let index = self
            .scope
            .and_then(|id| s.get(id))
            .map_or(0, |n| n.modules.len());
        Equipment::ALL[index % Equipment::ALL.len()]
    }
    fn edit(&self, s: &Station) -> Option<Edit> {
        let text = self.draft.clone()?;
        Some(match self.voice? {
            Field::Name => match self.scope {
                Some(id) => Edit::Rename(id, text),
                None => Edit::ProjectName(text),
            },
            Field::Requirement => Edit::Requirement(self.scope, text),
            Field::Module => Edit::AddModule(
                self.scope?,
                Module {
                    name: text,
                    requirements: vec![],
                    equipment: self.equipment(s),
                },
            ),
            Field::Note(_) => return None,
        })
    }
    fn record(&mut self, field: Field, mic: &mut Microphone) {
        self.cancel();
        self.voice = Some(field);
        self.error = mic.open().err();
        self.phase = mic.phase;
    }
    fn speak(&mut self, p: &Pad, s: &Station, dt: f32, mic: &mut Microphone, sync: &mut SyncState) {
        let Some(field) = self.voice else {
            return;
        };
        if p.square {
            self.record(field, mic);
        } else if p.cross {
            if let Some(edit) = self.edit(s) {
                if sync.submit(s, edit) {
                    self.cancel();
                }
                return;
            }
            if mic.phase == Phase::Live {
                self.error = mic.finish().err();
            } else if self.error.is_some() {
                self.record(field, mic);
            }
        }
        if let Some(result) = mic.tick(dt) {
            match result {
                Ok(text) => self.draft = Some(field.normalize(&text)),
                Err(e) => self.error = Some(e),
            }
        }
        self.phase = mic.phase;
        self.seconds = mic.elapsed;
    }
    fn cycle(&mut self, s: &Station, f: &mut Flight, step: i32) {
        let ids: Vec<_> = std::iter::once(None)
            .chain(s.structures.iter().map(|n| Some(n.id)))
            .collect();
        let i = ids.iter().position(|&id| id == self.scope).unwrap_or(0);
        self.scope = ids[(i as i32 + step).rem_euclid(ids.len() as i32) as usize];
        self.row = 0;
        self.cancel();
        if let Some(id) = self.scope {
            f.focus(s, id);
        } else {
            f.home();
        }
    }
    pub(super) fn move_row(&mut self, p: &Pad, len: usize) {
        let stick = p.left.y.abs() > 0.52;
        let step = if stick && !self.held {
            -(p.left.y.signum() as i32)
        } else {
            p.y
        };
        self.held = stick;
        self.row = (self.row as i32 + step).rem_euclid(len.max(1) as i32) as usize;
    }
}

impl Controls<'_, '_> {
    pub(super) fn work(&mut self, d: &mut Deck, s: &Station, p: &Pad, dt: f32) {
        let desk = &mut d.desk;
        let mic = &mut self.mic;
        let sync = &mut self.sync;
        if s.project.is_none() || desk.scope.is_some_and(|id| s.role(id).is_none()) {
            mic.cancel();
            desk.cancel();
            d.close();
            return;
        }
        if desk.revision != s.revision {
            desk.revision = s.revision;
            desk.row = 0;
            if desk.remove.is_some() || desk.voice.is_some() {
                desk.cancel();
                mic.cancel();
                sync.show("Station changed. Select the field again.");
                return;
            }
        }
        if desk.panel.reader.is_some() {
            self.jobs.read(&mut desk.panel, p, dt);
            return;
        }
        if !p.connected || p.circle || p.options {
            if desk.panel.pending.take().is_some() {
                return;
            }
            if desk.voice.is_some() || desk.remove.is_some() {
                desk.cancel();
                mic.cancel();
            } else if p.circle || p.options {
                d.back();
            }
            return;
        }
        if desk.voice.is_some() {
            desk.speak(p, s, dt, mic, sync);
            return;
        }
        if sync.busy {
            return;
        }
        if let Some(index) = desk.remove {
            if p.square && sync.submit(s, Edit::Forget(desk.scope, index)) {
                desk.cancel();
            }
            return;
        }
        if desk.panel.pending.is_some() || desk.panel.busy {
            self.jobs.action(desk, s, p);
            return;
        }
        if p.triangle {
            desk.panel.tab = jobs::Tab::Runs;
            desk.row = 0;
            desk.panel.error = None;
            return;
        }
        if p.x != 0 {
            desk.panel.tab = desk.panel.tab.step(p.x);
            desk.panel.error = None;
            desk.row = 0;
            return;
        }
        if p.cycle != 0 {
            desk.cycle(s, &mut self.view, p.cycle);
            return;
        }
        self.view.orbit(p.right, dt);
        if desk.panel.tab != jobs::Tab::Brief {
            self.jobs.action(desk, s, p);
            return;
        }
        let fields = desk.fields(s);
        desk.move_row(p, fields.len());
        if p.square {
            desk.row = 0;
            desk.record(Field::Requirement, mic);
        } else if p.cross {
            match fields[desk.row] {
                Field::Note(i) => desk.remove = Some(i),
                Field::Module
                    if let Some(id) = desk.scope
                        && let Err(e) = s.can_expand(id) =>
                {
                    sync.show(e)
                }
                field => desk.record(field, mic),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_reviewed_draft_becomes_a_scoped_edit() {
        let mut s = Station::workspace();
        s.apply(station::Command {
            revision: 0,
            edit: Edit::Dock(Role::Web),
        })
        .unwrap();
        let mut desk = Desk::default();
        desk.enter(None, &s);
        desk.voice = Some(Field::Name);
        assert!(desk.edit(&s).is_none());
        desk.draft = Some(Field::Name.normalize("Orbit Atlas."));
        assert!(matches!(desk.edit(&s),Some(Edit::ProjectName(n)) if n=="Orbit Atlas"));
        desk.cycle(&s, &mut Flight::default(), 1);
        assert!(desk.edit(&s).is_none());
        desk.voice = Some(Field::Requirement);
        desk.draft = Some(Field::Requirement.normalize("Show our schedule."));
        assert!(
            matches!(desk.edit(&s),Some(Edit::Requirement(Some(1),n)) if n=="Show our schedule.")
        );
        desk.voice = Some(Field::Module);
        desk.draft = Some("Calendar".into());
        assert!(matches!(desk.edit(&s),Some(Edit::AddModule(1,m)) if m.name=="Calendar"));
        desk.cancel();
        assert!(desk.edit(&s).is_none());
    }
}
