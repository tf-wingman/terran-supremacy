//! Explicit conflict recovery never writes over the original projects. Copies
//! have their own identities, separate from active assignments and releases.
use super::{Book, Event, Sync};
use crate::net::Net;
use station::{Library, Project, interchange};
use std::collections::HashMap;

impl Sync {
    pub(super) fn copy_candidates<'a>(
        &'a self,
        book: &'a Book,
    ) -> Option<(&'a Library, Vec<&'a Project>)> {
        let host = self.conflict.as_ref()?;
        let base = self.confirmed.as_ref()?;
        if self.offline
            || self.reload.is_some()
            || self.download.is_some()
            || book.serial == self.saved
            || base.revision != book.data.revision
            || host.revision <= base.revision
            || book.protected.iter().any(|scope| !scope.protected(host))
        {
            return None;
        }
        // Neither a local nor a remote project deletion can be represented by
        // adding a copy. Recheck every edit made since the conflict appeared.
        let mut originals: HashMap<_, _> = base.projects.iter().map(|p| (p.id, p)).collect();
        if host
            .projects
            .iter()
            .filter(|p| originals.contains_key(&p.id))
            .count()
            != originals.len()
        {
            return None;
        }
        let changes: Vec<_> = book
            .data
            .projects
            .iter()
            .filter(|p| originals.remove(&p.id) != Some(*p))
            .collect();
        (originals.is_empty() && !changes.is_empty()).then_some((host, changes))
    }
}

impl Net {
    pub fn can_save_conflict_copies(&self, book: &Book) -> bool {
        self.sync.copy_candidates(book).is_some()
    }

    /// Stage copies of every changed local project for normal revision-checked
    /// autosave. Only an explicit operator action should call this method.
    pub fn save_conflict_copies(&mut self, book: &mut Book) -> Result<usize, String> {
        let (host, changes) = self.sync.copy_candidates(book).ok_or(
            "Cannot safely copy these edits. Use Export project JSON before Reload from host.",
        )?;
        book.data.validate()?;
        let count = changes.len();
        let mut recovered = host.clone();
        let mut focus = None;
        for original in changes {
            let mut copy = original.clone();
            interchange::fresh_ids(&mut copy);
            let suffix = " (local copy)";
            copy.name
                .truncate(copy.name.floor_char_boundary(256 - suffix.len()));
            copy.name.push_str(suffix);
            if let Some(i) = original
                .diagrams
                .iter()
                .position(|d| d.id == book.page().id)
            {
                focus = Some(copy.diagrams[i].id);
            }
            recovered.projects.push(copy);
        }
        recovered.validate()?;
        let page = focus.unwrap_or(recovered.projects[host.projects.len()].diagrams[0].id);
        // Previous undo snapshots refer to the host originals. Discard them
        // and refetch the host before sending even one write.
        book.replace(recovered);
        book.open(page);
        self.sync.confirmed = self.sync.conflict.take();
        self.sync.seen = book.serial;
        self.sync.rejected = false;
        self.sync.refresh = true;
        self.fleet.reset();
        self.events.push(Event::Loaded);
        Ok(count)
    }
}
