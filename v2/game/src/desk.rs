mod actions;
mod cameras;
mod chrome;
mod comms;
mod inspector;
mod keys;
mod menus;
mod palette;
mod panels;
use panels::{Panels, Side};
mod radio;
mod report;
mod review;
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
enum Panel {
    #[default]
    Properties,
    Emma,
    Fleet,
}

pub struct Desk {
    panel: Panel,
    comms: comms::Comms,
    review: review::Review,
    report: report::Report,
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
    last_field: Option<(Id, u64)>,
    form_error: String,
    music: f32,
    effects: f32,
    panels: Panels,
    cameras: cameras::Cameras,
    search: String,
    folded: [bool; 3],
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
            panel: Panel::Properties,
            comms: Default::default(),
            review: Default::default(),
            report: Default::default(),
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
            last_field: None,
            form_error: String::new(),
            music: 0.24,
            effects: 0.55,
            panels: Default::default(),
            cameras: Default::default(),
            search: String::new(),
            folded: [false; 3],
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
fn quantity(count: usize, noun: &str) -> String {
    format!("{count} {noun}{}", if count == 1 { "" } else { "s" })
}
fn counts(nodes: usize, links: usize) -> String {
    format!(
        "{}  ·  {}",
        quantity(nodes, "node"),
        quantity(links, "link")
    )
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
    fn inspect(&mut self, panel: Panel) {
        self.panel = panel;
        self.panels.show(Side::Inspector);
    }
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
        self.tool = Tool::Select;
        self.audio.cue(Cue::Servo);
    }
    fn show(&mut self, ui: &mut Ui, pad: &mut Pad) {
        self.panels.width = ui.max_rect().width();
        let editing = self.gesture.active()
            || self.menu.is_some()
            || matches!(self.dialog, Some(Dialog::Name(_) | Dialog::Delete(_)))
            || self.dialog == Some(Dialog::Plan) && !self.repeating();
        for event in self.net.poll(&mut self.book, self.time, editing) {
            match event {
                editor::net::Event::Loaded => self.comms.reloaded(),
                editor::net::Event::Archive(name, source) => self.transfer.release(&name, source),
                editor::net::Event::Notice(s) => {
                    self.audio.cue(Cue::Confirm);
                    self.show_notice(s)
                }
                editor::net::Event::Error(s) => {
                    self.audio.cue(Cue::Cancel);
                    if matches!(self.dialog, Some(Dialog::Report(_))) {
                        self.form_error = s.clone();
                    }
                    self.show_notice(s)
                }
                editor::net::Event::Tool(token, result) if token.starts_with("source:") => {
                    self.source_received(&token, result)
                }
                editor::net::Event::Run(_) => self.audio.cue(Cue::Confirm),
                editor::net::Event::Tool(token, result) => self.tool_reply(token, result),
            }
        }
        self.poll_voice(ui.ctx());
        for outcome in self.transfer.poll() {
            match outcome {
                Ok(crate::transfer::Event::Imported(project)) => {
                    self.gesture.cancel(&mut self.book);
                    self.dialog = None;
                    let r = self.book.add_project(project);
                    self.done(r);
                }
                Ok(crate::transfer::Event::Saved(name)) => {
                    self.show_notice(format!("Exported {name}"))
                }
                Err(e) => self.show_notice(e),
            }
        }
        if ui.input(|i| i.key_pressed(Key::F3)) {
            self.toggle_voice(crate::voice::Mode::Dictate, ui.ctx())
        }
        if ui.input(|i| i.key_pressed(Key::F4)) {
            self.toggle_voice(crate::voice::Mode::Emma, ui.ctx())
        }
        self.keys(ui.ctx());
        let full = ui.max_rect();
        let w = full.width();
        let h = full.height();
        let (left, right) = self.panels.sizes(self.panel);
        let drawing = right < w;
        let area = Rect::from_min_max(pos2(left, 104.), pos2(w - right, h - 40.));
        if drawing {
            self.frame_page(area);
        } else {
            self.gesture.cancel(&mut self.book);
        }
        pad.canvas = Some(if drawing && self.dialog.is_none() && self.menu.is_none() {
            area
        } else {
            Rect::NOTHING
        });
        for action in pad.actions.drain(..) {
            match action {
                PadAction::Emma => self.toggle_voice(crate::voice::Mode::Emma, ui.ctx()),
                PadAction::Dictate => self.toggle_voice(crate::voice::Mode::Dictate, ui.ctx()),
                _ if self.dialog.is_some() || !drawing => continue,
                PadAction::Fit => self.cameras.explicit = true,
                PadAction::Zoom(k) => self.view.zoom(k, area.center()),
                PadAction::Pan(x, y) => self.view.center += vec2(x, y) / self.view.scale,
                PadAction::Previous | PadAction::Next => {
                    self.gesture.cancel(&mut self.book);
                    self.book.adjacent(if matches!(action, PadAction::Next) {
                        1
                    } else {
                        -1
                    });
                }
                PadAction::Help => self.act(Act::Help),
                PadAction::Quick => {
                    self.menu = Some((Menu::Quick, area.center() - vec2(110., 150.)))
                }
            }
        }
        let p = ui.painter().clone();
        self.header(ui, w);
        self.toolbar(ui, w);
        if left > 0. {
            self.palette(ui, rect(0., 104., left, h - 104.));
        }
        if right > 0. {
            self.inspector(ui, rect(w - right, 104., right, h - 104.));
        }
        if drawing {
            self.frame_page(area);
            self.canvas(ui, area);
            self.tabs(ui, area);
        }
        let area = if area.width() < 350. { full } else { area };
        if self.until > self.time {
            let width = (area.width() - 20.).clamp(180., 520.);
            let mut job = egui::text::LayoutJob::simple_singleline(
                self.notice.clone(),
                FontId::proportional(13.),
                AMBER,
            );
            job.wrap.max_width = width - 24.;
            job.wrap.max_rows = 3;
            job.wrap.break_anywhere = true;
            let g = p.layout_job(job);
            let toast = Rect::from_center_size(
                area.center_bottom() - vec2(0., g.size().y / 2. + 25.),
                vec2(width, g.size().y + 18.),
            );
            p.rect_filled(toast, 6., PANEL);
            outline(&p, toast, AMBER, 6.);
            p.galley(toast.center() - g.size() * 0.5, g, AMBER);
        }
        self.popup(ui.ctx());
        self.dialogs(ui.ctx());
        if ui.input(|i| i.pointer.any_click()) {
            self.audio.cue(Cue::Select)
        }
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
        self.view
            .operations(&p, self.book.page(), &self.net.runs, self.time as f32);
        if self.dialog.is_some() || self.menu.is_some() {
            return;
        }
        if let Tool::Place(k) = self.tool
            && let Some(pt) = ui.ctx().pointer_hover_pos().filter(|p| area.contains(*p))
            && !ui.input(|i| i.pointer.any_down())
        {
            self.ghost(ui.ctx(), k, pt);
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
