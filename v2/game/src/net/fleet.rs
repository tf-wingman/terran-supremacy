//! Worker commands are never automatically replayed. A refresh recovers their
//! authoritative status even if the client lost an HTTP acknowledgement.
use super::{Book, Event, Id, Net, Pending, Run};
use station::fleet::{Approval, Phase, RequestPlan};

#[derive(Default)]
pub(super) struct Fleet {
    plans: Vec<RequestPlan>,
    writes: Vec<Pending<Run>>,
    read: Option<Pending<Vec<Run>>>,
    refresh: bool,
    next_read: f64,
    failed: bool,
}

impl Fleet {
    pub fn reset(&mut self) {
        self.plans.clear();
        self.read = None;
        self.refresh = true;
        self.next_read = 0.;
    }

    fn submit(&mut self, request: Pending<Run>) {
        // Don't let a GET started before this command overwrite its response.
        self.read = None;
        self.writes.push(request);
        self.refresh = true;
        self.next_read = 0.;
    }

    fn dispatch(&mut self, book: &Book, now: f64) {
        for mut request in std::mem::take(&mut self.plans) {
            request.revision = book.data.revision;
            self.submit(Pending::post("/api/plan", &request, now));
        }
    }
}

impl Net {
    pub fn plan(&mut self, request: RequestPlan) {
        self.fleet.plans.push(request);
    }

    pub fn approve(&mut self, approval: Approval) {
        self.fleet
            .submit(Pending::post("/api/approve", &approval, self.now));
    }

    pub fn cancel(&mut self, id: Id) {
        self.fleet
            .submit(Pending::post(&format!("/api/cancel/{id}"), &(), self.now));
    }

    pub(super) fn poll_fleet(&mut self, book: &mut Book, invalid: bool, events: &mut Vec<Event>) {
        if !self.fleet.plans.is_empty() {
            // Our own save acknowledgement advances the revision in place.
            // Loaded means another snapshot replaced what the user saw.
            if events.contains(&Event::Loaded) || self.sync.blocked() {
                self.fleet.plans.clear();
                events.push(Event::Error(
                    "Plan not sent. Review the saved diagram and request the plan again.".into(),
                ));
            } else if self.synced(book) {
                self.fleet.dispatch(book, self.now);
            }
        }
        let fleet = &mut self.fleet;
        fleet.refresh |= invalid;
        fleet.writes.retain(|pending| {
            let Some(reply) = pending.poll(self.now) else {
                return true;
            };
            match reply {
                Ok(run) => {
                    let id = run.id;
                    if let Some(slot) = self.runs.iter_mut().find(|old| old.id == run.id) {
                        // An in-flight approval can arrive after cancellation.
                        // Terminal states cannot change on the server.
                        if !slot.phase.active() {
                            return false;
                        }
                        *slot = run;
                    } else {
                        self.runs.insert(0, run);
                    }
                    self.sync.set_active(book, &self.runs);
                    events.push(Event::Run(id));
                }
                Err(error) => events.push(Event::Error(error.message())),
            }
            false
        });
        if let Some(reply) = fleet.read.as_ref().and_then(|r| r.poll(self.now)) {
            fleet.read = None;
            match reply {
                Ok(runs) => {
                    for run in &runs {
                        if let Some(old) = self.runs.iter().find(|r| r.id == run.id)
                            && old.phase != run.phase
                            && old.phase.active()
                        {
                            let name = &run.brief.diagram.name;
                            events.push(match run.phase {
                                Phase::Review => {
                                    Event::Notice(format!("{name} is ready for review."))
                                }
                                Phase::Complete => {
                                    Event::Notice(format!("Build complete for {name}."))
                                }
                                Phase::Failed => Event::Error(format!(
                                    "Assignment failed for {name}. See Fleet."
                                )),
                                Phase::Cancelled => {
                                    Event::Notice(format!("Assignment cancelled for {name}."))
                                }
                                _ => continue,
                            });
                        }
                    }
                    self.runs = runs;
                    self.sync.set_active(book, &self.runs);
                    fleet.failed = false;
                }
                Err(error) => {
                    if !fleet.failed && !self.sync.blocked() {
                        events.push(Event::Error(error.message()));
                    }
                    fleet.failed = true;
                    fleet.refresh = true;
                    fleet.next_read = self.now + 3.;
                }
            }
        }
        if fleet.refresh
            && fleet.read.is_none()
            && fleet.writes.is_empty()
            && self.now >= fleet.next_read
        {
            fleet.refresh = false;
            fleet.next_read = self.now + 0.2;
            fleet.read = Some(Pending::get("/api/runs", self.now));
        }
    }
}

#[cfg(test)]
mod tests;
