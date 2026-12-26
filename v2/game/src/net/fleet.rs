//! Worker commands are never automatically replayed. A refresh recovers their
//! authoritative status even if the client lost an HTTP acknowledgement.
use super::{Book, Event, Id, Net, Pending, Run};
use station::fleet::{Approval, Brief, Phase, RequestPlan};
use std::collections::{HashMap, HashSet};

struct QueuedPlan {
    request: RequestPlan,
    brief: Brief,
}

enum Command {
    Plan(Brief),
    Replan(Id),
    Update,
}

// The host compares each review with all releases, including those outside
// the bounded history displayed here.
#[derive(serde::Deserialize)]
struct ListedRun {
    #[serde(flatten)]
    run: Run,
    #[serde(default)]
    stale: bool,
}

#[derive(Default)]
pub(super) struct Fleet {
    plans: Vec<QueuedPlan>,
    writes: Vec<(Pending<Run>, Command)>,
    read: Option<Pending<Vec<ListedRun>>>,
    stale: HashSet<Id>,
    refresh: bool,
    next_read: f64,
    failed: bool,
}

impl Fleet {
    pub fn reset(&mut self) {
        self.plans.clear();
        self.refresh();
    }

    pub fn refresh(&mut self) {
        self.read = None;
        self.refresh = true;
        self.next_read = 0.;
    }

    fn submit(&mut self, request: Pending<Run>, command: Command) {
        // Don't let a GET started before this command overwrite its response.
        self.read = None;
        self.writes.push((request, command));
        self.refresh = true;
        self.next_read = 0.;
    }
}

impl Net {
    pub fn stale(&self, id: Id) -> bool {
        self.fleet.stale.contains(&id)
    }

    pub fn submitting(&self) -> bool {
        !self.fleet.plans.is_empty() || !self.fleet.writes.is_empty()
    }

    fn overlaps(&self, scope: &Brief) -> bool {
        self.fleet
            .plans
            .iter()
            .any(|plan| scope.overlaps(&plan.brief))
            || self.fleet.writes.iter().any(
                |(_, command)| matches!(command, Command::Plan(brief) if scope.overlaps(brief)),
            )
            || self
                .runs
                .iter()
                .any(|run| run.phase.active() && scope.overlaps(&run.brief))
    }

    pub fn plan(&mut self, book: &Book, request: RequestPlan) -> Result<(), String> {
        let brief = Brief::capture(&book.data, request.diagram, &request.selection)?;
        if self.overlaps(&brief) {
            return Err("An assignment is already pending for this scope.".into());
        }
        self.fleet.plans.push(QueuedPlan { request, brief });
        Ok(())
    }

    // A save can include later work on other shapes. Bind the plan to the
    // confirmed revision only if its original locked objects still match.
    fn ready_plans(&mut self, book: &Book, events: &mut Vec<Event>) -> Vec<QueuedPlan> {
        let mut plans = std::mem::take(&mut self.fleet.plans);
        plans.retain_mut(|plan| {
            if !plan.brief.protected(&book.data) {
                events.push(Event::Error(
                    "Plan not sent. The locked scope changed. Review it and request a new plan."
                        .into(),
                ));
            } else if self.overlaps(&plan.brief) {
                events.push(Event::Error(
                    "Plan not sent. Another assignment now covers this scope.".into(),
                ));
            } else {
                plan.request.revision = book.data.revision;
                return true;
            }
            false
        });
        plans
    }

    pub fn replan(&mut self, id: Id, request: RequestPlan) {
        self.fleet.submit(
            Pending::post(&format!("/api/replan/{id}"), &request, self.now),
            Command::Replan(id),
        );
    }

    pub fn approve(&mut self, approval: Approval) {
        self.fleet.submit(
            Pending::post("/api/approve", &approval, self.now),
            Command::Update,
        );
    }

    pub fn cancel(&mut self, id: Id) {
        self.fleet.submit(
            Pending::post(&format!("/api/cancel/{id}"), &(), self.now),
            Command::Update,
        );
    }

    pub(super) fn poll_fleet(&mut self, book: &mut Book, invalid: bool, events: &mut Vec<Event>) {
        let fleet = &mut self.fleet;
        fleet.refresh |= invalid;
        fleet.writes.retain(|(pending, command)| {
            let Some(reply) = pending.poll(self.now) else {
                return true;
            };
            match reply {
                Ok(run) => {
                    let id = run.id;
                    // The host retires the old review and creates the planning
                    // run together. Keep the old lock until it confirms both.
                    if let Command::Replan(previous) = command
                        && let Some(old) = self.runs.iter_mut().find(|r| r.id == *previous)
                        && old.phase == Phase::Review
                    {
                        old.phase = Phase::Cancelled;
                        old.progress = format!("Replaced by assignment {id}");
                        fleet.stale.remove(previous);
                    }
                    fleet.stale.remove(&id);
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
                Ok(entries) => {
                    // Only active assignments can change phase. Index those
                    // once instead of rescanning every project's releases.
                    let active: HashMap<_, _> = self
                        .runs
                        .iter()
                        .filter(|run| run.phase.active())
                        .map(|run| (run.id, run.phase))
                        .collect();
                    fleet.stale.clear();
                    for ListedRun { run, stale } in &entries {
                        if *stale && run.phase == Phase::Review {
                            fleet.stale.insert(run.id);
                        }
                        if active.get(&run.id).is_some_and(|phase| *phase != run.phase) {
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
                    self.runs = entries.into_iter().map(|entry| entry.run).collect();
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
        if !self.fleet.plans.is_empty() {
            if self.sync.blocked() {
                self.fleet.plans.clear();
                events.push(Event::Error(
                    "Plan not sent. Review the saved diagram and request the plan again.".into(),
                ));
            } else if self.synced(book) {
                for plan in self.ready_plans(book, events) {
                    let pending = Pending::post("/api/plan", &plan.request, self.now);
                    self.fleet.submit(pending, Command::Plan(plan.brief));
                }
            }
        }
        let fleet = &mut self.fleet;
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
