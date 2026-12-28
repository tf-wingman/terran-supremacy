//! A local serial counts editing actions. Only the server assigns revisions.
//! Have at most one library request in flight and retain the exact body of
//! an unacknowledged write until it can be compared to a fresh snapshot.
mod merge;
mod recovery;

use super::{
    Event, Run,
    wire::{Fault, Pending},
};
use crate::book::Book;
use station::{Kind, Library};

#[derive(Default)]
pub struct Sync {
    confirmed: Option<Library>,
    saved: u64,
    seen: u64,
    due: f64,
    retry: f64,
    refresh: bool,
    reload: Option<u64>,
    upload: Option<Pending<i64>>,
    submitted: Option<(u64, Library)>,
    download: Option<Pending<Library>>,
    offline: bool,
    pending_rejection: Option<String>,
    rejected: bool,
    conflict: Option<Library>,
    editing: bool,
}

impl Sync {
    pub fn status(&self) -> &'static str {
        if self.offline {
            "Offline"
        } else if self.reload.is_some() {
            "Loading"
        } else if self.conflict.is_some() {
            "Conflict"
        } else if self.rejected {
            "Save failed"
        } else if self.confirmed.is_none() {
            "Connecting"
        } else if self.upload.is_some() {
            "Saving"
        } else if self.saved != self.seen {
            "Unsaved"
        } else {
            "Saved"
        }
    }

    pub fn blocked(&self) -> bool {
        self.offline || self.conflict.is_some() || self.rejected
    }

    pub fn set_active(&mut self, book: &mut Book, runs: &[Run]) {
        // Another editor can assign a scope between our unlock and autosave.
        // Once that scope is free, check the revision before retrying the edit.
        let conflicts = |b: &Book| b.protected.iter().any(|s| !s.protected(&b.data));
        let blocked = (self.rejected || self.pending_rejection.is_some()) && conflicts(book);
        book.set_active(runs);
        if blocked && !conflicts(book) {
            self.rejected = false;
            self.pending_rejection = None;
            self.refresh = true;
        }
    }

    fn saved(&self, book: &Book) -> bool {
        self.confirmed
            .as_ref()
            .is_some_and(|l| l.revision == book.data.revision)
            && !self.blocked()
            && self.reload.is_none()
            && self.saved == book.serial
            && self.submitted.is_none()
    }

    pub fn synced(&self, book: &Book) -> bool {
        self.saved(book) && !self.editing && !self.refresh && self.download.is_none()
    }

    /// Opening the menu pauses synchronization but leaves a saved diagram
    /// clean. A normal read can safely merge edits that arrive after this click.
    pub fn refresh_saved(&mut self, book: &Book) -> bool {
        if !self.saved(book) {
            return false;
        }
        self.refresh = true;
        true
    }

    pub fn reload(&mut self) {
        // Ignore a read started before the explicit discard. A write already
        // on the wire must finish before we can know which revision to load.
        self.download = None;
        self.reload = Some(self.seen);
        self.refresh = true;
        self.retry = 0.;
    }

    pub fn poll(
        &mut self,
        book: &mut Book,
        now: f64,
        editing: bool,
        invalid: bool,
        events: &mut Vec<Event>,
    ) {
        self.refresh |= invalid;
        self.editing = editing;
        if book.serial != self.seen {
            self.seen = book.serial;
            self.due = now + 0.35;
            self.rejected = false;
            if self.reload.take().is_some() {
                events.push(Event::Notice(
                    "Reload cancelled to keep your new edits.".into(),
                ));
            }
        }
        if let Some(reply) = self.upload.as_ref().and_then(|r| r.poll(now)) {
            self.upload = None;
            match reply {
                Ok(revision)
                    if self
                        .submitted
                        .as_ref()
                        .is_some_and(|(_, l)| l.revision.checked_add(1) == Some(revision)) =>
                {
                    self.accept(book, revision);
                }
                Ok(_) => self.refresh = true,
                Err(Fault::Rejected(message)) => {
                    // A stale revision and a newly protected scope both return
                    // HTTP 409. Wait for the host before failing queued plans.
                    self.pending_rejection = Some(message);
                    self.refresh = true;
                }
                Err(error) => self.disconnect(now, error, events),
            }
        }
        if editing || self.upload.is_some() {
            return;
        }
        if let Some(reply) = self.download.as_ref().and_then(|r| r.poll(now)) {
            self.download = None;
            match reply {
                Ok(remote) => match remote.validate() {
                    Ok(()) => self.reconcile(book, remote, events),
                    Err(reason) => self.disconnect(now, Fault::Rejected(reason), events),
                },
                Err(error) => self.disconnect(now, error, events),
            }
        }
        if self.download.is_some()
            || now < self.retry
            || (self.conflict.is_some() && self.reload.is_none())
        {
            return;
        }
        if self.refresh || self.confirmed.is_none() {
            self.refresh = false;
            self.download = Some(Pending::get("/api/library", now));
        } else if !self.rejected && book.serial != self.saved && now >= self.due {
            self.submitted = Some((book.serial, book.data.clone()));
            self.upload = Some(Pending::post("/api/library", &book.data, now));
        }
    }

    fn disconnect(&mut self, now: f64, error: Fault, events: &mut Vec<Event>) {
        if !self.offline {
            events.push(Event::Error(format!(
                "{}. Keeping local edits and retrying.",
                error.message()
            )));
        }
        self.offline = true;
        self.retry = now + 2.;
        self.refresh = true;
    }

    fn accept(&mut self, book: &mut Book, revision: i64) {
        let Some((serial, mut snapshot)) = self.submitted.take() else {
            return;
        };
        snapshot.revision = revision;
        book.data.revision = revision;
        self.saved = serial;
        self.confirmed = Some(snapshot);
        self.rejected = false;
    }

    fn reconcile(&mut self, book: &mut Book, remote: Library, events: &mut Vec<Event>) {
        self.offline = false;
        // A lost response can hide a successful save. Compare both revision
        // and payload before acknowledging it, keeping later local edits.
        if self.submitted.as_ref().is_some_and(|(_, snapshot)| {
            snapshot.revision.checked_add(1) == Some(remote.revision)
                && snapshot.projects == remote.projects
        }) {
            self.accept(book, remote.revision);
        }
        let rejection = self.pending_rejection.take().filter(|_| {
            self.submitted
                .as_ref()
                .is_some_and(|(serial, _)| *serial == book.serial)
        });
        self.submitted = None;
        let first = self.confirmed.is_none();
        if self.reload.take().is_none() {
            if self.confirmed.as_ref() == Some(&remote) {
                if let Some(message) = rejection {
                    self.rejected = true;
                    events.push(Event::Error(message));
                }
                return; // Own socket echo. Preserve undo, cursor and selection.
            }
            if book.serial != self.saved
                && let Some(base) = &self.confirmed
                && book.data.revision == base.revision
                && remote.revision > base.revision
                && book.rebase(|local| merge::projects(base, local, &remote))
            {
                self.conflict = None;
                self.rejected = false;
                if book.data.projects == remote.projects {
                    self.saved = book.serial;
                }
                self.confirmed = Some(remote);
                events.push(Event::Loaded);
                return;
            }
            if book.serial != self.saved
                || self
                    .confirmed
                    .as_ref()
                    .is_some_and(|l| remote.revision <= l.revision)
            {
                self.conflict = Some(remote);
                let message = if self.copy_candidates(book).is_some() {
                    "Host changed. Use Keep local copies to preserve both versions, or Export project JSON before Reload from host."
                } else {
                    "Host changed. Local edits kept. Use Export project JSON for each changed project before Reload from host."
                };
                events.push(Event::Error(message.into()));
                return;
            }
        }
        self.conflict = None;
        self.rejected = false;
        self.saved = book.serial;
        self.confirmed = Some(remote.clone());
        book.replace(remote);
        if first
            && book.project().name == "Atlas Commerce"
            && book.page().name == "System overview"
            && let Some(node) = book.page().nodes.get(2)
            && node.kind == Kind::Server
            && node.label == "Orders API"
        {
            book.select(node.id, false);
        }
        events.push(Event::Loaded);
    }
}

#[cfg(test)]
mod tests;
