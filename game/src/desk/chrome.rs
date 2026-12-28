//! A narrow command ribbon, with the orbit chart and flight controls at
//! the opposite corner. Nothing here participates in diagram layout.
use super::*;
use editor::icons::{Icon, glyph};
use skin::*;
use station::fleet::Phase;

impl Desk {
    fn dossier_rect(&self, full: Rect, s: f32) -> Rect {
        let width = if self.panel == Panel::Emma {
            370_f32
        } else {
            336.
        };
        let width = width.min(full.width() - 24.);
        let top = 78. * s;
        let height = (full.height() - top - 52. * s).clamp(
            110.,
            if self.panel == Panel::Properties {
                587.
            } else {
                708.
            },
        );
        let right = rect(full.right() - width - 12., top, width, height);
        if full.width() > 2. * width + 40.
            && self
                .focus_hull()
                .is_some_and(|r| r.expand(23. * s).intersects(right))
        {
            rect(12., top, width, height)
        } else {
            right
        }
    }

    pub(super) fn hud(&mut self, ui: &mut Ui, full: Rect) {
        self.panels.begin();
        if self.panels.quiet {
            self.mic_beacon(ui, full, false);
            return;
        }
        let p = ui.painter().clone();
        let s = self.panels.scale();
        let (w, h) = (full.width(), full.height());
        // Gently darken only the glass at the edges of the view.
        for (a, b, dy) in [
            (full.left_top(), full.right_top(), 101. * s),
            (full.left_bottom(), full.right_bottom(), -126. * s),
        ] {
            let (opaque, clear) = (ink(1, 10, 19, 174), C::TRANSPARENT);
            let (top, base) = if dy > 0. {
                (opaque, clear)
            } else {
                (clear, opaque)
            };
            ramp(&p, &[a, b, b + vec2(0., dy), a + vec2(0., dy)], top, base);
        }
        self.ribbon(ui, w, s);
        let dossier = self
            .panels
            .visible(Side::Inspector)
            .then(|| self.dossier_rect(full, s));
        let covers_bays = dossier.is_some_and(|r| r.left() < 345. * s);
        self.navigation(
            ui,
            full,
            s,
            dossier.is_none_or(|r| r.right() < w - 301. * s),
        );
        if !covers_bays {
            self.mission(ui, full, s);
            if !self.panels.visible(Side::Shapes) && !self.flight_mode() {
                self.hangar(ui, full, s);
            }
        }
        if self.panels.visible(Side::Shapes) {
            let height = (h - 144. * s).clamp(105., 374.);
            let r = rect(12., h - 50. * s - height, 350_f32.min(w - 24.), height);
            self.panels.claim(r);
            self.palette(ui, r);
        }
        if let Some(r) = dossier {
            self.panels.claim(r);
            self.inspector(ui, r);
        }
        self.captain(ui, full, s);
        if !self.ordering() {
            self.destinations(ui, full, s);
        }
    }

    pub(super) fn recovery_needed(&self) -> bool {
        matches!(self.net.status(), "Conflict" | "Save failed" | "Offline")
    }

    fn ribbon(&mut self, ui: &mut Ui, w: f32, s: f32) {
        let p = ui.painter().clone();
        let span = w / s;
        let span_left = (span - if span > 582. { 310. } else { 190. }).clamp(158., 344.);
        let shelf = rect(0., 0., span_left * s, 62. * s);
        self.panels.claim(shelf);
        blade(&p, shelf.expand2(vec2(15. * s, 0.)), 17. * s, false, false);
        let crest = rect(0., 0., 79. * s, 68. * s);
        let resp = target(ui, crest, "command", "Command menu  ·  Esc");
        let emblem = rect(-18. * s, -2., 106. * s, 72. * s);
        blade(&p, emblem, 17. * s, false, resp.hovered());
        let seal = Rect::from_center_size(crest.center() - vec2(2., 1.), Vec2::splat(66. * s));
        p.image(
            self.art.as_ref().unwrap().crest.id(),
            seal,
            Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
            C::WHITE,
        );
        if resp.clicked() {
            self.toggle_menu(Menu::Command, crest.left_bottom());
        }

        let name = rect(87. * s, 2. * s, (span_left - 91.) * s, 30. * s);
        let project = target(ui, name, "project book", "Projects and diagrams  ·  Ctrl+K");
        nameplate(
            &p,
            name.shrink2(vec2(3., 0.)),
            &self.book.project().name.to_uppercase(),
            18. * s,
            if project.hovered() { GOLD } else { WHITE },
        );
        if project.clicked() {
            self.act(Act::Inventory);
        }
        if project.secondary_clicked() {
            self.toggle_menu(Menu::Project, name.left_bottom());
        }
        let mut page = name.translate(vec2(-4., 27.) * s);
        if let Some(previous) = self.previous_page() {
            let back = Rect::from_min_size(page.min, vec2(27., 30.) * s);
            let hint = format!("Back to {}  ·  Alt+Left", previous.name);
            let hit = target(ui, back, "previous diagram", hint);
            glyph(
                &p,
                Icon::Left,
                back.center(),
                21. * s,
                if hit.hovered() { GOLD } else { ICE },
            );
            if hit.clicked() {
                self.act(Act::Previous);
            }
            page.min.x = back.right();
        }
        let hint = format!("{}\nSwitch diagram", self.book.page().name);
        let select = target(ui, page, "current page", hint);
        let on = self.book.project().diagrams[0].id == self.book.page().id;
        glyph(
            &p,
            if self.book.page().locked {
                Icon::Lock
            } else if on {
                Icon::Master
            } else {
                Icon::Page
            },
            page.left_center() + vec2(11. * s, 0.),
            16. * s,
            GOLD,
        );
        nameplate(
            &p,
            page.shrink2(vec2(25. * s, 0.)),
            &self.book.page().name,
            15. * s,
            if select.hovered() { GOLD } else { ICE },
        );
        glyph(
            &p,
            Icon::Chevron,
            page.right_center() - vec2(13. * s, 0.),
            14. * s,
            STEEL,
        );
        if select.clicked() {
            self.toggle_menu(Menu::Pages, page.left_bottom());
        }

        let runs = self
            .net
            .runs
            .iter()
            .filter(|r| r.brief.project_id == self.book.project().id && r.phase.active());
        let reviews = runs.clone().filter(|r| r.phase == Phase::Review).count();
        let busy = runs.count();
        let mut x = span_left + 12.;
        let status = self.net.status();
        let state = match status {
            "Saved" => MINT,
            "Save failed" | "Conflict" | "Offline" => RED,
            _ => GOLD,
        };
        let counters = [
            (
                Icon::Orbit,
                self.book.page().nodes.len().to_string(),
                "Ships and notes",
                ICE,
                0,
            ),
            (
                Icon::Route,
                self.book.page().links.len().to_string(),
                "Connections",
                ICE,
                1,
            ),
            (
                Icon::Lock,
                self.book
                    .page()
                    .ids()
                    .filter(|id| self.book.page().locked(*id))
                    .count()
                    .to_string(),
                "Locked items",
                GOLD,
                2,
            ),
            (
                Icon::Pages,
                format!(
                    "{}/{}",
                    self.book
                        .project()
                        .diagrams
                        .iter()
                        .position(|d| d.id == self.book.page().id)
                        .unwrap_or(0)
                        + 1,
                    self.book.project().diagrams.len()
                ),
                "Diagrams",
                ICE,
                3,
            ),
            (
                Icon::Save,
                status.to_string(),
                if self.recovery_needed() {
                    "Recover unsaved changes"
                } else {
                    "Host synchronization"
                },
                state,
                4,
            ),
        ];
        let limit = span - if span > 582. { 320. } else { 188. };
        if x + 92. < limit {
            let end = (x + 436.).min(limit + 2.);
            let plate = rect((x - 20.) * s, -2., (end - x + 20.) * s, 39. * s);
            blade(&p, plate, 12. * s, false, false);
            self.panels.claim(plate);
        }
        for (icon, value, desc, tint, index) in counters {
            let width = if index == 4 {
                116.
            } else if index == 3 {
                87.
            } else {
                71.
            };
            if x + width > limit || (index != 4 && x + width + 114. > limit) {
                continue;
            }
            let r = rect(x * s, 0., width * s, 36. * s);
            let event = target(ui, r, ("telemetry", index), format!("{desc}  ·  {value}"));
            glyph(&p, icon, r.left_center() + vec2(14. * s, 0.), 18. * s, tint);
            title(
                &p,
                r.left_center() + vec2(31. * s, 0.),
                A::LEFT_CENTER,
                value,
                15. * s,
                if event.hovered() { GOLD } else { WHITE },
            );
            if event.clicked() {
                match index {
                    0 => self.act(Act::Left),
                    1 => self.act(Act::Tool(Tool::Connect)),
                    2 => self.inspect(Panel::Properties),
                    3 => self.toggle_menu(Menu::Pages, r.left_bottom()),
                    _ if self.recovery_needed() => self.act(Act::Recover),
                    _ => self.toggle_menu(Menu::File, r.left_bottom()),
                }
            }
            x += width;
        }
        let tail = rect(w - 53. * s, 0., 53. * s, 44. * s);
        if self.flight_key(ui, tail, Icon::Gear, "View and sound", false) {
            self.act(Act::Settings)
        }
        let fleet = rect(w - 175. * s, 0., 126. * s, 44. * s);
        if self.flight_text(
            ui,
            fleet,
            Icon::Fleet,
            &format!("FLEET  {busy}"),
            "Agent fleet",
            reviews > 0 || self.panel == Panel::Fleet && self.panels.visible(Side::Inspector),
        ) {
            self.toggle_dossier(Panel::Fleet)
        }
        if span > 582. {
            let plan = rect(fleet.left() - 121. * s, 0., 125. * s, 44. * s);
            if self.flight_text(
                ui,
                plan,
                Icon::Plan,
                "PLAN",
                "Request a plan for the selected scope",
                true,
            ) {
                self.new_plan()
            }
        }
    }

    pub(super) fn flight_key(
        &mut self,
        ui: &mut Ui,
        r: Rect,
        icon: Icon,
        tip: &str,
        on: bool,
    ) -> bool {
        self.panels.claim(r);
        let resp = target(ui, r, ("flight", icon, tip), tip);
        let p = ui.painter();
        blade(p, r.expand2(vec2(3., 0.)), 7., on, resp.hovered());
        glyph(
            p,
            icon,
            r.center(),
            (r.height() * 0.56).min(23.),
            if resp.hovered() || on { WHITE } else { ICE },
        );
        resp.clicked()
    }
    pub(super) fn flight_text(
        &mut self,
        ui: &mut Ui,
        r: Rect,
        icon: Icon,
        label: &str,
        tip: &str,
        on: bool,
    ) -> bool {
        self.panels.claim(r);
        let resp = target(ui, r, ("flight", icon, tip), tip);
        let p = ui.painter();
        blade(p, r, 10., on, resp.hovered());
        let c = if on || resp.hovered() { WHITE } else { ICE };
        let icon_size = r.height() * 0.49;
        let gap = r.height() * 0.17;
        let mut job = egui::text::LayoutJob::simple_singleline(
            label.into(),
            font((r.height() * 0.34).clamp(11., 16.)),
            c,
        );
        job.wrap.max_width = r.width() - icon_size - gap - 20.;
        job.wrap.max_rows = 1;
        let text = p.layout_job(job);
        let x = r.center().x - (icon_size + gap + text.size().x) / 2.;
        glyph(
            p,
            icon,
            pos2(x + icon_size / 2., r.center().y),
            icon_size,
            c,
        );
        p.galley(
            pos2(x + icon_size + gap, r.center().y - text.size().y / 2.),
            text,
            c,
        );
        resp.clicked()
    }

    fn navigation(&mut self, ui: &mut Ui, full: Rect, s: f32, visible: bool) {
        let (w, h) = (full.width(), full.height());
        if let Some(r) = panels::radar_rect(full, s)
            && visible
        {
            self.panels.radar = Some(r);
            if radar::radar(
                ui,
                r,
                &mut self.view,
                self.helm
                    .moving_preview()
                    .unwrap_or_else(|| self.book.page()),
                &self.book.selection,
                &self.net.runs,
                self.time as f32,
            ) {
                self.audio.cue_at(Cue::Servo, 0.7);
            }
            let width = 86. * s;
            let label = rect(r.center().x - width * 0.5, h - 27. * s, width, 26. * s);
            self.panels.claim(label);
            let fit = target(ui, label, "chart scale", "Frame all ships  ·  F");
            blade(ui.painter(), label, 8., false, fit.hovered());
            title(
                ui.painter(),
                label.center(),
                A::CENTER_CENTER,
                format!("{:.0}%", self.view.scale * 100.),
                13. * s,
                WHITE,
            );
            if fit.clicked() {
                self.act(Act::Fit);
            }
        }
        if self.flight_mode() {
            self.flight_strip(ui, full, s);
            return;
        }
        if visible && h > 430. {
            let n = 37. * s;
            for (i, (icon, tip, action, on)) in [
                (
                    Icon::Search,
                    "Focus selection or return  ·  Z",
                    Act::Focus,
                    false,
                ),
                (Icon::Plus, "Zoom in  ·  +", Act::Zoom(1.25), false),
                (Icon::Fit, "Fit to screen  ·  F", Act::Fit, false),
                (Icon::Minus, "Zoom out  ·  -", Act::Zoom(0.8), false),
                (
                    if self.view.flat {
                        Icon::Orbit
                    } else {
                        Icon::Grid
                    },
                    "Switch orbit and diagram view  ·  M",
                    if self.view.flat {
                        Act::Orbit
                    } else {
                        Act::Diagram
                    },
                    self.view.flat,
                ),
                (
                    if self.view.motion {
                        Icon::Pause
                    } else {
                        Icon::Play
                    },
                    "Toggle orbital motion",
                    Act::Motion,
                    !self.view.motion,
                ),
                (
                    if self.mute { Icon::Mute } else { Icon::Volume },
                    "Toggle sound",
                    Act::Settings,
                    self.mute,
                ),
            ]
            .into_iter()
            .enumerate()
            {
                let r = rect(w - n - 1., h - (7 - i) as f32 * (n + 2.), n, n);
                if self.flight_key(ui, r, icon, tip, on) {
                    if action == Act::Settings {
                        self.mute ^= true;
                        self.apply_mix()
                    } else {
                        self.act(action)
                    }
                }
            }
        }
        self.tool_belt(ui, full, s);
    }
    fn tool_belt(&mut self, ui: &mut Ui, full: Rect, s: f32) {
        let h = full.height();
        let n = (full.width() / 10.).min(46. * s);
        for (i, (action, icon, tip)) in [
            (Act::Tool(Tool::Select), Icon::Select, "Select  ·  V"),
            (Act::Tool(Tool::Hand), Icon::Hand, "Pan  ·  H"),
            (Act::Tool(Tool::Connect), Icon::Link, "Connect  ·  C"),
            (
                Act::Tool(Tool::Place(Kind::Note)),
                Icon::Note,
                "Place note  ·  N",
            ),
            (Act::Undo, Icon::Undo, "Undo  ·  Ctrl+Z"),
            (Act::Redo, Icon::Redo, "Redo  ·  Ctrl+Shift+Z"),
            (Act::Right, Icon::Inspector, "Details  ·  E"),
        ]
        .into_iter()
        .enumerate()
        {
            let at = rect(n * (i as f32), h - 38. * s, n - 2., 37. * s);
            let active = match action {
                Act::Tool(t) => t == self.tool,
                Act::Left => self.panels.visible(Side::Shapes),
                Act::Right => {
                    self.panels.visible(Side::Inspector) && self.panel == Panel::Properties
                }
                _ => false,
            };
            if self.flight_key(ui, at, icon, tip, active) {
                if action == Act::Right {
                    self.toggle_dossier(Panel::Properties)
                } else {
                    self.act(action)
                }
            }
        }
        if full.width() > 500. {
            let r = rect(7. * n, h - 38. * s, n - 2., 37. * s);
            if self.flight_key(ui, r, Icon::Layout, "Arrange ships", false) {
                self.toggle_menu(Menu::Arrange, r.left_top())
            }
        }
        if full.width() > 500. {
            let r = rect(8. * n, h - 38. * s, n - 2., 37. * s);
            if self.flight_key(ui, r, Icon::More, "More editing tools", false) {
                self.toggle_menu(Menu::Edit, r.left_top())
            }
        }
        // Make both ways into flight mode discoverable on a laptop before
        // the first key or gamepad press. Keep short screens clear for radar.
        let x = 9. * n;
        let right = self.panels.radar.map_or(full.right(), |r| r.left());
        if x + 127. * s < right {
            let r = rect(x - 2., h - 38. * s, 126. * s, 37. * s);
            if self.flight_text(
                ui,
                r,
                Icon::Orbit,
                "Q   ORDERS",
                "Quick orders  ·  Aim with the mouse or arrow keys and press Enter",
                false,
            ) {
                self.launch_wheel(true, self.station_focus());
            }
        }
        if x + 257. * s < right && !self.book.page().nodes.is_empty() {
            let r = rect(x + 116. * s, h - 38. * s, 140. * s, 37. * s);
            if self.flight_text(ui, r, Icon::Controller, "TAB   TARGET",
                "Cycle targets  ·  Arrows select ships, R opens actions, L3 toggles the controller cursor", false)
            {
                self.act(Act::Tool(Tool::Select));
                self.panels.close();
                self.helm.keyboard = true;
                self.cycle_target(1);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn opening_ship_details_leaves_the_selected_ship_and_arm_controls_clear() {
        let mut d = Desk::default();
        for (w, h) in [(1280., 720.), (1707., 960.)] {
            d.panels.width = w;
            let screen = rect(0., 0., w, h);
            d.frame_page(screen);
            let camera = (d.view.scale, d.view.center);
            let s = d.panels.scale();
            for i in 0..d.book.page().nodes.len() {
                d.book.selection = vec![d.book.page().nodes[i].id];
                d.inspect(Panel::Properties);
                let r = d.dossier_rect(screen, s);
                assert!(!r.intersects(d.focus_hull().unwrap()));
                assert!(r.bottom() < h - 38. * s);
                assert_eq!(camera, (d.view.scale, d.view.center));
            }
        }
    }
}
