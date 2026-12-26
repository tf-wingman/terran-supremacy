mod actions;
mod keys;
mod menus;
use crate::transfer::{Format, Transfer};
use crate::{
    audio::{Audio, Cue},
    avatar::Avatar,
    controller::{Pad, PadAction},
};
use actions::{Act, Dialog, Menu, Name};
use bevy::prelude::{NonSendMut, ResMut};
use bevy_egui::{
    EguiContexts,
    egui::{self, Align2 as A, Color32 as C, *},
};
use editor::gesture::{Event as DragEvent, Gesture, Tool};
use editor::{art::*, book::Book, canvas::View};
use station::{Id as KeyId, Kind, Node};

pub struct Desk {
    art: Option<Art>,
    book: Book,
    net: editor::net::Net,
    view: View,
    audio: Audio,
    avatar: Avatar,
    tool: Tool,
    gesture: Gesture,
    transfer: Transfer,
    dialog: Option<Dialog>,
    menu: Option<(Menu, Pos2)>,
    field: String,
    need_focus: bool,
    form_error: String,
    music: f32,
    effects: f32,
    library_open: bool,
    inspector_open: bool,
    fit: bool,
    search: String,
    notice: String,
    until: f64,
    time: f64,
    mute: bool,
}
impl Default for Desk {
    fn default() -> Self {
        let mut book = Book::new(station::examples::library());
        book.selection = vec![book.page().nodes[2].id];
        Self {
            book,
            net: Default::default(),
            art: None,
            view: View::default(),
            audio: Default::default(),
            avatar: Default::default(),
            tool: Tool::Select,
            gesture: Default::default(),
            transfer: Default::default(),
            dialog: None,
            menu: None,
            field: String::new(),
            need_focus: false,
            form_error: String::new(),
            music: 0.24,
            effects: 0.55,
            library_open: true,
            inspector_open: true,
            fit: true,
            search: String::new(),
            notice: String::new(),
            until: 0.,
            time: 0.,
            mute: false,
        }
    }
}

pub fn frame(
    mut contexts: EguiContexts,
    mut desk: NonSendMut<Desk>,
    mut pad: ResMut<Pad>,
) -> bevy::prelude::Result {
    let ctx = contexts.ctx_mut()?;
    if desk.art.is_none() {
        desk.art = Some(Art::init(ctx));
        return Ok(());
    }
    desk.time = ctx.input(|i| i.time);
    if ctx.input(|i| i.pointer.any_pressed() || i.keys_down.len() == 1) {
        desk.audio.unlock();
    }
    egui::CentralPanel::default()
        .frame(Frame::NONE.fill(DEEP))
        .show(ctx, |ui| desk.show(ui, &mut pad));
    Ok(())
}
fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(pos2(x, y), vec2(w, h))
}
fn button(ui: &mut Ui, r: Rect, label: &str, on: bool) -> bool {
    let resp = ui
        .interact(
            r,
            ui.make_persistent_id((label, r.min.x as i32, r.min.y as i32)),
            Sense::click(),
        )
        .on_hover_cursor(CursorIcon::PointingHand);
    if on || resp.hovered() {
        ui.painter()
            .rect_filled(r, 5., if on { C::from_rgb(25, 61, 87) } else { LINE });
    }
    text(
        ui.painter(),
        r.center(),
        A::CENTER_CENTER,
        label,
        14.,
        if on { BLUE } else { FG },
    );
    resp.clicked()
}

impl Desk {
    fn done(&mut self, result: Result<(), String>) {
        if let Err(e) = result {
            self.show_notice(e)
        }
    }
    fn show_notice(&mut self, s: impl Into<String>) {
        self.notice = s.into();
        self.until = self.time + 3.5;
    }
    fn open(&mut self, id: KeyId) {
        self.gesture.cancel(&mut self.book);
        self.book.open(id);
        self.fit = true;

        self.tool = Tool::Select;
        self.audio.cue(Cue::Servo);
    }
    fn show(&mut self, ui: &mut Ui, pad: &mut Pad) {
        for event in self.net.poll(
            &mut self.book,
            self.time,
            self.gesture.active()
                || self.menu.is_some()
                || matches!(self.dialog, Some(Dialog::Name(_) | Dialog::Delete(_))),
        ) {
            match event {
                editor::net::Event::Loaded => self.fit = true,
                editor::net::Event::Notice(s) | editor::net::Event::Error(s) => self.show_notice(s),
                _ => {}
            }
        }
        for outcome in self.transfer.poll() {
            match outcome {
                Ok(crate::transfer::Event::Imported(project)) => {
                    let r = self.book.add_project(project);
                    self.done(r);
                    self.fit = true
                }
                Ok(crate::transfer::Event::Saved(name)) => {
                    self.show_notice(format!("Exported {name}"))
                }
                Err(e) => self.show_notice(e),
            }
        }
        self.keys(ui.ctx());
        let full = ui.max_rect();
        let w = full.width();
        let h = full.height();
        let left = if !self.library_open || w < 580. {
            0.
        } else if w >= 1000. {
            210.
        } else {
            155.
        };
        let right = if self.inspector_open && w >= 910. {
            278.
        } else {
            0.
        };
        let area = Rect::from_min_max(pos2(left, 104.), pos2(w - right, h - 40.));
        pad.canvas = Some(area);
        if area.size() != self.view.area.size() {
            self.fit = true;
        }
        self.view.area = area;
        if self.fit {
            self.view.fit(self.book.page());
            self.fit = false;
        }
        if self.dialog.is_some() {
            pad.canvas = Some(Rect::NOTHING)
        }
        for action in pad.actions.drain(..) {
            match action {
                PadAction::Fit => self.fit = true,
                PadAction::Zoom(k) => self.view.zoom(k, area.center()),
                PadAction::Pan(x, y) => self.view.center += vec2(x, y) / self.view.scale,
                PadAction::Previous | PadAction::Next => {
                    self.gesture.cancel(&mut self.book);
                    self.book.adjacent(if matches!(action, PadAction::Next) {
                        1
                    } else {
                        -1
                    });
                    self.fit = true;
                }
                PadAction::Help => self.act(Act::Help),
                PadAction::Quick => {
                    self.menu = Some((Menu::Quick, area.center() - vec2(110., 150.)))
                }
                _ => {}
            }
        }
        let p = ui.painter().clone();
        p.rect_filled(rect(0., 0., w, 60.), 0., PANEL);
        logo(&p, rect(17., 8., 43., 43.));
        title(&p, pos2(70., 20.), A::LEFT_CENTER, "TERRAN", 20., FG);
        title(&p, pos2(71., 40.), A::LEFT_CENTER, "SUPREMACY", 13., AMBER);
        line(&p, pos2(left, 10.), pos2(left, 50.), LINE, 1.);
        let project = self.book.project().name.clone();
        text(
            &p,
            pos2(w - 300., 30.),
            A::RIGHT_CENTER,
            self.net.status(),
            14.,
            MINT,
        );
        if button(
            ui,
            rect(left + 8., 10., 183., 40.),
            &format!("{}   ▾", shorten(&project, 20)),
            false,
        ) {
            let ix = self
                .book
                .data
                .projects
                .iter()
                .position(|p| p.id == self.book.project().id)
                .unwrap();
            self.open(
                self.book.data.projects[(ix + 1) % self.book.data.projects.len()].diagrams[0].id,
            );
        }
        if button(
            ui,
            rect(left + 192., 12., 123., 36.),
            "+  New diagram",
            false,
        ) {
            let r = self.book.add_page(
                station::Diagram::new(format!(
                    "Diagram {}",
                    self.book.project().diagrams.len() + 1
                )),
                None,
            );
            self.done(r);
            self.fit = true;
        }
        if button(
            ui,
            rect(w - 266., 13., 100., 34.),
            if self.mute { "Sound off" } else { "Sound on" },
            false,
        ) {
            self.mute = !self.mute;
            if self.mute {
                self.audio.volume(0., 0.)
            } else {
                self.audio.volume(0.24, 0.55)
            }
        }
        let locked = self.book.page().locked;
        if button(
            ui,
            rect(w - 155., 12., 138., 36.),
            if locked {
                "Unlock diagram"
            } else {
                "Lock diagram"
            },
            locked,
        ) {
            let r = self.book.lock(true, !locked);
            self.done(r);
        }
        p.rect_filled(rect(0., 60., w, 44.), 0., RAISED);
        for (i, (t, s)) in [
            (Tool::Select, "Select"),
            (Tool::Hand, "Pan"),
            (Tool::Connect, "Connect"),
            (Tool::Place(Kind::Text), "Text"),
            (Tool::Place(Kind::Note), "Note"),
        ]
        .into_iter()
        .enumerate()
        {
            if button(
                ui,
                rect(10. + i as f32 * 78., 66., 76., 32.),
                s,
                t == self.tool,
            ) {
                self.tool = t;
                self.gesture.cancel(&mut self.book)
            }
        }
        for (i, name) in ["Undo", "Redo", "Delete", "Fit view"]
            .into_iter()
            .enumerate()
        {
            if button(ui, rect(416. + 70. * i as f32, 66., 68., 32.), name, false) {
                let result = match i {
                    0 => self.book.undo(false),
                    1 => self.book.undo(true),
                    2 => self.book.delete(),
                    _ => {
                        self.fit = true;
                        Ok(())
                    }
                };
                self.done(result)
            }
        }
        if button(ui, rect(w - 213., 66., 95., 32.), "Diagram", self.view.flat) {
            self.view.flat = true
        }
        if button(
            ui,
            rect(w - 115., 66., 100., 32.),
            "Orbit view",
            !self.view.flat,
        ) {
            self.view.flat = false
        }
        if left > 0. {
            self.palette(ui, rect(0., 104., left, h - 104.));
        }
        if right > 0. {
            self.inspector(ui, rect(w - right, 104., right, h - 104.));
        }
        self.canvas(ui, area);
        let mut x = area.left() + 6.;
        for (id, s) in self
            .book
            .project()
            .diagrams
            .iter()
            .map(|d| (d.id, d.name.clone()))
            .collect::<Vec<_>>()
        {
            let width = (s.len() as f32 * 7. + 30.).clamp(94., 170.);
            if x + width > area.right() - 130. {
                break;
            }
            let active = self.book.page().id == id;
            if active {
                line(&p, pos2(x, h - 39.), pos2(x + width, h - 39.), BLUE, 2.)
            }
            if button(ui, rect(x, h - 36., width, 33.), &shorten(&s, 20), active) {
                self.open(id)
            }
            x += width + 2.;
        }
        text(
            &p,
            pos2(area.right() - 56., h - 20.),
            A::CENTER_CENTER,
            format!("{:.0}%", self.view.scale * 100.),
            13.,
            MUTED,
        );
        if self.until > self.time {
            let toast = Rect::from_center_size(
                area.center_bottom() - vec2(0., 32.),
                vec2(area.width().min(520.), 34.),
            );
            p.rect_filled(toast, 6., PANEL);
            outline(&p, toast, AMBER, 6.);
            text(
                &p,
                toast.center(),
                A::CENTER_CENTER,
                &self.notice,
                13.,
                AMBER,
            );
        }
        self.popup(ui.ctx());
        self.dialogs(ui.ctx());
        if ui.input(|i| i.pointer.any_click()) {
            self.audio.cue(Cue::Select)
        }
    }

    fn palette(&mut self, ui: &mut Ui, r: Rect) {
        let p = ui.painter().clone();
        p.rect_filled(r, 0., PANEL);
        let x = r.left();
        let mut y = r.top() + 14.;
        ui.put(
            rect(x + 12., y, r.width() - 24., 32.),
            TextEdit::singleline(&mut self.search)
                .hint_text("Search shapes")
                .margin(vec2(10., 6.)),
        );
        y += 56.;
        for (heading, shapes, cols) in [
            (
                "GENERAL",
                vec![
                    Kind::Rectangle,
                    Kind::Ellipse,
                    Kind::Decision,
                    Kind::Database,
                    Kind::User,
                    Kind::Cloud,
                    Kind::Text,
                    Kind::Note,
                ],
                4,
            ),
            ("SYSTEMS", Kind::ALL[..9].to_vec(), 3),
        ] {
            title(&p, pos2(x + 16., y), A::LEFT_CENTER, heading, 13., MUTED);
            y += 19.;
            let size = (r.width() - 14.) / cols as f32;
            let height = if cols == 4 { 47. } else { 76. };
            let mut count = 0;
            for kind in shapes {
                if !kind
                    .name()
                    .to_lowercase()
                    .contains(&self.search.to_lowercase())
                {
                    continue;
                }
                let cell = rect(
                    x + 7. + (count % cols) as f32 * size,
                    y + (count / cols) as f32 * height,
                    size,
                    height,
                );
                count += 1;
                let resp = ui
                    .interact(
                        cell,
                        ui.make_persistent_id((heading, kind as u8)),
                        Sense::click_and_drag(),
                    )
                    .on_hover_cursor(CursorIcon::Grab)
                    .on_hover_text(kind.name());
                if resp.hovered() || self.tool == Tool::Place(kind) {
                    p.rect_filled(cell.shrink(1.), 4., LINE);
                }
                if cols == 3 {
                    let ship =
                        Rect::from_center_size(cell.center() - vec2(0., 9.), vec2(size - 10., 47.));
                    self.art.as_ref().unwrap().ship(&p, kind, ship);
                    text(
                        &p,
                        cell.center_bottom() - vec2(0., 6.),
                        A::CENTER_BOTTOM,
                        kind.name(),
                        12.,
                        FG,
                    );
                } else {
                    conventional(
                        &p,
                        kind,
                        Rect::from_center_size(cell.center(), vec2(26., 21.)),
                        FG,
                        RAISED,
                    )
                }
                if resp.clicked() {
                    self.tool = Tool::Place(kind)
                }
                if resp.dragged()
                    && let Some(pt) = resp.interact_pointer_pos()
                {
                    self.art.as_ref().unwrap().ship(
                        &ui.ctx().debug_painter(),
                        kind,
                        Rect::from_center_size(pt, vec2(95., 75.)),
                    )
                }
                if resp.drag_stopped()
                    && let Some(pt) = resp.interact_pointer_pos()
                    && self.view.area.contains(pt)
                {
                    self.place(kind, pt);
                }
            }
            y += ((count + cols - 1) / cols) as f32 * height + 28.;
            line(&p, pos2(x, y - 15.), pos2(r.right(), y - 15.), LINE, 1.);
        }
        title(
            &p,
            pos2(x + 16., y + 4.),
            A::LEFT_CENTER,
            "DIAGRAMS",
            13.,
            MUTED,
        );
        y += 26.;
        for (id, name) in self
            .book
            .project()
            .diagrams
            .iter()
            .map(|d| (d.id, d.name.clone()))
            .collect::<Vec<_>>()
        {
            if button(
                ui,
                rect(x + 10., y, r.width() - 20., 34.),
                &shorten(&name, 21),
                id == self.book.page().id,
            ) {
                self.open(id)
            }
            y += 36.;
        }
    }

    fn inspector(&mut self, ui: &mut Ui, r: Rect) {
        let p = ui.painter().clone();
        p.rect_filled(r, 0., PANEL);
        let x = r.left() + 18.;
        let w = r.width() - 36.;
        let y = r.top() + 24.;
        title(&p, pos2(x, y), A::LEFT_CENTER, "Properties", 19., FG);
        let id = self.book.single();
        let editable = !self.book.page().locked && !id.is_some_and(|i| self.book.page().locked(i));
        let mut edit = self.book.page().clone();
        let mut changed = false;
        ui.add_enabled_ui(editable, |ui| {
            let mut field = |label: &str, s: &mut String, offset: f32, multi: bool| {
                text(&p, pos2(x, y + offset), A::LEFT_CENTER, label, 13., MUTED);
                let widget = if multi {
                    TextEdit::multiline(s)
                } else {
                    TextEdit::singleline(s)
                };
                let control = rect(x, y + offset + 15., w, if multi { 117. } else { 34. });
                if ui
                    .put(control, widget.margin(vec2(9., 7.)).id_salt((id, label)))
                    .changed()
                {
                    changed = true;
                }
            };
            if let Some(n) = edit.nodes.iter_mut().find(|n| Some(n.id) == id) {
                title(
                    &p,
                    pos2(r.right() - 18., y),
                    A::RIGHT_CENTER,
                    n.kind.name(),
                    14.,
                    BLUE,
                );
                field("Label", &mut n.label, 48., false);
                field("Technology", &mut n.stack, 121., false);
                field("Notes", &mut n.note, 194., true);
            } else if let Some(e) = edit.links.iter_mut().find(|l| Some(l.id) == id) {
                field("Connection", &mut e.label, 48., false);
                field("Notes", &mut e.note, 121., true);
            } else {
                field("Diagram name", &mut edit.name, 48., false)
            }
        });
        if changed {
            let res = self.book.edit(|b| *b.page_mut() = edit);
            self.done(res)
        }
        if let Some(id) = id {
            let locked = self.book.page().locked(id);
            if button(
                ui,
                rect(x, y + 345., w, 34.),
                if locked {
                    "Unlock selection"
                } else {
                    "Lock selection"
                },
                locked,
            ) {
                let result = self.book.lock(false, !locked);
                self.done(result);
            }
            if let Some(page) = self.book.page().node(id).and_then(|n| n.detail)
                && button(
                    ui,
                    rect(x, y + 387., w, 34.),
                    "Open detail diagram  →",
                    true,
                )
            {
                self.open(page)
            }
        }
        let top = r.bottom() - 116.;
        line(&p, pos2(r.left(), top), pos2(r.right(), top), LINE, 1.);
        self.avatar.paint(
            &p,
            rect(x, top + 16., 82., 82.),
            self.time as f32,
            self.audio.level(),
            self.audio.listening(),
        );
        title(
            &p,
            pos2(x + 96., top + 42.),
            A::LEFT_CENTER,
            "Captain Emma",
            18.,
            FG,
        );
        text(
            &p,
            pos2(x + 96., top + 66.),
            A::LEFT_CENTER,
            "Fleet coordinator",
            13.,
            MUTED,
        );
    }
    fn place(&mut self, k: Kind, point: Pos2) {
        let q = self.view.world(point);
        let r = self.book.add(Node::new(k, q.x, q.y));
        self.done(r);
        self.tool = Tool::Select;
        self.audio.cue(Cue::Dock);
    }
    fn canvas(&mut self, ui: &mut Ui, area: Rect) {
        let hover = ui
            .ctx()
            .pointer_latest_pos()
            .filter(|q| area.contains(*q))
            .and_then(|pt| self.view.hit(self.book.page(), pt));
        let p = ui.painter().with_clip_rect(area);
        self.view.draw(
            &p,
            self.art.as_ref().unwrap(),
            self.book.page(),
            &self.book.selection,
            hover,
            self.time as f32,
        );
        if self.dialog.is_some() || self.menu.is_some() {
            return;
        }
        for event in self
            .gesture
            .frame(ui, &mut self.view, &mut self.book, &mut self.tool)
        {
            match event {
                DragEvent::Error(e) => self.show_notice(e),
                DragEvent::Context(pt) => self.menu = Some((Menu::Context, pt)),
                DragEvent::Rename(id) => self.dialog(Dialog::Name(Name::Item(id))),
                DragEvent::Placed | DragEvent::Connected => self.audio.cue(Cue::Dock),
                DragEvent::Selected => self.audio.cue(Cue::Select),
                DragEvent::Moved => self.audio.cue(Cue::Servo),
            }
        }
    }
}

pub fn drops(
    mut events: bevy::prelude::MessageReader<bevy::window::FileDragAndDrop>,
    mut desk: NonSendMut<Desk>,
) {
    for event in events.read() {
        if let bevy::window::FileDragAndDrop::DroppedFile { path_buf, .. } = event {
            #[cfg(not(target_arch = "wasm32"))]
            desk.transfer.dropped(path_buf.clone());
            #[cfg(target_arch = "wasm32")]
            let _ = (&mut desk, path_buf);
        }
    }
}
