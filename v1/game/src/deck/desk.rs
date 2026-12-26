//! The controller selects scope and intent. Voice only supplies editable facts.
use super::*;
use crate::voice::{Microphone, Phase};
mod selection;
mod spec;
mod spelling;
use selection::Selection;
use station::project::RuleScope;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Instruction,
    Requirement,
    Name,
    Module,
    Service(Id),
    Installed(usize),
    Route(Link),
    Note(usize),
}

impl Field {
    pub fn label(self, service: bool) -> &'static str {
        match self {
            Self::Instruction => "This run only",
            Self::Requirement => "Add requirement",
            Self::Name if service => "Rename service",
            Self::Name => "Name project",
            Self::Module => "Install module",
            Self::Service(_) => "Service",
            Self::Installed(_) => "Module",
            Self::Route(_) => "Connection",
            Self::Note(_) => "Edit requirement",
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
    pub spec: station::project::Specification,
    pub section: usize,
    pub panel: jobs::Panel,
    pub scope: Option<Id>,
    pub row: usize,
    pub voice: Option<Field>,
    pub phase: Phase,
    pub seconds: f32,
    pub draft: Option<String>,
    pub selection: Option<Selection>,
    pub undo: Option<String>,
    pub error: Option<String>,
    pub rule_menu: Option<usize>,
    revision: i64,
    held: bool,
    from_project: bool,
    design_row: Option<usize>,
}

impl Desk {
    pub fn diagram(&self, s: &Station) -> crate::scene::Diagram {
        use crate::scene::Diagram;
        if let Some(job) = self.panel.focus(self.row) {
            if let Some(link) = job.route.filter(|l| s.links.contains(l)) {
                return Diagram::Route(link);
            }
            return job
                .subject
                .filter(|&id| s.get(id).is_some())
                .map_or(Diagram::Project, Diagram::Service);
        }
        if self.panel.tab == jobs::Tab::Docker {
            return Diagram::Project;
        }
        if let Some(link) = self.panel.route {
            return Diagram::Route(link);
        }
        if self.panel.tab == jobs::Tab::Brief && self.voice.is_none() {
            match self.fields(s).get(self.row) {
                Some(Field::Route(link)) => return Diagram::Route(*link),
                Some(Field::Service(id)) => return Diagram::Service(*id),
                _ => {}
            }
        }
        self.scope.map_or(Diagram::Project, Diagram::Service)
    }

    pub fn bay(&self, s: &Station) -> Option<(Id, usize)> {
        if self.panel.reader.is_some() || self.panel.teams.is_some() {
            return None;
        }
        let (id, name) = if let Some(job) = self.panel.focus(self.row) {
            (job.subject?, job.module.as_deref()?)
        } else if self.panel.tab == jobs::Tab::Brief
            && let Some(Field::Installed(i)) = self.fields(s).get(self.row)
        {
            return Some((self.scope?, *i));
        } else if matches!(
            self.panel.tab,
            jobs::Tab::Brief | jobs::Tab::Codex | jobs::Tab::Spec
        ) {
            (self.scope?, self.panel.module.as_deref()?)
        } else {
            return None;
        };
        let i = s.get(id)?.modules.iter().position(|m| m.name == name)?;
        Some((id, i))
    }

    pub fn enter(&mut self, scope: Option<Id>, s: &Station) {
        self.cancel();
        self.from_project = false;
        self.design_row = None;
        self.panel.playtest = None;
        self.panel.tab = jobs::Tab::Brief;
        self.panel.route = None;
        self.panel.module = None;
        self.panel.error = None;
        self.panel.pending = None;
        self.panel.reader = None;
        self.panel.teams = None;
        self.row = 0;
        self.scope = scope.filter(|&id| s.role(id).is_some());
        self.revision = s.revision;
    }
    fn cancel(&mut self) {
        self.voice = None;
        self.phase = Phase::Idle;
        self.seconds = 0.;
        self.draft = None;
        self.selection = None;
        self.undo = None;
        self.error = None;
        self.rule_menu = None;
    }
    pub fn scope_name<'a>(&self, s: &'a Station) -> &'a str {
        if let Some(m) = self.selected_module(s) {
            return &m.name;
        }
        self.scope
            .and_then(|id| s.get(id))
            .map_or("Whole project", |n| &n.name)
    }
    pub fn title(&self, s: &Station) -> String {
        if let Some(job) = self.panel.focus(self.row) {
            if let Some(link) = job.route.filter(|l| s.links.contains(l)) {
                return s.route_name(link);
            }
            return job
                .module
                .clone()
                .or_else(|| s.get(job.subject?).map(|n| n.name.clone()))
                .unwrap_or_else(|| s.name.clone());
        }
        if self.panel.tab == jobs::Tab::Docker {
            return s.name.clone();
        }
        self.panel
            .route
            .map_or_else(|| self.scope_name(s).to_owned(), |link| s.route_name(link))
    }
    pub fn notes<'a>(&self, s: &'a Station) -> &'a [String] {
        if let Some(link) = self.panel.route {
            return s.route_notes(link);
        }
        if let Some(m) = self.selected_module(s) {
            return &m.requirements;
        }
        match self.scope {
            Some(id) => s.get(id).map(|n| n.notes.as_slice()),
            None => s.project.as_ref().map(|p| p.requirements.as_slice()),
        }
        .unwrap_or_default()
    }
    pub fn fields(&self, s: &Station) -> Vec<Field> {
        let mut fields = vec![Field::Requirement];
        if self.panel.module.is_none() && self.panel.route.is_none() {
            fields.push(Field::Name);
            if let Some(id) = self.scope {
                fields.push(Field::Module);
                fields.extend(
                    s.touching(id)
                        .copied()
                        .filter(|l| s.role(l.from).is_some() && s.role(l.to).is_some())
                        .map(Field::Route),
                );
                if let Some(n) = s.get(id) {
                    fields.extend((0..n.modules.len()).map(Field::Installed));
                }
            } else {
                fields.extend(
                    s.structures
                        .iter()
                        .filter(|n| s.role(n.id).is_some())
                        .map(|n| Field::Service(n.id)),
                );
            }
        }
        fields.extend((0..self.notes(s).len()).rev().map(Field::Note));
        fields
    }
    pub fn installed<'a>(&self, s: &'a Station, index: usize) -> Option<&'a Module> {
        s.get(self.scope?)?.modules.get(index)
    }
    fn open_part(&mut self, field: Field, s: &Station, view: &mut Flight) {
        match field {
            Field::Service(id) if s.role(id).is_some() => {
                self.enter(Some(id), s);
                self.from_project = true;
                view.focus(s, id);
            }
            Field::Installed(i) if let Some(m) = self.installed(s, i) => {
                self.panel.module = Some(m.name.clone());
                self.panel.route = None;
            }
            Field::Route(link) if s.links.contains(&link) => {
                self.panel.route = Some(link);
                self.panel.module = None;
            }
            _ => return,
        }
        self.row = 0;
        self.panel.error = None;
    }

    /// Back retraces an explicit selection and restores the highlighted row.
    /// Shoulder buttons still let the player jump directly between services.
    fn parent(&mut self, s: &Station, view: &mut Flight) -> bool {
        let field = if let Some(link) = self.panel.route.take() {
            Field::Route(link)
        } else if let Some(name) = self.panel.module.take() {
            let i = self
                .scope
                .and_then(|id| s.get(id))
                .and_then(|n| n.modules.iter().position(|m| m.name == name));
            i.map_or(Field::Module, Field::Installed)
        } else if self.from_project
            && let Some(id) = self.scope
        {
            self.enter(None, s);
            view.home();
            Field::Service(id)
        } else {
            return false;
        };
        self.row = self
            .fields(s)
            .iter()
            .position(|f| *f == field)
            .unwrap_or_default();
        true
    }

    /// One shortcut uses the same editable confirmation and permissions as
    /// the full Codex menu. An individual rule can be the focus of this run.
    fn implement(&mut self, field: Field, s: &Station, view: &mut Flight) {
        use station::work::Task;
        self.open_part(field, s, view);
        let focus = if let Field::Note(i) = field {
            self.spec = station::project::Specification::read(s);
            self.spec.locate(&self.rule_scope()).and_then(|at| {
                let page = &self.spec.sections[at];
                (i < page.rules.len()).then_some(page.first + i)
            })
        } else {
            None
        };
        self.design_row = Some(self.row);
        self.panel.tab = jobs::Tab::Codex;
        self.panel.error = None;
        self.row = self
            .panel
            .tasks()
            .iter()
            .position(|&t| t == Task::Implement)
            .unwrap();
        self.panel.select(self.row, s.revision, self.scope);
        if let Some(request) = &mut self.panel.pending {
            request.rule_index = focus;
        } else {
            self.design_row = None;
        }
    }

    fn cancel_assignment(&mut self, s: &Station) {
        self.panel.pending = None;
        self.panel.error = None;
        if let Some(row) = self.design_row.take() {
            self.panel.tab = jobs::Tab::Brief;
            self.row = row.min(self.fields(s).len() - 1);
        }
    }
    pub fn equipment(&self, s: &Station) -> Equipment {
        let index = self
            .scope
            .and_then(|id| s.get(id))
            .map_or(0, |n| n.modules.len());
        Equipment::ALL[index % Equipment::ALL.len()]
    }
    fn rule_scope(&self) -> RuleScope {
        if let Some(link) = self.panel.route {
            RuleScope::Route(link)
        } else if let Some(id) = self.scope {
            self.panel
                .module
                .as_ref()
                .map_or(RuleScope::Service(id), |name| {
                    RuleScope::Module(id, name.clone())
                })
        } else {
            RuleScope::Project
        }
    }
    fn edit_rule(&mut self, s: &Station, index: usize) {
        self.cancel();
        if let Some(rule) = self.notes(s).get(index) {
            self.voice = Some(Field::Note(index));
            self.draft = Some(rule.clone());
        }
    }
    fn edit(&self, s: &Station) -> Option<Edit> {
        let text = self.draft.clone()?;
        Some(match self.voice? {
            Field::Name => match self.scope {
                Some(id) => Edit::Rename(id, text),
                None => Edit::ProjectName(text),
            },
            Field::Requirement if let Some(route) = self.panel.route => {
                Edit::RouteNote(route, text)
            }
            Field::Requirement => match self.panel.module.as_ref() {
                Some(name) => Edit::ModuleNote(self.scope?, name.clone(), text),
                None => Edit::Requirement(self.scope, text),
            },
            Field::Module => Edit::AddModule(
                self.scope?,
                Module {
                    name: text,
                    requirements: vec![],
                    equipment: self.equipment(s),
                },
            ),
            Field::Note(index) => Edit::Revise(self.rule_scope(), index, text),
            Field::Instruction | Field::Route(_) | Field::Service(_) | Field::Installed(_) => {
                return None;
            }
        })
    }
    fn record(&mut self, field: Field, mic: &mut Microphone) {
        self.cancel();
        self.voice = Some(field);
        self.error = mic.open().err();
        self.phase = mic.phase;
    }
    fn attach_instruction(&mut self) -> bool {
        if self.voice == Some(Field::Instruction)
            && let Some(request) = &mut self.panel.pending
            && request.job.task.agent()
            && let Some(note) = self.draft.take()
        {
            request.instruction = Some(note);
            self.cancel();
            return true;
        }
        false
    }
    fn back_from_correction(&mut self, mic: &mut Microphone) -> bool {
        let Some(sel) = self.selection.as_mut() else {
            return false;
        };
        mic.cancel();
        self.phase = Phase::Idle;
        self.error = None;
        if self.draft.is_none() {
            self.draft = Some(sel.text().to_owned());
            sel.spelling = false;
        } else {
            self.selection = None;
        }
        true
    }
    fn revise(&mut self, p: &Pad, mic: &mut Microphone) -> bool {
        let Some(text) = self.draft.as_deref() else {
            return false;
        };
        if let Some(sel) = &mut self.selection {
            if p.cycle != 0 {
                sel.jump(p.cycle);
            } else {
                sel.step(p.x, p.y);
            }
            if p.cross || p.triangle {
                sel.spelling = p.triangle;
                self.draft = None;
                self.error = mic.open().err();
                self.phase = mic.phase;
                self.seconds = 0.;
            } else if p.square
                && let Some(text) = sel.revised(None)
            {
                self.undo = self.draft.replace(text);
                self.selection = None;
            }
            return true;
        }
        if p.x != 0 {
            self.selection = Selection::start(text, p.x);
            return true;
        }
        if p.triangle && self.undo.is_some() {
            self.draft = self.undo.take();
            return true;
        }
        false
    }
    fn speak(&mut self, p: &Pad, s: &Station, dt: f32, mic: &mut Microphone, sync: &mut SyncState) {
        let Some(field) = self.voice else {
            return;
        };
        if self.revise(p, mic) {
            return;
        }
        if p.square {
            if self.selection.is_none() {
                self.record(field, mic);
            }
        } else if p.cross {
            if self.attach_instruction() {
                return;
            }
            if let Field::Note(i) = field
                && let Some(text) = &self.draft
                && self
                    .notes(s)
                    .get(i)
                    .is_some_and(|original| original == text.trim())
            {
                self.cancel();
                return;
            }
            if let Some(edit) = self.edit(s) {
                if sync.submit(s, edit) {
                    self.cancel();
                }
                return;
            }
            if mic.phase == Phase::Live {
                self.error = mic.finish().err();
            } else if self.error.is_some() {
                self.error = mic.open().err();
            }
        }
        if let Some(result) = mic.tick(dt) {
            match result {
                Ok(text) => {
                    if let Some(sel) = &self.selection {
                        match sel.replace(&text) {
                            Ok(revised) => {
                                self.draft = Some(field.normalize(&revised));
                                self.undo = self.selection.take().map(Selection::original);
                            }
                            Err(why) => self.error = Some(why),
                        }
                    } else {
                        self.draft = Some(field.normalize(&text));
                    }
                }
                Err(e) => self.error = Some(e),
            }
        }
        self.phase = mic.phase;
        self.seconds = mic.elapsed;
    }
    fn selected_module<'a>(&self, s: &'a Station) -> Option<&'a Module> {
        let label = self.panel.module.as_ref()?;
        s.get(self.scope?)?
            .modules
            .iter()
            .find(|m| m.name == *label)
    }
    pub fn modules<'a>(&self, s: &'a Station) -> Vec<&'a str> {
        let Some(n) = self.scope.and_then(|id| s.get(id)) else {
            return vec![];
        };
        n.modules.iter().map(|m| m.name.as_str()).collect()
    }
    pub fn can_split_modules(&self, s: &Station) -> bool {
        self.scope.and_then(|id| s.get(id)).is_some_and(|n| {
            n.modules
                .iter()
                .any(|m| s.module_directory(n.id, &m.name).is_some())
        })
    }
    fn next_module(&mut self, s: &Station) {
        self.panel.route = None;
        let modules = self.modules(s);
        let next = modules
            .iter()
            .position(|m| Some(*m) == self.panel.module.as_deref())
            .map_or(0, |i| i + 1);
        self.panel.module = modules.get(next).map(|m| m.to_string());
        self.panel.error = None;
        self.row = 0;
    }
    fn cycle(&mut self, s: &Station, f: &mut Flight, step: i32) {
        self.from_project = false;
        self.panel.module = None;
        self.panel.route = None;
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
    pub fn can_retarget(&self, s: &Station) -> bool {
        use station::work::Task;
        !s.structures.is_empty()
            && !self.panel.busy
            && self.panel.pending.as_ref().is_some_and(|r| {
                !r.revise
                    && matches!(r.job.task, Task::Implement | Task::Repair)
                    && r.job.revision == s.revision
                    && r.job.subject == self.scope
                    && r.job.route.is_none()
                    && r.job.module.is_none()
            })
    }
    fn retarget(&mut self, s: &Station, f: &mut Flight, step: i32) -> bool {
        if !self.can_retarget(s) {
            return false;
        }
        let action = self.row;
        self.cycle(s, f, step);
        self.row = action;
        self.panel.pending.as_mut().unwrap().job.subject = self.scope;
        self.panel.error = None;
        true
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
        if desk.panel.pending.is_none() {
            desk.design_row = None;
        }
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
            if desk.panel.route.is_some_and(|l| !s.links.contains(&l)) {
                desk.panel.route = None;
                desk.panel.pending = None;
                desk.cancel();
                mic.cancel();
                sync.show("Connection changed. Select a service again.");
                return;
            }
            if let Some(name) = desk.panel.module.as_deref()
                && !desk.modules(s).contains(&name)
            {
                desk.panel.module = None;
                desk.panel.pending = None;
                desk.cancel();
                mic.cancel();
                sync.show("Module changed. Check the selected scope.");
                return;
            }
            if desk.panel.tab == jobs::Tab::Spec {
                desk.read_spec(s);
            }
            if desk.rule_menu.is_some() || desk.voice.is_some() {
                desk.panel.pending = None;
                desk.cancel();
                mic.cancel();
                sync.show("Station changed. Select the field again.");
                return;
            }
        }
        if desk.panel.teams.is_some() {
            self.jobs.select_teams(desk, s, p);
            return;
        }
        if desk.panel.reader.is_some() {
            self.jobs.read(desk, s, p, dt);
            return;
        }
        if desk.panel.tab == jobs::Tab::Spec {
            if desk.panel.playtest.is_some() {
                if !self.jobs.playtest_input(desk, s, p, sync) {
                    desk.browse(s, p, &mut self.view, mic, dt);
                }
                return;
            }
            if p.connected && p.check {
                self.jobs.start_playtest(desk, s.revision, sync);
                return;
            }
        }
        if !p.connected || p.circle || p.options {
            if p.connected && p.circle && desk.back_from_correction(mic) {
                return;
            }
            if desk.voice.is_some() {
                if !p.connected {
                    desk.panel.pending = None;
                }
                desk.cancel();
                mic.cancel();
                return;
            }
            if desk.panel.pending.is_some() {
                desk.cancel_assignment(s);
                return;
            }
            if desk.panel.tab == jobs::Tab::Spec && p.circle {
                desk.show_in_design(s);
                return;
            }
            if desk.rule_menu.is_some() {
                desk.cancel();
                mic.cancel();
            } else if p.options
                || (p.circle
                    && (desk.panel.tab != jobs::Tab::Brief || !desk.parent(s, &mut self.view)))
            {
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
        if let Some(index) = desk.rule_menu {
            if p.cross {
                desk.edit_rule(s, index);
                return;
            }
            let edit = match (&desk.panel.module, desk.scope) {
                _ if let Some(route) = desk.panel.route => Edit::ForgetRouteNote(route, index),
                (Some(name), Some(id)) => Edit::ForgetModuleNote(id, name.clone(), index),
                _ => Edit::Forget(desk.scope, index),
            };
            if p.square && sync.submit(s, edit) {
                desk.cancel();
            }
            return;
        }
        if desk.panel.pending.is_some() || desk.panel.busy {
            if p.cycle != 0 && desk.retarget(s, &mut self.view, p.cycle) {
                return;
            }
            if p.square
                && desk
                    .panel
                    .pending
                    .as_ref()
                    .is_some_and(|r| r.job.task.agent() && r.job.revision == s.revision)
            {
                desk.record(Field::Instruction, mic);
                return;
            }
            self.jobs.action(desk, s, p);
            return;
        }
        if p.triangle {
            desk.panel.tab = jobs::Tab::Runs;
            desk.row = 0;
            desk.panel.error = None;
            return;
        }
        if p.center && matches!(desk.panel.tab, jobs::Tab::Brief | jobs::Tab::Codex) {
            if desk.modules(s).is_empty() {
                sync.show("Choose a service with named modules");
            } else {
                desk.next_module(s);
            }
            return;
        }
        if p.x != 0 {
            let next = desk.panel.tab.step(p.x);
            desk.panel.error = None;
            if next == jobs::Tab::Spec {
                desk.read_spec(s);
            } else if desk.panel.tab == jobs::Tab::Spec && next == jobs::Tab::Brief {
                desk.show_in_design(s);
            } else {
                desk.panel.tab = next;
                desk.row = 0;
            }
            return;
        }
        if desk.panel.tab == jobs::Tab::Spec {
            desk.browse(s, p, &mut self.view, mic, dt);
            return;
        }
        if p.cycle != 0 {
            desk.cycle(s, &mut self.view, p.cycle);
            return;
        }
        if p.right != Vec2::ZERO {
            self.view.orbit(p.right, dt);
        }
        if p.square
            && desk.panel.tab == jobs::Tab::Codex
            && desk.panel.module.is_none()
            && desk.panel.route.is_none()
        {
            desk.panel.error = None;
            desk.panel.teams = jobs::teams::Teams::open(desk, s);
            if desk.panel.teams.is_none() {
                sync.show("Choose a code service with modules and an available model");
            }
            return;
        }
        if desk.panel.tab != jobs::Tab::Brief {
            self.jobs.action(desk, s, p);
            return;
        }
        let fields = desk.fields(s);
        desk.move_row(p, fields.len());
        if p.detail {
            desk.implement(fields[desk.row], s, &mut self.view);
        } else if p.square {
            desk.open_part(fields[desk.row], s, &mut self.view);
            desk.row = 0;
            desk.record(Field::Requirement, mic);
        } else if p.cross {
            match fields[desk.row] {
                part @ (Field::Route(_) | Field::Service(_) | Field::Installed(_)) => {
                    desk.open_part(part, s, &mut self.view)
                }
                Field::Note(i) => desk.rule_menu = Some(i),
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
    fn a_saved_rule_opens_for_word_correction_without_recording_or_deleting_it() {
        let mut s = Station::workspace();
        for edit in [Edit::Dock(Role::Api), Edit::Dock(Role::Web)] {
            s.apply(station::Command {
                revision: s.revision,
                edit,
            })
            .unwrap();
        }
        let route = s.links[0];
        s.apply(station::Command {
            revision: s.revision,
            edit: Edit::RouteNote(route, "Send the draft".into()),
        })
        .unwrap();
        let mut d = Desk::default();
        d.enter(Some(route.from), &s);
        d.panel.route = Some(route);
        d.rule_menu = Some(0);
        d.edit_rule(&s, 0);
        assert_eq!(d.draft.as_deref(), Some("Send the draft"));
        assert!(d.rule_menu.is_none());
        d.draft = Some("Send the selection".into());
        assert_eq!(
            d.edit(&s),
            Some(Edit::Revise(
                RuleScope::Route(route),
                0,
                "Send the selection".into()
            ))
        );
        d.cancel();
        assert_eq!(d.notes(&s), ["Send the draft"]);
        assert!(d.edit(&s).is_none());
        d.panel.route = None;
        assert_eq!(d.rule_scope(), RuleScope::Service(route.from));
        d.panel.module = Some("Inbox".into());
        assert_eq!(
            d.rule_scope(),
            RuleScope::Module(route.from, "Inbox".into())
        );
        d.enter(None, &s);
        assert_eq!(d.rule_scope(), RuleScope::Project);
    }

    #[test]
    fn the_design_shortcut_prepares_the_highlighted_scope_or_rule_without_dispatching() {
        use station::work::{Model, Task};
        let mut s = Station::workspace();
        for edit in [
            Edit::Dock(Role::Web),
            Edit::Dock(Role::Api),
            Edit::Requirement(Some(1), "Save drafts".into()),
        ] {
            s.apply(station::Command {
                revision: s.revision,
                edit,
            })
            .unwrap();
        }
        let mut view = Flight::default();
        let mut d = Desk::default();
        d.enter(None, &s);
        d.panel.board.models.push(Model {
            id: "demo".into(),
            efforts: vec!["medium".into()],
        });
        d.panel.model = "demo".into();
        d.panel.effort = "medium".into();
        d.implement(Field::Service(1), &s, &mut view);
        let prepared = d.panel.pending.as_ref().unwrap();
        assert_eq!(prepared.job.subject, Some(1));
        assert_eq!(prepared.job.task, Task::Implement);
        d.cancel_assignment(&s);
        assert_eq!(d.panel.tab, jobs::Tab::Brief);
        d.row = d.fields(&s).len() - 1;
        d.implement(Field::Note(0), &s, &mut view);
        assert_eq!(
            d.spec
                .rule(d.panel.pending.as_ref().unwrap().rule_index.unwrap())
                .unwrap()
                .1,
            "Save drafts"
        );
        d.cancel_assignment(&s);
        assert_eq!(d.fields(&s)[d.row], Field::Note(0));
        d.implement(Field::Route(s.links[0]), &s, &mut view);
        let pending = d.panel.pending.as_ref().unwrap();
        assert_eq!(pending.job.route, Some(s.links[0]));
        assert!(pending.instruction.is_none() && !d.panel.busy);
    }

    #[test]
    fn moving_through_the_outline_restores_each_level_and_its_camera_target() {
        let mut s = Station::workspace();
        for edit in [
            Edit::Dock(Role::Web),
            Edit::Dock(Role::Api),
            Edit::AddModule(
                1,
                Module {
                    name: "Search".into(),
                    equipment: Equipment::Dish,
                    requirements: vec![],
                },
            ),
        ] {
            s.apply(station::Command {
                revision: s.revision,
                edit,
            })
            .unwrap();
        }
        let mut view = Flight::default();
        let mut desk = Desk::default();
        desk.enter(None, &s);
        assert!(desk.fields(&s).contains(&Field::Service(1)));
        desk.open_part(Field::Service(1), &s, &mut view);
        assert_eq!(view.selected, Some(1));
        assert!(desk.fields(&s).contains(&Field::Installed(0)));
        desk.row = desk
            .fields(&s)
            .iter()
            .position(|f| *f == Field::Installed(0))
            .unwrap();
        assert_eq!(desk.bay(&s), Some((1, 0)));
        for field in [Field::Installed(0), Field::Route(s.links[0])] {
            desk.open_part(field, &s, &mut view);
            assert_eq!(
                desk.bay(&s),
                matches!(field, Field::Installed(_)).then_some((1, 0))
            );
            assert_eq!(desk.fields(&s), [Field::Requirement]);
            assert!(desk.parent(&s, &mut view));
            assert_eq!(desk.fields(&s)[desk.row], field);
        }
        assert!(desk.parent(&s, &mut view));
        assert_eq!(desk.fields(&s)[desk.row], Field::Service(1));
        assert!(view.overview);
        assert!(!desk.parent(&s, &mut view));
    }

    #[test]
    fn either_end_can_record_and_read_a_shared_connection_requirement() {
        let mut s = Station::workspace();
        for role in [Role::Web, Role::Api] {
            s.apply(station::Command {
                revision: s.revision,
                edit: Edit::Dock(role),
            })
            .unwrap();
        }
        let link = s.links[0];
        let mut d = Desk::default();
        d.enter(Some(link.from), &s);
        assert!(d.fields(&s).contains(&Field::Route(link)));
        d.panel.route = Some(link);
        assert_eq!(d.fields(&s), [Field::Requirement]);
        d.voice = Some(Field::Requirement);
        d.draft = Some("Share only selected text".into());
        s.apply(station::Command {
            revision: s.revision,
            edit: d.edit(&s).unwrap(),
        })
        .unwrap();
        d.enter(Some(link.to), &s);
        assert!(d.notes(&s).is_empty());
        d.panel.route = Some(link);
        assert_eq!(d.notes(&s), ["Share only selected text"]);
        assert_eq!(d.title(&s), "Web → API");
        d.cycle(&s, &mut Flight::default(), 1);
        assert!(d.panel.route.is_none() && d.notes(&s).is_empty());
    }
    #[test]
    fn data_modules_are_browsable_and_keep_their_own_rules_without_splitting_writers() {
        let mut s = Station::workspace();
        for edit in [
            Edit::Dock(Role::Postgres),
            Edit::AddModule(
                1,
                Module {
                    name: "Albums".into(),
                    requirements: vec![],
                    equipment: Equipment::Dish,
                },
            ),
            Edit::ModuleNote(1, "Albums".into(), "Each album belongs to a project".into()),
        ] {
            s.apply(station::Command {
                revision: s.revision,
                edit,
            })
            .unwrap();
        }
        let mut d = Desk::default();
        d.enter(Some(1), &s);
        assert!(d.fields(&s).contains(&Field::Installed(0)));
        assert!(!d.can_split_modules(&s));
        d.next_module(&s);
        assert_eq!(d.notes(&s), ["Each album belongs to a project"]);
        d.read_spec(&s);
        assert_eq!(d.show_in_design(&s), Field::Note(0));
        assert_eq!(d.scope_name(&s), "Albums");
        assert_eq!(d.bay(&s), Some((1, 0)));
    }
    #[test]
    fn cycling_modules_targets_both_voice_and_code_without_leaking_to_the_next_service() {
        let mut s = Station::workspace();
        for edit in [
            Edit::Dock(Role::Web),
            Edit::Dock(Role::Api),
            Edit::AddModule(
                1,
                Module {
                    name: "Schedule".into(),
                    requirements: vec![],
                    equipment: Equipment::Dish,
                },
            ),
        ] {
            s.apply(station::Command {
                revision: s.revision,
                edit,
            })
            .unwrap();
        }
        let mut d = Desk::default();
        d.enter(Some(1), &s);
        d.next_module(&s);
        assert_eq!(d.scope_name(&s), "Schedule");
        assert_eq!(d.fields(&s), [Field::Requirement]);
        d.voice = Some(Field::Requirement);
        d.draft = Some("Show today".into());
        assert!(matches!(d.edit(&s),Some(Edit::ModuleNote(1,m,_)) if m=="Schedule"));
        d.cycle(&s, &mut Flight::default(), 1);
        assert_eq!(d.scope, Some(2));
        assert!(d.panel.module.is_none());
    }
    #[test]
    fn narrowing_a_follow_up_preserves_the_report_and_voice_and_cannot_widen_a_module() {
        use station::work::{Job, Launch, Task};
        let mut s = Station::workspace();
        s.apply(station::Command {
            revision: s.revision,
            edit: Edit::Dock(Role::Web),
        })
        .unwrap();
        let mut d = Desk::default();
        d.enter(None, &s);
        d.row = 3;
        d.panel.pending = Some(Launch {
            revise: false,
            job: Job {
                revision: s.revision,
                task: Task::Repair,
                subject: None,
                route: None,
                module: None,
                model: "test".into(),
                effort: "medium".into(),
            },
            report_from: Some("failure".into()),
            rule_index: None,
            instruction: Some("Keep the old palette".into()),
        });
        let mut f = Flight::default();
        d.retarget(&s, &mut f, 1);
        let r = d.panel.pending.as_ref().unwrap();
        assert_eq!((d.scope, d.row, r.job.subject), (Some(1), 3, Some(1)));
        assert_eq!(r.report_from.as_deref(), Some("failure"));
        assert_eq!(r.instruction.as_deref(), Some("Keep the old palette"));
        d.panel.pending.as_mut().unwrap().job.module = Some("Gallery".into());
        d.retarget(&s, &mut f, 1);
        assert_eq!(d.scope, Some(1));
        let job = &mut d.panel.pending.as_mut().unwrap().job;
        job.module = None;
        job.revision -= 1;
        assert!(!d.can_retarget(&s));
    }
    #[test]
    fn accepting_a_run_instruction_keeps_the_confirmation_open_without_changing_the_brief() {
        use station::work::{Job, Launch, Task};
        let s = Station::workspace();
        let mut d = Desk::default();
        d.panel.pending = Some(Launch {
            revise: false,
            report_from: None,
            job: Job {
                revision: s.revision,
                subject: None,
                route: None,
                module: None,
                task: Task::Review,
                model: "test".into(),
                effort: "medium".into(),
            },
            rule_index: None,
            instruction: None,
        });
        d.voice = Some(Field::Instruction);
        assert!(!d.attach_instruction());
        d.draft = Some("Check the zoom controls".into());
        assert!(d.edit(&s).is_none());
        assert!(d.attach_instruction());
        assert_eq!(
            d.panel.pending.as_ref().unwrap().instruction.as_deref(),
            Some("Check the zoom controls")
        );
        assert!(d.voice.is_none() && d.draft.is_none());
        d.enter(None, &s);
        assert!(d.panel.pending.is_none() && d.notes(&s).is_empty());
    }
    #[test]
    fn jump_words_and_cancel_a_bad_replacement_without_losing_the_phrase() {
        let text = "When I press the and new button keep the draft here.";
        let mut d = Desk {
            draft: Some(text.into()),
            ..default()
        };
        let mut mic = Microphone::default();
        let move_by = |d: &mut Desk, mic: &mut Microphone, x, y, cycle| {
            assert!(d.revise(
                &Pad {
                    x,
                    y,
                    cycle,
                    ..default()
                },
                mic
            ));
        };
        move_by(&mut d, &mut mic, -1, 0, 0);
        move_by(&mut d, &mut mic, 0, 0, -1);
        move_by(&mut d, &mut mic, -1, 0, 0);
        move_by(&mut d, &mut mic, 0, 1, 0);
        assert_eq!(d.selection.as_ref().unwrap().parts().1, "and new");
        d.draft = None;
        d.error = Some("Try again".into());
        d.selection.as_mut().unwrap().spelling = true;
        assert!(d.back_from_correction(&mut mic));
        assert_eq!(d.draft.as_deref(), Some(text));
        let selection = d.selection.as_ref().unwrap();
        assert_eq!(selection.parts().1, "and new");
        assert!(!selection.spelling && d.error.is_none());
        move_by(&mut d, &mut mic, 0, 0, -1);
        assert_eq!(d.selection.as_ref().unwrap().parts().1, "When");
        assert!(d.back_from_correction(&mut mic));
        assert!(d.selection.is_none());
        assert!(!d.back_from_correction(&mut mic));
    }
    #[test]
    fn deleting_a_misheard_word_and_undoing_stays_in_review() {
        let mut d = Desk {
            voice: Some(Field::Requirement),
            draft: Some("Keep every every file".into()),
            ..Default::default()
        };
        let mut mic = Microphone::default();
        for x in [-1, -1] {
            assert!(d.revise(&Pad { x, ..default() }, &mut mic));
        }
        assert!(d.revise(
            &Pad {
                square: true,
                ..default()
            },
            &mut mic
        ));
        assert_eq!(d.draft.as_deref(), Some("Keep every file"));
        assert!(d.revise(
            &Pad {
                triangle: true,
                ..default()
            },
            &mut mic
        ));
        assert_eq!(d.draft.as_deref(), Some("Keep every every file"));
        assert!(d.undo.is_none() && d.selection.is_none());
    }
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
