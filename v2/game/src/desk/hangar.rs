//! Click to arm construction, drag to deploy, or double-click to find a
//! free berth near the camera. The sloped bays match the hulls on the map.
use super::*;
use editor::icons::Icon;
use skin::*;

const SYSTEM: [Kind; 10] = [
    Kind::User,
    Kind::App,
    Kind::Server,
    Kind::Database,
    Kind::Cloud,
    Kind::External,
    Kind::Queue,
    Kind::Cache,
    Kind::Worker,
    Kind::Note,
];
const SKETCH: [Kind; 10] = [
    Kind::Rectangle,
    Kind::Ellipse,
    Kind::Decision,
    Kind::Text,
    Kind::Note,
    Kind::Server,
    Kind::App,
    Kind::Database,
    Kind::User,
    Kind::Cloud,
];

impl Desk {
    pub(super) fn hangar(&mut self, ui: &mut Ui, full: Rect, scale: f32) {
        let s = scale
            .min(full.width() / 435.)
            .min(full.height() / 465.)
            .max(0.58);
        let bottom = full.bottom() - 41. * scale;
        let p = ui.painter().clone();
        let compact = full.height() < 490. || full.width() < 720.;
        let expanded = self.panels.build.unwrap_or(!compact);
        let y = bottom - if expanded { 142. * s } else { 30. * s };
        let tab = rect(0., y, 67. * s, 28. * s);
        if self.flight_key(ui, tab, Icon::Library, "Toggle construction bays", expanded) {
            self.panels.build = Some(!expanded);
            self.audio.cue(Cue::Servo);
        }
        for (i, label) in ["SHIPS", "SHAPES"].into_iter().enumerate() {
            let r = rect((66. + 101. * i as f32) * s, y, 110. * s, 28. * s);
            self.panels.claim(r);
            let resp = target(
                ui,
                r.shrink2(vec2(5. * s, 0.)),
                ("hangar", i),
                if i == 0 {
                    "Fleet construction"
                } else {
                    "Diagram shapes"
                },
            );
            let active = expanded && self.panels.general == (i == 1);
            blade(&p, r, 11. * s, active, resp.hovered());
            title(
                &p,
                r.center(),
                A::CENTER_CENTER,
                label,
                13.5 * s,
                if active { WHITE } else { ICE },
            );
            if resp.clicked() {
                self.panels.general = i == 1;
                self.panels.build = Some(true);
                self.audio.cue(Cue::Servo);
            }
        }
        let search = rect(275. * s, y, 38. * s, 28. * s);
        if self.flight_key(
            ui,
            search,
            Icon::Search,
            "Find ships by role  ·  B",
            self.panels.visible(Side::Shapes),
        ) {
            self.act(Act::Left);
            if self.panels.visible(Side::Shapes) {
                ui.memory_mut(|m| m.request_focus(Id::new("shape search")))
            }
        }
        if !expanded {
            return;
        }
        let kinds = if self.panels.general { SKETCH } else { SYSTEM };
        let mut deploy = None;
        let mut armed = None;
        for (slot, kind) in kinds.into_iter().enumerate() {
            let row = slot / 5;
            let col = slot % 5;
            let x = (17. + (1 - row) as f32 * 17. + col as f32 * 63.) * s;
            let hit = rect(x, y + (31. + row as f32 * 55.) * s, 62. * s, 53. * s);
            self.panels.claim(hit);
            let resp = ui
                .interact(
                    hit,
                    ui.make_persistent_id(("bay", slot)),
                    Sense::click_and_drag() - Sense::focusable_noninteractive(),
                )
                .on_hover_cursor(CursorIcon::Grab)
                .on_hover_text(format!("{}   ·   Click or drag to place", kind.name()));
            let on = self.tool == Tool::Place(kind);
            let hot = resp.hovered() || resp.dragged();
            let cell = hit.expand2(vec2(8. * s, 0.));
            blade(&p, cell, 17. * s, on, hot);
            let lift =
                ui.ctx()
                    .animate_bool_with_time(resp.id.with("lit"), hot && self.view.motion, 0.12);
            let center = cell.center() - vec2(0., lift * 4. * s);
            if self.panels.general || self.view.flat || kind == Kind::Note {
                let now = if self.view.flat || self.panels.general {
                    WHITE
                } else {
                    GOLD
                };
                conventional(
                    &p,
                    kind,
                    Rect::from_center_size(center, vec2(30., 23.) * s),
                    now,
                    ink(31, 59, 74, 255),
                );
            } else {
                p.circle_filled(center, 21. * s, ink(54, 131, 158, 42));
                self.art.as_ref().unwrap().ship(
                    &p,
                    kind,
                    Rect::from_center_size(center, Vec2::splat((48. + 5. * lift) * s)),
                );
            }
            if resp.double_clicked() {
                deploy = Some((kind, None));
            } else if resp.clicked() {
                armed = Some(if on { Tool::Select } else { Tool::Place(kind) });
            }
            if let Some(pt) = resp
                .interact_pointer_pos()
                .filter(|pt| self.view.area.contains(*pt) && !self.panels.blocks(*pt))
            {
                if resp.dragged() {
                    self.ghost(ui.ctx(), kind, pt);
                }
                if resp.drag_stopped() {
                    deploy = Some((kind, Some(self.view.world(pt))))
                }
            }
        }
        let field = rect(0., y + 31. * s, 349. * s, 110. * s);
        self.panels.claim(field);
        if let Some(tool) = armed {
            self.act(Act::Tool(tool));
            self.audio.cue(Cue::Step);
        }
        if let Some((kind, world)) = deploy
            && world.is_none_or(|q| !field.contains(self.view.at(q)))
        {
            let q = world.unwrap_or_else(|| palette::free_center(&self.book, &self.view, kind));
            self.insert(kind, q);
        }
    }
}
