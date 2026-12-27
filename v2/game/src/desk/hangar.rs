//! Click to arm construction, drag to deploy, or double-click to find a
//! free berth near the camera. The sloped bays match the hulls on the map.
use super::*;
use editor::icons::Icon;
use skin::*;
use station::LinkKind;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(super) enum Bay {
    #[default]
    Ships,
    Logic,
    Shapes,
    Links,
}

const LOGIC: [Kind; 10] = [
    Kind::Process,
    Kind::Gateway,
    Kind::Model,
    Kind::Bucket,
    Kind::Wallet,
    Kind::Success,
    Kind::Failure,
    Kind::Table,
    Kind::Lifeline,
    Kind::Decision,
];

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
    Kind::Frame,
    Kind::Phase,
    Kind::Table,
    Kind::Lifeline,
    Kind::Process,
];

impl Desk {
    pub(super) fn hangar(&mut self, ui: &mut Ui, full: Rect, scale: f32) {
        let s = scale
            .min(full.width() / 435.)
            .min(full.height() / 465.)
            .max(0.58);
        let bottom = full.bottom() - 41. * scale;
        let p = ui.painter().clone();
        let expanded = self.panels.bays_open(full);
        let y = bottom - if expanded { 142. * s } else { 30. * s };
        let tab = rect(0., y, 47. * s, 28. * s);
        if self.flight_key(ui, tab, Icon::Library, "Toggle construction bays", false) {
            self.panels.build = Some(!expanded);
            self.audio.cue(Cue::Servo);
        }
        for (i, (bay, label, tip)) in [
            (Bay::Ships, "SHIPS", "Fleet construction"),
            (
                Bay::Logic,
                "LOGIC",
                "Processes, gateways, models, storage, outcomes and data",
            ),
            (
                Bay::Shapes,
                "SHAPES",
                "Boundaries, annotations and diagram shapes",
            ),
            (Bay::Links, "LINKS", "Choose a connection type"),
        ]
        .into_iter()
        .enumerate()
        {
            let r = rect((45. + 67. * i as f32) * s, y, 76. * s, 28. * s);
            self.panels.claim(r);
            let resp = target(ui, r.shrink2(vec2(5. * s, 0.)), ("hangar", i), tip);
            let active = expanded && self.panels.bay == bay;
            blade(&p, r, 11. * s, active, resp.hovered());
            title(
                &p,
                r.center(),
                A::CENTER_CENTER,
                label,
                12.5 * s,
                if active { WHITE } else { ICE },
            );
            if resp.clicked() {
                self.panels.bay = bay;
                self.panels.build = Some(true);
                self.audio.cue(Cue::Servo);
            }
        }
        let search = rect(318. * s, y, 35. * s, 28. * s);
        if self.flight_key(
            ui,
            search,
            Icon::Search,
            "Find ships by role  ·  B",
            self.panels.visible(Side::Shapes),
        ) {
            self.act(Act::Left);
        }
        if !expanded {
            return;
        }
        let general = self.panels.bay == Bay::Shapes;
        let kinds = match self.panels.bay {
            Bay::Ships => SYSTEM,
            Bay::Logic => LOGIC,
            Bay::Shapes => SKETCH,
            Bay::Links => return self.links_bay(ui, y, s),
        };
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
            if general || self.view.flat || !kind.ship() {
                let now = if self.view.flat || general {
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
            self.insert(kind, world);
        }
    }
}

impl Desk {
    fn links_bay(&mut self, ui: &mut Ui, top: f32, s: f32) {
        let p = ui.painter().clone();
        self.panels
            .claim(rect(0., top + 31. * s, 349. * s, 110. * s));
        for (i, kind) in LinkKind::ALL.into_iter().enumerate() {
            let row = i / 3;
            let col = i % 3;
            let x = (16. + (1 - row) as f32 * 16. + col as f32 * 105.) * s;
            let hit = rect(x, top + (31. + row as f32 * 55.) * s, 104. * s, 53. * s);
            let hint = match kind {
                LinkKind::Bridge => {
                    "Physical connection · drag between two ports on one ship for a loop"
                }
                LinkKind::Signal => "Dashed arrow · event or asynchronous handoff",
                LinkKind::Reference => "Dashed line · relates two items without a direction",
                LinkKind::Relationship => "Database relationship · edit either end with E",
                LinkKind::Message => "Sequence message · pick a row on each lifeline",
                LinkKind::Reply => "Dashed return · pick a row on each lifeline",
            };
            let response = target(ui, hit, ("wire", kind), hint);
            let active = self.tool == Tool::Connect && self.gesture.connector == kind;
            blade(
                &p,
                hit.expand2(vec2(8. * s, 0.)),
                16. * s,
                active,
                response.hovered(),
            );
            let c = if active {
                WHITE
            } else {
                match kind {
                    LinkKind::Relationship | LinkKind::Reply => MINT,
                    LinkKind::Reference => MUTED,
                    LinkKind::Signal => color(5),
                    _ => ICE,
                }
            };
            let center = hit.center() - vec2(-2., 8.) * s;
            let a = center - vec2(27., 0.) * s;
            let b = center + vec2(27., 0.) * s;
            if kind.dashed() {
                p.extend(Shape::dashed_line(
                    &[a, b],
                    Stroke::new(2. * s, c),
                    6. * s,
                    3. * s,
                ));
            } else {
                if kind == LinkKind::Bridge {
                    line(&p, a, b, STEEL, 7. * s);
                    line(&p, a, b, DEEP, 5. * s);
                }
                line(&p, a, b, c, 2. * s);
            }
            if kind == LinkKind::Relationship {
                for x in [6., 11.] {
                    let q = a + vec2(x, 0.) * s;
                    line(&p, q - vec2(0., 6.) * s, q + vec2(0., 6.) * s, c, 1.7 * s);
                }
                for y in [-7., 7.] {
                    line(&p, b - vec2(11., 0.) * s, b + vec2(0., y) * s, c, 1.7 * s);
                }
                p.circle(
                    b - vec2(17., 0.) * s,
                    3.4 * s,
                    DEEP,
                    Stroke::new(1.65 * s, c),
                );
            } else if kind != LinkKind::Reference {
                arrow(&p, b, Vec2::RIGHT, 10. * s, c);
            }
            title(
                &p,
                hit.center() + vec2(-3., 11.) * s,
                A::CENTER_CENTER,
                kind.name(),
                13. * s,
                WHITE,
            );
            if response.clicked() {
                self.act(Act::Tool(if active { Tool::Select } else { Tool::Connect }));
                if !active {
                    self.gesture.connector = kind;
                }
                self.audio.cue(Cue::Step);
            }
        }
    }
}

#[test]
fn every_component_is_available_directly_from_a_construction_bay() {
    for k in Kind::ALL {
        assert!(
            SYSTEM.contains(&k) || SKETCH.contains(&k) || LOGIC.contains(&k),
            "{k:?}"
        );
    }
}
