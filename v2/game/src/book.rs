use station::{
    Diagram, Id, Library, Link, Node, Project,
    fleet::{Brief, Run},
    interchange,
};
use std::collections::{HashMap, VecDeque};

#[derive(Clone)]
pub struct Snapshot {
    projects: Vec<Project>,
    cursor: (usize, usize),
    selection: Vec<Id>,
}

pub struct Book {
    pub data: Library,
    cursor: (usize, usize),
    pub selection: Vec<Id>,
    past: VecDeque<Snapshot>,
    future: Vec<Snapshot>,
    clipboard: Option<Diagram>,
    pub serial: u64,
    pub protected: Vec<Brief>,
}

impl Book {
    pub fn new(data: Library) -> Self {
        Self {
            data,
            cursor: (0, 0),
            selection: vec![],
            past: VecDeque::new(),
            future: vec![],
            clipboard: None,
            serial: 0,
            protected: vec![],
        }
    }
    pub fn project(&self) -> &Project {
        &self.data.projects[self.cursor.0]
    }
    pub fn project_mut(&mut self) -> &mut Project {
        &mut self.data.projects[self.cursor.0]
    }
    pub fn page(&self) -> &Diagram {
        &self.project().diagrams[self.cursor.1]
    }
    pub fn page_mut(&mut self) -> &mut Diagram {
        let (p, d) = self.cursor;
        &mut self.data.projects[p].diagrams[d]
    }
    pub fn single(&self) -> Option<Id> {
        if let [id] = self.selection.as_slice() {
            Some(*id)
        } else {
            None
        }
    }
    pub fn set_active(&mut self, runs: &[Run]) {
        self.protected = runs
            .iter()
            .filter(|r| r.phase.active())
            .map(|r| r.brief.clone())
            .collect()
    }
    pub fn select(&mut self, id: Id, toggle: bool) {
        if !toggle {
            self.selection = vec![id]
        } else if self.selection.contains(&id) {
            self.selection.retain(|i| *i != id)
        } else {
            self.selection.push(id)
        }
    }
    pub fn open(&mut self, id: Id) -> bool {
        for (p, project) in self.data.projects.iter().enumerate() {
            if let Some(d) = project.diagrams.iter().position(|page| page.id == id) {
                self.cursor = (p, d);
                self.selection.clear();
                return true;
            }
        }
        false
    }
    pub fn adjacent(&mut self, delta: i32) {
        let count = self.project().diagrams.len() as i32;
        self.cursor.1 = (self.cursor.1 as i32 + delta).rem_euclid(count) as usize;
        self.selection.clear();
    }
    pub fn replace(&mut self, lib: Library) {
        self.install(lib);
        self.past.clear();
        self.future.clear();
    }
    fn install(&mut self, lib: Library) {
        let id = self.page().id;
        let selected = std::mem::take(&mut self.selection);
        self.data = lib;
        if self.open(id) {
            self.selection = selected;
            self.clean()
        } else {
            self.cursor = (0, 0);
        }
    }
    /// Snapshots cover the entire library. Keep only contiguous undo and redo
    /// steps that can carry the host's changes forward without overwriting them.
    pub(crate) fn rebase(&mut self, merge: impl Fn(&[Project]) -> Option<Library>) -> bool {
        let Some(next) = merge(&self.data.projects) else {
            return false;
        };
        if self.protected.iter().any(|brief| !brief.protected(&next)) {
            return false;
        }
        let remap = |state: &mut Snapshot| {
            let Some(next) = merge(&state.projects) else {
                return false;
            };
            let page = state.projects[state.cursor.0].diagrams[state.cursor.1].id;
            let mut book = Self::new(next);
            if book.open(page) {
                book.selection = std::mem::take(&mut state.selection);
                book.clean();
            }
            state.projects = book.data.projects;
            state.cursor = book.cursor;
            state.selection = book.selection;
            true
        };
        if let Some(index) = self.past.iter_mut().rposition(|s| !remap(s)) {
            self.past.drain(..=index);
        }
        if let Some(index) = self.future.iter_mut().rposition(|s| !remap(s)) {
            self.future.drain(..=index);
        }
        self.install(next);
        true
    }
    fn clean(&mut self) {
        let (p, d) = self.cursor;
        let page = &self.data.projects[p].diagrams[d];
        let ids: std::collections::HashSet<_> = page.ids().collect();
        self.selection.retain(|id| ids.contains(id));
    }
    pub fn before(&self) -> Snapshot {
        Snapshot {
            projects: self.data.projects.clone(),
            cursor: self.cursor,
            selection: self.selection.clone(),
        }
    }
    pub fn restore(&mut self, old: Snapshot) {
        self.data.projects = old.projects;
        self.cursor = old.cursor;
        self.selection = old.selection;
    }
    fn guard(&self) -> Result<(), String> {
        self.data.validate()?;
        if self
            .protected
            .iter()
            .any(|brief| !brief.protected(&self.data))
        {
            return Err("Cancel the active assignment in Fleet before changing its scope.".into());
        }
        Ok(())
    }
    /// A gesture, text session, voice command or paste is one undo step.
    pub fn commit(&mut self, before: Snapshot) -> Result<(), String> {
        self.record(before, false)
    }

    fn record(&mut self, before: Snapshot, continuation: bool) -> Result<(), String> {
        if self.data.projects == before.projects {
            return Ok(());
        }
        if let Err(e) = self.guard() {
            self.restore(before);
            return Err(e);
        }
        self.clean();
        if !continuation || self.past.is_empty() {
            if self.past.len() == 80 {
                self.past.pop_front();
            }
            self.past.push_back(before);
        }
        self.future.clear();
        self.serial += 1;
        Ok(())
    }
    pub fn edit(&mut self, f: impl FnOnce(&mut Self)) -> Result<(), String> {
        let snapshot = self.before();
        f(self);
        self.commit(snapshot)
    }
    /// Continue a field edit only if no other action intervened. Each change
    /// still validates locks, has a fresh serial and can be autosaved.
    pub fn edit_field(
        &mut self,
        previous: Option<u64>,
        f: impl FnOnce(&mut Self),
    ) -> Result<(), String> {
        let snapshot = self.before();
        let continuation = previous == Some(self.serial) && self.future.is_empty();
        f(self);
        self.record(snapshot, continuation)
    }
    pub fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }
    pub fn undo(&mut self, redo: bool) -> Result<(), String> {
        let Some(target) = (if redo {
            self.future.pop()
        } else {
            self.past.pop_back()
        }) else {
            return Ok(());
        };
        let old = self.before();
        self.restore(target);
        if let Err(e) = self.guard() {
            let failed = self.before();
            self.restore(old);
            if redo {
                self.future.push(failed)
            } else {
                self.past.push_back(failed)
            }
            return Err(e);
        }
        if redo {
            self.past.push_back(old)
        } else {
            self.future.push(old)
        }
        self.serial += 1;
        Ok(())
    }
    pub fn add_project(&mut self, p: Project) -> Result<(), String> {
        if p.diagrams.is_empty() {
            return Err("A master diagram is required.".into());
        }
        self.edit(|b| {
            b.cursor = (b.data.projects.len(), 0);
            b.data.projects.push(p);
            b.selection.clear()
        })
    }
    pub fn add_page(&mut self, page: Diagram, detail: Option<Id>) -> Result<(), String> {
        if detail.is_some_and(|id| self.page().locked(id)) {
            return Err("Unlock the source node first.".into());
        }
        self.edit(|b| {
            if let Some(n) = b.page_mut().nodes.iter_mut().find(|n| Some(n.id) == detail) {
                n.detail = Some(page.id)
            }
            b.cursor.1 = b.project().diagrams.len();
            b.project_mut().diagrams.push(page);
            b.selection.clear();
        })
    }
    pub fn remove_page(&mut self, project: bool) -> Result<(), String> {
        if project {
            if self.data.projects.len() == 1 {
                return Err("Keep one project.".into());
            }
            if self.project().diagrams.iter().any(has_locks) {
                return Err("Unlock project diagrams before deleting.".into());
            }
            return self.edit(|b| {
                b.data.projects.remove(b.cursor.0);
                b.cursor = (0, 0);
                b.selection.clear()
            });
        }
        if self.project().diagrams.len() == 1 {
            return Err("Keep one diagram in the project.".into());
        }
        if has_locks(self.page()) {
            return Err("Unlock the diagram and its items before deleting.".into());
        }
        let id = self.page().id;
        if self.project().diagrams.iter().any(|d| {
            d.nodes
                .iter()
                .any(|n| n.detail == Some(id) && d.locked(n.id))
        }) {
            return Err("A locked node links to this diagram.".into());
        }
        self.edit(|b| {
            let index = b.cursor.1;
            b.project_mut().diagrams.remove(index);
            for page in &mut b.project_mut().diagrams {
                for n in &mut page.nodes {
                    if n.detail == Some(id) {
                        n.detail = None
                    }
                }
            }
            b.cursor.1 = index.saturating_sub(1);
            b.selection.clear();
        })
    }
    pub fn duplicate_page(&mut self) -> Result<(), String> {
        let mut copy = Project::new("Copy");
        let mut page = self.page().clone();
        let details: Vec<_> = page.nodes.iter_mut().map(|n| n.detail.take()).collect();
        page.name = format!("{} copy", page.name);
        copy.diagrams = vec![page];
        interchange::fresh_ids(&mut copy);
        let mut page = copy.diagrams.remove(0);
        page.locked = false;
        for (n, target) in page.nodes.iter_mut().zip(details) {
            n.detail = target;
            n.locked = false
        }
        for l in &mut page.links {
            l.locked = false
        }
        self.add_page(page, None)
    }
    pub fn writable(&self) -> Result<(), String> {
        if self.page().locked {
            Err("Unlock this diagram to edit it.".into())
        } else {
            Ok(())
        }
    }
    pub fn add(&mut self, node: Node) -> Result<(), String> {
        self.writable()?;
        self.edit(|b| {
            b.selection = vec![node.id];
            b.page_mut().nodes.push(node)
        })
    }
    pub fn connect(&mut self, link: Link) -> Result<(), String> {
        self.writable()?;
        self.edit(|b| {
            b.selection = vec![link.id];
            b.page_mut().links.push(link)
        })
    }
    pub fn lock(&mut self, all: bool, locked: bool) -> Result<(), String> {
        if !all && self.selection.is_empty() {
            return Err("Select items to lock.".into());
        }
        if !all {
            self.writable()?
        }
        let ids = if all {
            vec![]
        } else {
            self.page().scope(&self.selection)
        };
        self.edit(|b| b.page_mut().set_lock(&ids, locked))
    }
    pub fn delete(&mut self) -> Result<(), String> {
        self.writable()?;
        let ids = self.selection.clone();
        self.edit(|b| b.page_mut().remove(&ids))?;
        if self.selection.is_empty() {
            Ok(())
        } else {
            Err("Locked items and their endpoints were kept.".into())
        }
    }
    pub fn move_selection(&mut self, dx: f32, dy: f32) {
        let ids = self.selection.clone();
        let page = self.page_mut();
        if page.locked {
            return;
        }
        for node in &mut page.nodes {
            if !node.locked && ids.contains(&node.id) {
                node.x += dx;
                node.y += dy
            }
        }
        for e in &mut page.links {
            if !e.locked && (ids.contains(&e.id) || (ids.contains(&e.from) && ids.contains(&e.to)))
            {
                e.translate(dx, dy);
            }
        }
    }

    pub fn copy(&mut self) -> Result<(), String> {
        let mut clip = self.page().clone();
        clip.nodes.retain(|n| self.selection.contains(&n.id));
        clip.links.retain(|l| {
            (self.selection.contains(&l.from) && self.selection.contains(&l.to))
                || self.selection.contains(&l.id)
        });
        if clip.nodes.is_empty() && clip.links.is_empty() {
            return Err("Select something to copy.".into());
        }
        self.clipboard = Some(clip);
        Ok(())
    }
    pub fn paste(&mut self) -> Result<(), String> {
        self.writable()?;
        let Some(mut clip) = self.clipboard.clone() else {
            return Err("Copy a shape or connector first.".into());
        };
        let mut map = HashMap::new();
        let mut selection = vec![];
        for n in &mut clip.nodes {
            let fresh = Id::now_v7();
            map.insert(n.id, fresh);
            n.id = fresh;
            n.locked = false;
            if !self
                .project()
                .diagrams
                .iter()
                .any(|d| Some(d.id) == n.detail && d.id != self.page().id)
            {
                n.detail = None
            }
            n.x += 32.;
            n.y += 32.;
            selection.push(n.id);
        }
        for e in &mut clip.links {
            e.id = Id::now_v7();
            e.locked = false;
            e.translate(32., 32.);
            e.from = *map.get(&e.from).unwrap_or(&e.from);
            e.to = *map.get(&e.to).unwrap_or(&e.to);
            selection.push(e.id);
        }
        clip.links.retain(|e| {
            [e.from, e.to]
                .iter()
                .all(|id| self.page().node(*id).is_some() || clip.nodes.iter().any(|n| n.id == *id))
        });
        self.clipboard = Some(clip.clone());
        self.edit(|b| {
            b.page_mut().nodes.extend(clip.nodes);
            b.page_mut().links.extend(clip.links);
            b.selection = selection
        })
    }
}

fn has_locks(page: &Diagram) -> bool {
    page.locked || page.nodes.iter().any(|n| n.locked) || page.links.iter().any(|l| l.locked)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn book() -> Book {
        Book::new(station::examples::library())
    }
    #[test]
    fn typing_undo_coalesces_only_contiguous_edits() {
        let mut b = book();
        let original = b.page().nodes[0].note.clone();
        b.edit_field(None, |b| b.page_mut().nodes[0].note = "one".into())
            .unwrap();
        let start = b.serial;
        b.edit_field(Some(start), |b| b.page_mut().nodes[0].note.push_str(" two"))
            .unwrap();
        assert!(b.serial > start);
        let previous = b.serial;
        b.edit(|b| b.page_mut().name = "Updated".into()).unwrap();
        b.edit_field(Some(previous), |b| b.page_mut().nodes[0].note.push('!'))
            .unwrap();
        b.undo(false).unwrap();
        assert_eq!(b.page().name, "Updated");
        assert_eq!(b.page().nodes[0].note, "one two");
        b.undo(false).unwrap();
        b.undo(false).unwrap();
        assert_eq!(b.page().nodes[0].note, original);
        b.undo(true).unwrap();
        assert_eq!(b.page().nodes[0].note, "one two");
    }
    #[test]
    fn paste_rekeys_induced_graph_and_undo_preserves_revision() {
        let mut b = book();
        b.selection = b.page().nodes.iter().take(2).map(|n| n.id).collect();
        b.page_mut().links[0].trace.via = vec![[35., 24.], [35., -70.]];
        b.page_mut().links[0].trace.label = Some([8., -5.]);
        b.move_selection(-2., 4.);
        b.copy().unwrap();
        b.paste().unwrap();
        let new = b.page().links.last().unwrap();
        assert_eq!(new.trace.via, [[65., 60.], [65., -34.]]);
        assert_eq!(new.trace.label, Some([8., -5.]));
        assert_eq!(new.from, b.selection[0]);
        assert_eq!(new.to, b.selection[1]);
        assert_eq!(b.page().nodes.len(), 9);
        b.data.revision = 97;
        b.undo(false).unwrap();
        assert_eq!(b.page().nodes.len(), 7);
        b.undo(true).unwrap();
        assert_eq!(b.data.revision, 97);
        b.data.validate().unwrap();
    }
    #[test]
    fn active_lock_blocks_undo_and_edits_only_in_its_scope() {
        let mut b = book();
        let node = b.page().nodes[0].id;
        b.selection = vec![node];
        b.lock(false, true).unwrap();
        b.protected
            .push(Brief::capture(&b.data, b.page().id, &[node]).unwrap());
        assert!(b.undo(false).is_err());
        assert!(b.lock(false, false).is_err());
        b.edit(|b| b.page_mut().nodes[2].label = "Changed".into())
            .unwrap();
        b.adjacent(1);
        b.duplicate_page().unwrap();
        assert_eq!(b.project().diagrams.len(), 4);
        b.remove_page(false).unwrap();
        b.data.validate().unwrap();
    }
}
