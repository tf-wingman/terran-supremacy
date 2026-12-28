mod actions;
mod cameras;
mod captain;
mod charts;
mod chrome;
mod command;
mod comms;
mod hangar;
mod helm;
mod inspector;
mod keys;
mod menus;
mod mission;
mod palette;
mod panels;
mod preferences;
use panels::{Panels, Side};
mod radar;
mod radio;
mod report;
mod review;
mod skin;
mod wheel;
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
    pad_active: bool,
    pad_snap: bool,
    haptics: crate::controller::haptics::Haptics,
    vibration: bool,
    helm: helm::Helm,
    wheel: wheel::Wheel,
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
    companion: captain::Companion,
    tool: Tool,
    gesture: Gesture,
    transfer: Transfer,
    dialog: Option<Dialog>,
    menu: Option<(Menu, Pos2)>,
    field: String,
    need_focus: bool,
    last_field: Option<(Id, u64)>,
    form_error: String,
    preferences: Option<preferences::Settings>,
    soundtrack: usize,
    music: f32,
    effects: f32,
    panels: Panels,
    cameras: cameras::Cameras,
    search: String,
    focus_search: bool,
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
            pad_active: false,
            pad_snap: false,
            haptics: Default::default(),
            vibration: true,
            helm: Default::default(),
            wheel: Default::default(),
            panel: Panel::Properties,
            comms: Default::default(),
            review: Default::default(),
            report: Default::default(),
            net: Default::default(),
            art: None,
            view: View {
                grid: false,
                ..Default::default()
            },
            audio: Default::default(),
            avatar: Default::default(),
            companion: Default::default(),
            tool: Tool::Select,
            gesture: Default::default(),
            transfer: Default::default(),
            dialog: None,
            menu: None,
            field: String::new(),
            need_focus: false,
            last_field: None,
            form_error: String::new(),
            preferences: None,
            soundtrack: 0,
            music: crate::audio::DEFAULT_VOLUME[0],
            effects: crate::audio::DEFAULT_VOLUME[1],
            panels: Default::default(),
            cameras: Default::default(),
            search: String::new(),
            focus_search: false,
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
    mut rumble: bevy::prelude::MessageWriter<bevy::input::gamepad::GamepadRumbleRequest>,
) -> bevy::prelude::Result {
    let ctx = contexts.ctx_mut()?;
    if desk.art.is_none() {
        desk.art = Some(Art::init(ctx));
        desk.load_settings();
        // Start the native score on arrival. Browsers resume their audio
        // context on the first gesture. Neither path opens a microphone.
        #[cfg(not(target_arch = "wasm32"))]
        desk.audio.unlock();
        return Ok(());
    }
    desk.time = ctx.input(|i| i.time);
    if ctx.input(|i| {
        i.pointer.any_pressed()
            || i.events
                .iter()
                .any(|e| matches!(e, Event::Key { pressed: true, .. }))
    }) || !pad.actions.is_empty()
    {
        desk.audio.unlock();
    }
    egui::CentralPanel::default()
        .frame(Frame::NONE.fill(DEEP))
        .show(ctx, |ui| desk.show(ui, &mut pad));
    let (enabled, now) = (desk.vibration, desk.time);
    desk.haptics
        .flush(pad.confirming, enabled, now, &mut rumble);
    if !ctx.input(|i| i.pointer.any_down()) {
        desk.save_settings();
    }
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
impl Desk {
    fn inspect(&mut self, panel: Panel) {
        self.panel = panel;
        self.comms.focus_entry = panel == Panel::Emma;
        self.panels.show(Side::Inspector);
    }
    fn toggle_dossier(&mut self, panel: Panel) {
        if self.panels.visible(Side::Inspector) && self.panel == panel {
            self.panels.close();
        } else {
            self.inspect(panel);
        }
        self.audio.cue(Cue::Servo);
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
        self.pad_active = pad.using_gamepad();
        self.pad_snap = pad.steering();
        self.panels.width = ui.max_rect().width();
        let editing = self.gesture.active()
            || self.ordering()
            || self.wheel.open()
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
                editor::net::Event::Run(id) => {
                    use station::fleet::Phase;
                    let cue = match self.net.runs.iter().find(|r| r.id == id).map(|r| r.phase) {
                        Some(Phase::Planning | Phase::Building) => Cue::Assign,
                        Some(Phase::Complete) => Cue::Complete,
                        Some(Phase::Failed) => Cue::Alert,
                        _ => Cue::Confirm,
                    };
                    self.audio.cue(cue);
                }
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
        if keys::tapped(ui.ctx(), Key::F3) {
            self.toggle_voice(crate::voice::Mode::Dictate, ui.ctx())
        }
        if keys::tapped(ui.ctx(), Key::F4) {
            self.toggle_voice(crate::voice::Mode::Emma, ui.ctx())
        }
        if self.comms.focus_entry && self.panels.visible(Side::Inspector) && self.dialog.is_none() {
            ui.memory_mut(|m| m.request_focus(Id::new("message")));
        }
        self.check_order(ui.ctx(), pad);
        self.keys(ui.ctx());
        self.flight_controls(ui.ctx());
        let full = ui.max_rect();
        self.frame_page(full);
        let blocked = !self.pad_snap
            && ui
                .ctx()
                .pointer_latest_pos()
                .is_some_and(|pt| self.panels.blocks(pt));
        let drawing =
            self.dialog.is_none() && self.menu.is_none() && !self.wheel.open() && !blocked;
        pad.canvas = Some(if drawing { full } else { Rect::NOTHING });
        pad.precise = self.tool != Tool::Select || self.gesture.active();
        for action in std::mem::take(&mut pad.actions) {
            if self.order_command(action) {
                continue;
            }
            match action {
                PadAction::Emma => self.toggle_voice(crate::voice::Mode::Emma, ui.ctx()),
                PadAction::Dictate => self.toggle_voice(crate::voice::Mode::Dictate, ui.ctx()),
                PadAction::Help => {
                    if self.dialog.is_none() && self.menu.is_none() && !self.wheel.open() {
                        self.toggle_menu(Menu::Command, full.min);
                    }
                }
                PadAction::Pointer(free) => {
                    self.show_notice(if free {
                        "Precision cursor   ·   L3 to target ships"
                    } else {
                        "Targeting ships   ·   L3 for cursor"
                    });
                    self.audio.cue(Cue::Servo);
                }
                _ if !drawing
                    || self.dialog.is_some()
                    || self.menu.is_some()
                    || self.wheel.open() =>
                {
                    continue;
                }
                PadAction::Step(direction) => self.steer(direction),
                PadAction::Activate => self.activate_target(),
                PadAction::Back => self.pad_back(ui.ctx()),
                PadAction::Orders(quick) => self.launch_wheel(quick, self.station_focus()),
                PadAction::Fit => self.cameras.explicit = true,
                PadAction::Zoom(k) => {
                    let at = if self.pad_snap {
                        self.station_focus()
                    } else {
                        pad.reticle().unwrap_or(full.center())
                    };
                    self.view.zoom(k, at)
                }
                PadAction::Pan(x, y) => self.view.center += vec2(x, y) / self.view.scale,
                PadAction::Previous | PadAction::Next => {
                    let step = if matches!(action, PadAction::Next) {
                        1
                    } else {
                        -1
                    };
                    if self.pad_snap && self.book.single().is_some() {
                        self.cycle_bridge(step);
                    } else {
                        self.gesture.cancel(&mut self.book);
                        self.book.adjacent(step);
                        self.audio.cue(Cue::Servo);
                    }
                }
                PadAction::Quick => self.launch_wheel(true, pad.reticle().unwrap_or(full.center())),
            }
        }
        self.frame_page(full);
        self.order_mouse(ui.ctx(), blocked);
        self.canvas(ui, full, blocked || self.flying());
        if !matches!(self.menu, Some((Menu::Command, _))) {
            self.hud(ui, full);
        }
        self.notice_banner(ui.painter(), full);
        if self.menu.is_none() && self.dialog.is_none() {
            self.show_wheel(ui.ctx(), pad);
        } else {
            self.wheel.close();
            pad.dial.clear();
            pad.wheel = false;
        }
        self.popup(ui.ctx());
        self.dialogs(ui.ctx());
        pad.deck = self.menu.is_some() || self.dialog.is_some_and(Dialog::uses_deck);
        pad.manual = self.dialog == Some(Dialog::Help);
        pad.positioning = self.positioning();
        pad.station = (self.dialog.is_none()
            && self.menu.is_none()
            && !self.gesture.active()
            && self.tool == Tool::Select
            && !self.panels.visible(Side::Shapes)
            && (!self.panels.visible(Side::Inspector) || self.panel == Panel::Properties))
            .then(|| self.station_focus());
        if ui.input(|i| i.pointer.any_click()) {
            self.audio.cue(Cue::Select)
        }
    }

    fn canvas(&mut self, ui: &mut Ui, area: Rect, blocked: bool) {
        let hover = ui
            .ctx()
            .pointer_latest_pos()
            .filter(|q| !blocked && area.contains(*q))
            .and_then(|pt| self.view.hit(self.book.page(), pt));
        let p = ui.painter().with_clip_rect(area);
        let inspected = if self.panel == Panel::Properties && self.panels.visible(Side::Inspector) {
            self.book.single()
        } else {
            None
        };
        let flight = self.flight_mode();
        self.view.target = if flight && !self.ordering() {
            self.bridge_destination().or_else(|| self.book.single())
        } else {
            None
        };
        self.view.note_context(inspected, &self.panels.hits);
        self.view.draw(
            &p,
            self.art.as_ref().unwrap(),
            self.helm
                .moving_preview()
                .unwrap_or_else(|| self.book.page()),
            if self.ordering() {
                &[]
            } else {
                &self.book.selection
            },
            if flight { None } else { hover },
            self.time as f32,
        );
        self.view
            .operations(&p, self.book.page(), &self.net.runs, self.time as f32);
        if self.dialog.is_some() || self.menu.is_some() || self.wheel.open() {
            return;
        }
        if self.ordering() {
            self.draw_order(&p);
            return;
        }
        if !blocked
            && let Tool::Place(k) = self.tool
            && let Some(pt) = ui.ctx().pointer_hover_pos().filter(|p| area.contains(*p))
            && !ui.input(|i| i.pointer.any_down())
        {
            self.ghost(ui.ctx(), k, pt);
        }
        let pan = ui.ctx().pointer_latest_pos().map_or(0., |pt| {
            ((pt.x - area.center().x) * 1.6 / area.width()).clamp(-1., 1.)
        });
        for event in
            self.gesture
                .frame_masked(ui, &mut self.view, &mut self.book, &mut self.tool, blocked)
        {
            match event {
                DragEvent::Error(e) => self.show_notice(e),
                DragEvent::Context(pt) => self.launch_wheel(false, pt),
                DragEvent::Detail(page) => self.open(page),
                DragEvent::Rename(id) => self.dialog(Dialog::Name(Name::Item(id))),
                DragEvent::Placed => self.audio.cue_at(Cue::Deploy, pan),
                DragEvent::Connected => self.audio.cue_at(Cue::Connect, pan),
                DragEvent::Selected => self.audio.cue(Cue::Select),
                DragEvent::Moved => self.audio.cue_at(Cue::Servo, pan),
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
