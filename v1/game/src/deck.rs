//! Controller-only navigation. HUD rows and controller activation share one list.
pub mod desk;
pub mod jobs;
mod modules;
use crate::{
    flight::{Flight, Pad},
    link::{self, SyncState},
    scene::{City, Ghost, Preview},
};
use bevy::prelude::*;
use station::{
    Attachment, Edit, Equipment, Id, Kind, Link, Module, Relation, Sky, Station,
    brief::{Action, Report, Request, Runtime},
    project::Role,
};
use std::{
    f32::consts::TAU,
    sync::mpsc::{self, Receiver},
    time::Duration,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Page {
    #[default]
    Flight,
    Desk,
    Inspect,
    Build,
    Modules,
    NewModule,
    Refit(usize),
    RemoveModule(usize),
    Catalog,
    Variant(Kind),
    Place,
    Destination,
    Relation(Id),
    Unlink,
    Remove,
    Rename,
    Note,
    Settings,
    Skies,
    Runtime,
    Help,
    Wheel,
    Confirm(Action),
    Archive,
    Read,
}

#[derive(Clone, Copy)]
pub struct Placement {
    kind: Kind,
    choice: usize,
    moving: Option<Id>,
    anchor: Option<Id>,
    relation: Option<Relation>,
    from_new: bool,
    p: Vec3,
}

impl Placement {
    fn attachment(self) -> Option<Attachment> {
        Some(Attachment {
            anchor: self.anchor?,
            relation: self.relation?,
            from_new: self.from_new,
        })
    }
    fn change_route(&mut self, pad: &Pad) {
        if self.moving.is_some() || self.anchor.is_none() {
            return;
        }
        if pad.square {
            self.from_new = !self.from_new;
        }
        if pad.triangle {
            self.relation = match self.relation {
                None => Some(Relation::Uses),
                Some(Relation::Uses) => Some(Relation::Reads),
                Some(Relation::Reads) => Some(Relation::Writes),
                Some(Relation::Writes) => Some(Relation::Publishes),
                Some(Relation::Publishes) => None,
            }
        }
    }
}

#[derive(Clone, Copy)]
pub enum Choice {
    Dock(Role),
    Back,
    Open(Page),
    Focus(Id),
    Construct(usize),
    Install(&'static str, Equipment),
    Refit(usize, Equipment),
    Uninstall(usize),
    Move,
    Connect(Id, Relation),
    EditLink(Link),
    Demolish,
    Name(&'static str),
    Note(&'static str),
    Background(Sky),
    Use(Runtime),
    Run,
    Scope,
    Document(usize),
    Home,
    Labels,
    FullScreen,
    Hide,
    Exit,
}

pub struct Row(pub String, pub String, pub Choice);
impl Row {
    fn new(label: impl Into<String>, hint: impl Into<String>, op: Choice) -> Self {
        Self(label.into(), hint.into(), op)
    }
}

#[derive(Resource, Default)]
pub struct Deck {
    pub desk: desk::Desk,
    pub page: Page,
    pub index: usize,
    trail: Vec<(Page, usize)>,
    placement: Option<Placement>,
    module_revision: i64,
    fitting: usize,
    pub runtime: Runtime,
    pub station_scope: bool,
    pub archive: Vec<(String, Report)>,
    pub reading: Option<(String, Report)>,
    pub scroll: f32,
    pub scroll_max: f32,
    pub hidden: bool,
    pub pending: bool,
    flicked: bool,
    last_stick: bool,
}

const NAMES: [&str; 14] = [
    "User App",
    "Admin App",
    "Command",
    "Workspace",
    "Identity",
    "Operations",
    "Accounts",
    "Commerce",
    "Gateway",
    "Fleet",
    "Observatory",
    "Warehouse",
    "Analytics",
    "Communications",
];
const NOTES: [&str; 10] = [
    "Support multiple organizations.",
    "Allow guest access.",
    "Require sign-in.",
    "Keep a history of changes.",
    "Protect private information.",
    "Show updates in real time.",
    "Prevent duplicate requests.",
    "Work offline.",
    "Send notifications.",
    "Confirm destructive actions.",
];

impl Deck {
    pub fn title(&self) -> &'static str {
        match self.page {
            Page::Flight => "Flight",
            Page::Desk => "Workbench",
            Page::Inspect => "Inspect",
            Page::Build => "Construction",
            Page::Modules => "Service modules",
            Page::NewModule => "Add module",
            Page::Refit(_) => "Refit module",
            Page::RemoveModule(_) => "Remove module?",
            Page::Catalog => "New service",
            Page::Variant(k) => k.name(),
            Page::Place => "Placement",
            Page::Destination => "Choose destination",
            Page::Relation(_) => "Relationship",
            Page::Unlink => "Remove route",
            Page::Remove => "Remove service?",
            Page::Rename => "Service name",
            Page::Note => "Add requirement",
            Page::Settings => "Station settings",
            Page::Skies => "Celestial backdrop",
            Page::Runtime => "Agent runtime",
            Page::Help => "Flight manual",
            Page::Wheel => "Agent",
            Page::Confirm(a) => a.name(),
            Page::Archive => "Recent reports",
            Page::Read => "Report",
        }
    }
    pub fn scope<'a>(&self, s: &'a Station, f: &Flight) -> &'a str {
        if self.station_scope {
            &s.name
        } else {
            f.selected
                .and_then(|id| s.get(id))
                .map_or(&s.name, |n| &n.name)
        }
    }
    pub fn rows(&self, s: &Station, f: &Flight) -> Vec<Row> {
        use Choice::*;
        let selected = f.selected.and_then(|id| s.get(id));
        let mut rows = Vec::new();
        let mut push = |name: &str, hint: &str, command| rows.push(Row::new(name, hint, command));
        match self.page {
            Page::Inspect => {
                if s.project.is_some() {
                    push("Workbench", "Design", Open(Page::Desk));
                } else {
                    push("Agent actions", "", Open(Page::Wheel));
                }
                if let Some(n) = selected {
                    push(
                        "Modules",
                        &format!("{} installed", n.modules.len()),
                        Open(Page::Modules),
                    );
                    if s.project.is_none() {
                        push("Add requirement", "", Open(Page::Note));
                        push("Rename service", "", Open(Page::Rename));
                    }
                    for route in s.touching(n.id) {
                        let out = route.from == n.id;
                        let other = if out { route.to } else { route.from };
                        if let Some(node) = s.get(other) {
                            push(
                                &node.name,
                                if out {
                                    route.relation.name()
                                } else {
                                    "Inbound"
                                },
                                Focus(other),
                            )
                        }
                    }
                }
                push("Construction", "", Open(Page::Build));
                if s.project.is_none() {
                    push("Recent reports", "", Open(Page::Archive));
                }
            }
            Page::Build => {
                if let Some(project) = &s.project {
                    for role in Role::ALL {
                        if !project.services.contains_key(&role) {
                            push(
                                &format!("Dock {}", role.name()),
                                role.service().1,
                                Dock(role),
                            );
                        }
                    }
                } else {
                    push("Add service", "", Open(Page::Catalog));
                }
                if let Some(n) = selected {
                    push(
                        "Modules",
                        &format!("{} installed", n.modules.len()),
                        Open(Page::Modules),
                    );
                    push("Move service", "", Move);
                    if s.structures.len() > 1 {
                        push("Draw route", "", Open(Page::Destination))
                    }
                    if s.touching(n.id).next().is_some() {
                        push("Remove route", "", Open(Page::Unlink))
                    }
                    push("Remove service", "", Open(Page::Remove));
                }
            }
            page if page.is_workshop() => {
                if let Some(n) = selected {
                    return self.module_rows(n);
                }
            }
            Page::Catalog => {
                for (kind, label) in
                    Kind::ALL
                        .into_iter()
                        .zip(["Solar wing", "Service ring", "Data vault"])
                {
                    push(
                        if kind == Kind::Database {
                            "Data"
                        } else {
                            kind.name()
                        },
                        label,
                        Open(Page::Variant(kind)),
                    )
                }
            }
            Page::Variant(k) => {
                for (i, tech) in k.choices().iter().enumerate() {
                    push(tech, "", Construct(i))
                }
            }
            Page::Destination => {
                for n in &s.structures {
                    if Some(n.id) != f.selected {
                        push(&n.name, n.kind.name(), Open(Page::Relation(n.id)))
                    }
                }
            }
            Page::Relation(id) => {
                for r in Relation::ALL {
                    push(r.name(), "", Connect(id, r))
                }
            }
            Page::Unlink => {
                if let Some(n) = selected {
                    for &l in s.touching(n.id) {
                        if let (Some(a), Some(b)) = (s.get(l.from), s.get(l.to)) {
                            push(
                                &format!("{}  >  {}", a.name, b.name),
                                l.relation.name(),
                                EditLink(l),
                            )
                        }
                    }
                }
            }
            Page::Remove => {
                push("Keep service", "", Open(Page::Flight));
                push("Remove from city", "", Demolish);
            }
            Page::Rename => {
                for label in NAMES {
                    push(label, "", Name(label))
                }
            }
            Page::Note => {
                for label in NOTES {
                    push(label, "", Note(label))
                }
            }
            Page::Settings => {
                push("Background", s.sky.name(), Open(Page::Skies));
                if s.project.is_some() {
                    push("Workbench", "Design", Open(Page::Desk));
                } else {
                    push("Agent runtime", self.runtime.name(), Open(Page::Runtime));
                    push("Recent reports", "", Open(Page::Archive));
                }
                push(
                    "Service labels",
                    if f.labels { "On" } else { "Off" },
                    Labels,
                );
                push(
                    if s.project.is_some() {
                        "Workbench guide"
                    } else {
                        "Flight manual"
                    },
                    "",
                    Open(Page::Help),
                );
                push("Station overview", "", Home);
                push("Cinematic view", "", Hide);
                if !cfg!(target_arch = "wasm32") {
                    push("Toggle fullscreen", "", FullScreen);
                    push("Exit to desktop", "", Exit);
                }
            }
            Page::Skies => {
                for sky in Sky::ALL {
                    push(
                        sky.name(),
                        if sky == s.sky { "Active" } else { "" },
                        Background(sky),
                    )
                }
            }
            Page::Runtime => {
                for r in Runtime::ALL {
                    push(
                        r.name(),
                        if self.runtime == r { "Active" } else { "" },
                        Use(r),
                    )
                }
            }
            Page::Confirm(_) => {
                push("Generate report", self.runtime.name(), Run);
                if selected.is_some() {
                    push("Scope", self.scope(s, f), Scope)
                }
                push("Change runtime", "", Open(Page::Runtime));
            }
            Page::Archive => {
                for (i, (_, r)) in self.archive.iter().enumerate() {
                    push(
                        &r.title,
                        &format!("{} / R{}", r.request.action.name(), r.request.revision),
                        Document(i),
                    )
                }
            }
            _ => (),
        }
        rows
    }
    fn open(&mut self, page: Page, s: &Station) {
        if page == Page::Flight {
            self.close();
            return;
        }
        self.trail.push((self.page, self.index));
        self.index = match page {
            Page::Skies => s.sky as usize,
            Page::Runtime => self.runtime as usize,
            _ => 0,
        };
        self.page = page;
        self.flicked = false;
        self.scroll = 0.;
    }
    fn back(&mut self) {
        (self.page, self.index) = self.trail.pop().unwrap_or_default();
        self.flicked = false;
        self.scroll = 0.;
    }
    fn close(&mut self) {
        self.page = Page::Flight;
        self.trail.clear();
        self.index = 0;
        self.placement = None;
        self.station_scope = false;
    }
}

enum Reply {
    Generated(String, Report),
    Archive(Vec<(String, Report)>),
    Exported,
}
#[derive(Default)]
struct Inbox(Option<Receiver<Result<Reply, String>>>);

impl Inbox {
    fn request(
        &mut self,
        mut request: ehttp::Request,
        handler: fn(Vec<u8>) -> Result<Reply, String>,
    ) {
        if self.0.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.0 = Some(rx);
        request.timeout = Some(Duration::from_secs(190));
        ehttp::fetch(request, move |r| {
            let _ = tx.send(
                r.map_err(|_| "Report service unreachable".to_string())
                    .and_then(|response| {
                        if !response.ok {
                            return Err(station::notice::operator(
                                response.text(),
                                "Report request failed",
                            )
                            .into());
                        }
                        handler(response.bytes)
                    }),
            );
        });
    }
    fn refresh(&mut self) {
        self.request(
            ehttp::Request::get(format!("{}/api/reports", link::base())),
            |data| {
                serde_json::from_slice(&data)
                    .map(Reply::Archive)
                    .map_err(|_| "Could not read archive".into())
            },
        )
    }
    fn generate(&mut self, job: Request) {
        self.request(
            link::post("/api/reports", serde_json::to_vec(&job).unwrap()),
            |data| {
                serde_json::from_slice(&data)
                    .map(|(id, r)| Reply::Generated(id, r))
                    .map_err(|_| "Could not open report".into())
            },
        )
    }
    fn export(&mut self, id: &str) {
        self.request(
            link::post(&format!("/api/reports/{id}/export"), vec![]),
            |_| Ok(Reply::Exported),
        )
    }
    fn poll(&mut self, d: &mut Deck, s: &Station, sync: &mut SyncState) {
        d.pending = self.0.is_some();
        let Some(Ok(reply)) = self.0.as_ref().map(Receiver::try_recv) else {
            return;
        };
        self.0 = None;
        d.pending = false;
        match reply {
            Ok(Reply::Archive(items)) => d.archive = items,
            Ok(Reply::Generated(id, r)) => {
                d.archive.insert(0, (id, r));
                d.archive.truncate(24);
                if matches!(d.page, Page::Confirm(_)) {
                    d.reading = Some(d.archive[0].clone());
                    d.close();
                    d.open(Page::Read, s);
                } else {
                    sync.show("New report in station settings")
                }
            }
            Ok(Reply::Exported) => sync.show("Report exported"),
            Err(e) => sync.show(e),
        }
    }
}

impl Deck {
    fn place(
        &mut self,
        city: &Station,
        rig: &mut Flight,
        kind: Kind,
        choice: usize,
        moving: Option<Id>,
    ) {
        let selected = rig.selected.and_then(|id| city.get(id));
        let anchor = selected.map_or(rig.pivot, |n| Vec3::from(n.position));
        let dock = match moving {
            Some(id) => city
                .touching(id)
                .next()
                .map(|l| if l.from == id { l.to } else { l.from })
                .or_else(|| city.structures.iter().find(|n| n.id != id).map(|n| n.id)),
            None => selected.map(|n| n.id),
        };
        let mut p = anchor;
        if moving.is_none()
            && let Some(bay) = dock.and_then(|id| city.next_port(id, kind, None, anchor.into(), 1))
        {
            p = bay.into();
        } else if moving.is_none()
            && let Some(n) = selected
        {
            // When all six ports are occupied, begin just beyond the expanded
            // service's footprint in the first clear horizontal direction.
            let size = Vec3::from(n.clearance()) + Vec3::from(kind.clearance(0)) + Vec3::splat(1.5);
            for i in 0..16 {
                let a = rig.yaw - 0.5 - i as f32 * TAU / 16.;
                let direction = Quat::from_rotation_y(a) * Vec3::X;
                let gap = (size.x / direction.x.abs()).min(size.z / direction.z.abs());
                p = anchor + direction * gap;
                if city.placement(kind, None, p.into()).is_ok() {
                    break;
                }
            }
        }
        rig.distance = 18.;
        rig.pitch = 0.57;
        rig.pivot = p;
        rig.locked = true;
        rig.overview = false;
        self.placement = Some(Placement {
            kind,
            choice,
            moving,
            anchor: dock,
            relation: if moving.is_some() {
                None
            } else if kind == Kind::Database || selected.is_some_and(|n| n.kind == Kind::Database) {
                Some(Relation::Reads)
            } else {
                Some(Relation::Uses)
            },
            from_new: kind == Kind::Frontend || selected.is_some_and(|n| n.kind == Kind::Database),
            p,
        });
        self.open(Page::Place, city);
    }

    fn step_place(
        &mut self,
        pad: &Pad,
        dt: f32,
        rig: &mut Flight,
        s: &Station,
        sync: &mut SyncState,
    ) {
        let Some(draft) = &mut self.placement else {
            self.close();
            return;
        };
        draft.change_route(pad);
        rig.orbit(pad.right, dt);
        draft.p += rig.movement(pad) * dt * 8.;
        draft.p += Quat::from_rotation_y(rig.yaw) * Vec3::new(pad.x as f32, 0., pad.y as f32) * 0.5;
        if pad.cycle != 0 {
            if let Some(p) = draft
                .anchor
                .and_then(|id| s.next_port(id, draft.kind, draft.moving, draft.p.into(), pad.cycle))
            {
                draft.p = p.into()
            } else {
                sync.show("No open dock here. Move freely with the sticks and triggers.")
            }
        }
        draft.p = draft.p.clamp(Vec3::splat(-120.), Vec3::splat(120.));
        rig.pivot = draft.p;
        if let Some(anchor) = draft.attachment().and_then(|a| s.get(a.anchor)) {
            let delta = Vec3::from(anchor.position) - draft.p;
            rig.pivot += delta.clamp_length_max(12.) * 0.45;
            rig.distance = 20. + (delta.length() - 6.).clamp(0., 9.) * 0.85;
        }
        if pad.cross {
            let p = (draft.p * 4.).round() * 0.25;
            let edit = if let Some(id) = draft.moving {
                Edit::Move(id, p.into())
            } else {
                let variant = draft.kind.choices()[draft.choice].into();
                if let Some(route) = draft.attachment() {
                    Edit::Attach(draft.kind, variant, p.into(), route)
                } else {
                    Edit::Add(draft.kind, variant, p.into())
                }
            };
            if sync.submit(s, edit) {
                if draft.moving.is_none() {
                    rig.selected = Some(s.next_structure_id())
                }
                self.close()
            }
        }
    }

    fn step_wheel(&mut self, pad: &Pad, s: &Station) {
        let n = Action::ALL.len();
        if pad.right.length() > 0.36 {
            self.index = ((pad.right.x.atan2(pad.right.y).rem_euclid(TAU) / TAU * n as f32).round()
                as usize)
                % n;
            self.flicked = true;
        } else {
            self.index = (self.index as i32 + pad.x + pad.y).rem_euclid(n as i32) as usize;
        }
        if pad.cross || (pad.triangle_released && self.flicked) {
            self.open(Page::Confirm(Action::ALL[self.index]), s);
        }
    }
    fn update_preview(&self, preview: &mut Preview, s: &Station) {
        let sky = if self.page == Page::Skies {
            Some(Sky::ALL[self.index])
        } else {
            None
        };
        let placement = self
            .placement
            .filter(|_| self.page == Page::Place)
            .map(|draft| {
                let position = (draft.p * 4.).round() * 0.25;
                Ghost {
                    position,
                    kind: draft.kind,
                    moving: draft.moving,
                    anchor: draft.anchor,
                    attachment: draft.attachment(),
                    valid: s
                        .placement(draft.kind, draft.moving, position.into())
                        .is_ok(),
                }
            });
        preview.sky = sky;
        preview.placement = placement;
    }
}

#[derive(bevy::ecs::system::SystemParam)]
struct Controls<'w, 's> {
    jobs: NonSendMut<'w, jobs::Jobs>,
    mic: NonSendMut<'w, crate::voice::Microphone>,
    view: ResMut<'w, Flight>,
    sync: ResMut<'w, SyncState>,
    inbox: NonSendMut<'w, Inbox>,
    window: Single<'w, 's, &'static mut Window>,
    exit: MessageWriter<'w, AppExit>,
}

impl Controls<'_, '_> {
    fn choose(&mut self, deck: &mut Deck, s: &Station, choice: Choice) {
        use Choice::*;
        let rig = &mut self.view;
        let sync = &mut self.sync;
        let current = rig.selected.and_then(|id| s.get(id));
        let mut change = None;
        match choice {
            Dock(role) => {
                if sync.submit(s, Edit::Dock(role)) {
                    rig.selected = Some(s.next_structure_id());
                    rig.home();
                    deck.close();
                }
            }
            Back => deck.back(),
            Open(page) => {
                if page == Page::Desk {
                    let scope = if deck.page == Page::Inspect {
                        rig.selected
                    } else {
                        None
                    };
                    deck.desk.enter(scope, s);
                }
                if page == Page::Archive && sync.online {
                    self.inbox.refresh()
                }
                if page == Page::Modules {
                    deck.module_revision = s.revision;
                }
                if page == Page::NewModule
                    && let Some(n) = current
                {
                    if let Err(msg) = s.can_expand(n.id) {
                        sync.show(msg);
                        return;
                    }
                    deck.fitting = n.modules.len() % Equipment::ALL.len();
                }
                deck.open(page, s);
                if let Page::Refit(i) = page
                    && let Some(m) = current.and_then(|n| n.modules.get(i))
                {
                    deck.index = m.equipment as usize;
                }
            }
            Focus(id) => {
                rig.focus(s, id);
                deck.close();
            }
            Install(..) | Refit(..) | Uninstall(..) => {
                if let Some(node) = current
                    && let Some(edit) = choice.module_edit(node)
                {
                    // Keep the exact proposal on screen until the server
                    // sends its new revision. A rejected edit stays editable.
                    sync.submit(s, edit);
                }
            }
            Construct(choice) => {
                if let Page::Variant(k) = deck.page {
                    deck.place(s, rig, k, choice, None)
                }
            }
            Move => {
                if let Some(n) = current {
                    deck.place(s, rig, n.kind, 0, Some(n.id))
                }
            }
            Connect(to, relation) => {
                if let Some(n) = current {
                    change = Some(Edit::Connect(Link {
                        from: n.id,
                        to,
                        relation,
                    }))
                }
            }
            EditLink(l) => change = Some(Edit::Disconnect(l)),
            Demolish => {
                if let Some(n) = current {
                    change = Some(Edit::Remove(n.id))
                }
            }
            Name(name) => {
                if let Some(n) = current {
                    change = Some(Edit::Rename(n.id, format!("{name} {:02}", n.id)))
                }
            }
            Note(note) => {
                if let Some(n) = current {
                    change = Some(Edit::Note(n.id, note.into()))
                }
            }
            Background(sky) => change = Some(Edit::Sky(sky)),
            Use(runtime) => {
                deck.runtime = runtime;
                deck.back()
            }
            Run => {
                if let Page::Confirm(action) = deck.page {
                    if deck.pending {
                        sync.show("Waiting for previous request");
                        return;
                    }
                    let subject = if deck.station_scope {
                        None
                    } else {
                        rig.selected
                    };
                    let job = Request {
                        revision: s.revision,
                        subject,
                        action,
                        runtime: deck.runtime,
                    };
                    if sync.online {
                        self.inbox.generate(job)
                    } else if deck.runtime == Runtime::Local && sync.sandbox {
                        if let Ok(b) = s.brief(job) {
                            deck.archive.insert(0, (String::new(), b.report()));
                            deck.reading = Some(deck.archive[0].clone());
                            deck.close();
                            deck.open(Page::Read, s);
                        }
                    } else {
                        sync.show("Station service required")
                    }
                }
            }
            Scope => deck.station_scope = !deck.station_scope,
            Document(i) => {
                if let Some(record) = deck.archive.get(i) {
                    deck.reading = Some(record.clone());
                    deck.open(Page::Read, s);
                }
            }
            Home => {
                rig.home();
                deck.close()
            }
            Labels => rig.labels = !rig.labels,
            FullScreen => {
                use bevy::window::{MonitorSelection, WindowMode};
                self.window.mode = if self.window.mode == WindowMode::Windowed {
                    WindowMode::BorderlessFullscreen(MonitorSelection::Current)
                } else {
                    WindowMode::Windowed
                };
                deck.close();
            }
            Hide => {
                deck.hidden = true;
                deck.close()
            }
            Exit => {
                self.exit.write(AppExit::Success);
            }
        }
        if let Some(edit) = change
            && sync.submit(s, edit)
        {
            deck.close()
        }
    }
    fn input(&mut self, d: &mut Deck, p: &Pad, s: &Station, dt: f32) {
        if d.page == Page::Desk {
            self.work(d, s, p, dt);
            return;
        }
        let f = &mut self.view;
        if f.selected.is_some_and(|id| s.get(id).is_none()) && !self.sync.busy {
            d.close();
            f.selected = s.structures.first().map(|n| n.id);
            f.home();
        }
        if d.page.is_workshop() && d.module_revision != s.revision {
            // A different client may have removed or reordered the modules.
            // Never apply a pending selection to the new occupant of its slot.
            d.module_revision = s.revision;
            d.module_list();
            return;
        }
        if d.page.is_workshop() && self.sync.busy && !p.options && !p.circle {
            return;
        }
        if d.page == Page::NewModule && p.cycle != 0 {
            d.fitting =
                (d.fitting as i32 + p.cycle).rem_euclid(Equipment::ALL.len() as i32) as usize;
        }
        if d.hidden {
            if p.options || p.cross || p.circle || p.triangle || p.square || p.detail {
                d.hidden = false;
                return;
            }
            f.fly(s, p, dt);
            return;
        }
        if p.options {
            if d.page == Page::Place {
                f.home()
            }
            let settings = d.page == Page::Settings;
            d.close();
            if !settings {
                d.open(Page::Settings, s)
            }
            return;
        }
        if d.page != Page::Flight && p.circle {
            if d.page == Page::Place {
                f.home()
            }
            d.back();
            return;
        }
        match d.page {
            Page::Flight => {
                f.fly(s, p, dt);
                if p.detail {
                    d.hidden = true
                }
                if p.square {
                    d.open(Page::Build, s)
                } else if p.triangle {
                    if s.project.is_some() {
                        d.desk.enter(f.selected.filter(|_| !f.overview), s);
                        d.open(Page::Desk, s)
                    } else {
                        d.open(Page::Wheel, s)
                    }
                } else if p.cross {
                    if !f.locked
                        && let Some(id) = f.aim
                    {
                        f.focus(s, id)
                    } else {
                        d.open(Page::Inspect, s)
                    }
                }
            }
            Page::Wheel => d.step_wheel(p, s),
            Page::Place => d.step_place(p, dt, f, s, &mut self.sync),
            Page::Read | Page::Help => {
                d.scroll =
                    (d.scroll + p.y as f32 * 116. - p.left.y * 430. * dt).clamp(0., d.scroll_max);
                if d.page == Page::Read
                    && p.square
                    && let Some((key, _)) = &d.reading
                {
                    if key.is_empty() {
                        self.sync.show("Sandbox reports cannot be exported")
                    } else {
                        self.inbox.export(key)
                    }
                }
                if p.triangle {
                    d.close();
                    if s.project.is_some() {
                        d.desk.enter(None, s);
                        d.open(Page::Desk, s);
                    } else {
                        d.open(Page::Wheel, s);
                    }
                }
            }
            _ => {
                let rows = d.rows(s, f);
                if rows.is_empty() {
                    return;
                }
                let stick = p.left.y.abs() > 0.52;
                let step = if stick && !d.last_stick {
                    -(p.left.y.signum() as i32)
                } else {
                    p.y + p.x
                };
                d.last_stick = stick;
                d.index = (d.index as i32 + step).rem_euclid(rows.len() as i32) as usize;
                if p.cross {
                    self.choose(d, s, rows[d.index].2)
                }
            }
        }
    }
}

fn control(
    mut controls: Controls,
    mut deck: ResMut<Deck>,
    mut preview: ResMut<Preview>,
    pad: Res<Pad>,
    time: Res<Time>,
    city: Res<City>,
) {
    controls.inbox.poll(&mut deck, &city.0, &mut controls.sync);
    if city.0.project.is_some() {
        controls
            .jobs
            .poll(&mut deck, &mut controls.sync, time.delta_secs());
    }
    controls.input(&mut deck, &pad, &city.0, time.delta_secs().min(0.06));
    let mut next = Preview::default();
    deck.update_preview(&mut next, &city.0);
    if deck.page == Page::Desk && deck.desk.panel.reader.is_none() {
        if pad.lift > 0.12
            && let Some((owner, i)) = deck.desk.bay(&city.0)
            && let Some(node) = city.0.get(owner)
        {
            next.workshop = Some(crate::scene::Workshop {
                owner,
                modules: node.modules.clone(),
                selected: Some(i),
            });
        } else {
            next.diagram = Some(deck.desk.diagram(&city.0));
            next.diagram_left = deck.desk.panel.tab.diagram_left();
        }
    }
    if deck.page.is_workshop()
        && let Some(node) = controls.view.selected.and_then(|id| city.0.get(id))
    {
        next.workshop = Some(deck.workshop(node));
    }
    if *preview != next {
        *preview = next
    }
}

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct DeckInput;

pub struct DeckPlugin;
impl Plugin for DeckPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Deck>()
            .insert_non_send_resource(jobs::Jobs::default())
            .insert_non_send_resource(crate::voice::Microphone::default())
            .insert_non_send_resource(Inbox::default())
            .add_systems(Update, control.in_set(DeckInput));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_blank_project_offers_each_runnable_service_once() {
        let mut city = Station::workspace();
        let mut d = Deck::default();
        d.open(Page::Build, &city);
        let rows = d.rows(&city, &Flight::default());
        assert_eq!(rows.len(), 5);
        assert!(matches!(rows[0].2, Choice::Dock(Role::Api)));
        city.apply(station::Command {
            revision: 0,
            edit: Edit::Dock(Role::Api),
        })
        .unwrap();
        let rows = d.rows(&city, &Flight::default());
        assert!(matches!(rows[0].2, Choice::Dock(Role::Web)));
        assert!(!rows.iter().any(|r| matches!(r.2, Choice::Dock(Role::Api))));
    }
    #[test]
    fn show_the_matching_manual_for_a_project_or_sandbox() {
        let mut d = Deck::default();
        for (s, label) in [
            (Station::workspace(), "Workbench guide"),
            (Station::default(), "Flight manual"),
        ] {
            d.open(Page::Settings, &s);
            assert!(
                d.rows(&s, &Flight::default())
                    .iter()
                    .any(|r| r.0 == label && matches!(r.2, Choice::Open(Page::Help)))
            );
        }
    }
    #[test]
    fn radial_selection_requires_intent() {
        let mut d = Deck::default();
        let city = Station::default();
        d.open(Page::Wheel, &city);
        d.step_wheel(
            &Pad {
                triangle_released: true,
                ..default()
            },
            &city,
        );
        assert_eq!(d.page, Page::Wheel);
        d.step_wheel(
            &Pad {
                right: Vec2::NEG_Y,
                ..default()
            },
            &city,
        );
        d.step_wheel(
            &Pad {
                triangle_released: true,
                ..default()
            },
            &city,
        );
        assert_eq!(d.page, Page::Confirm(Action::Audit));
    }
    #[test]
    fn players_can_reverse_a_route_or_build_without_one() {
        let city = Station::default();
        let mut d = Deck::default();
        d.place(&city, &mut Flight::default(), Kind::Database, 0, None);
        let draft = d.placement.as_mut().unwrap();
        let route = draft.attachment().unwrap();
        assert_eq!(route.relation, Relation::Reads);
        assert_eq!(route.link(10).from, 1);
        draft.change_route(&Pad {
            square: true,
            ..default()
        });
        assert_eq!(draft.attachment().unwrap().link(10).from, 10);
        for _ in 0..3 {
            draft.change_route(&Pad {
                triangle: true,
                ..default()
            });
        }
        assert!(draft.attachment().is_none());
        d.place(&city, &mut Flight::default(), Kind::Backend, 0, Some(1));
        assert!(d.placement.unwrap().attachment().is_none());
    }
    #[test]
    fn a_full_docking_axis_does_not_force_a_new_service_inside_its_owner() {
        let mut city = Station::default();
        city.structures.truncate(1);
        city.links.clear();
        let sites = city.ports(1, Kind::Database, None).unwrap();
        for site in sites {
            city.apply(station::Command {
                revision: city.revision,
                edit: Edit::Add(Kind::Database, "Redis".into(), site),
            })
            .unwrap();
        }
        assert!(
            city.next_port(1, Kind::Database, None, [0.; 3], 1)
                .is_none()
        );
        let mut d = Deck::default();
        d.place(&city, &mut Flight::default(), Kind::Database, 1, None);
        let mut preview = Preview::default();
        d.update_preview(&mut preview, &city);
        assert!(preview.placement.unwrap().valid);
    }

    #[test]
    fn placement_preview_is_disposable() {
        let city = Station::default();
        let mut rig = Flight::default();
        let mut d = Deck::default();
        let mut p = Preview::default();
        d.place(&city, &mut rig, Kind::Database, 0, None);
        d.update_preview(&mut p, &city);
        assert!(p.placement.unwrap().valid);
        d.back();
        d.update_preview(&mut p, &city);
        assert!(p.placement.is_none());
        assert_eq!(city.revision, 0);
    }
}
