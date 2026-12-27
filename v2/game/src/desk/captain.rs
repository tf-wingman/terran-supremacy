//! Emma is projected over the map. Her station follows the current object
//! until dragged to a preferred position. No captain portrait is baked into
//! the inspector or any other instrument.
use super::*;
use crate::voice::Mode;
use editor::icons::{Icon, glyph};
use skin::*;
mod intercom;

#[derive(Default)]
pub(super) struct Companion {
    pinned: Option<Pos2>,
    current: Option<Pos2>,
}

fn clamp_origin(screen: Rect, size: Vec2, q: Pos2) -> Pos2 {
    q.clamp(screen.min, (screen.max - size).max(screen.min))
}

fn overlap(a: Rect, b: Rect) -> f32 {
    let r = a.intersect(b);
    if r.is_positive() { r.area() } else { 0. }
}

/// Use the gap below the fleet ribbon on compact screens. With the
/// instruments down (or in the command deck), the corner itself is free.
fn live_mic(
    mode: Option<Mode>,
    screen: Rect,
    ribbon: bool,
    s: f32,
) -> Option<(Mode, Rect, &'static str)> {
    let mode = mode?;
    let caption = match mode {
        Mode::Emma => "Stop Emma mic   F4",
        Mode::Dictate => "Stop dictation   F3",
        Mode::Text => return None,
    };
    let top = if ribbon { 46. } else { 12. };
    let r = Rect::from_min_size(
        screen.right_top() + vec2(-176., top) * s,
        vec2(168., 30.) * s,
    );
    Some((mode, r, caption))
}

impl Desk {
    pub(super) fn mic_beacon(&mut self, ui: &mut Ui, screen: Rect, ribbon: bool) {
        let s = self.panels.scale();
        let Some((mode, r, caption)) = live_mic(self.comms.voice.mode(), screen, ribbon, s) else {
            return;
        };
        // The command deck consumes all input and keeps the previous HUD
        // hit regions intact for the first frame after it closes.
        if !matches!(self.menu, Some((Menu::Command, _))) {
            self.panels.claim(r);
        }
        let hit = target(ui, r, "stop active microphone", "Stop microphone");
        let p = ui.painter();
        blade(p, r, 7. * s, true, hit.hovered());
        glyph(
            p,
            Icon::Stop,
            r.left_center() + vec2(21., 0.) * s,
            15. * s,
            WHITE,
        );
        title(
            p,
            r.left_center() + vec2(36., 0.) * s,
            A::LEFT_CENTER,
            caption,
            13.5 * s,
            WHITE,
        );
        if hit.clicked() {
            self.toggle_voice(mode, ui.ctx());
        }
    }

    pub(super) fn focus_hull(&self) -> Option<Rect> {
        let d = self.book.page();
        let id = self.book.single()?;
        if let Some(n) = d.node(id) {
            Some(self.view.rect(n))
        } else {
            self.view
                .link_handle(d, d.link(id)?)
                .map(|p| Rect::from_center_size(p, vec2(60., 20.)))
        }
    }

    fn berth(&self, screen: Rect, size: Vec2, s: f32) -> Pos2 {
        let clamp = |pt| clamp_origin(screen, size, pt);
        let (w, h) = (size.x, size.y);
        let starboard = screen.right() - w - 19. * s;
        let dock = clamp(pos2(starboard, screen.center().y - h * 0.57));
        let top = screen.top() + 18. * s;
        let focus = self
            .focus_hull()
            .filter(|r| screen.contains(r.center()) && self.tool == Tool::Select);
        let a = focus.unwrap_or(Rect::from_center_size(dock + size * 0.5, Vec2::ZERO));
        let off = 26. * s;
        let mut candidates = vec![];
        if focus.is_some() {
            candidates.extend([
                pos2(a.center().x + 20. * s, a.top() - h - 50. * s),
                pos2(a.center().x - w - 20. * s, a.top() - h - 50. * s),
                pos2(a.right() + off, a.center().y - h + 36. * s),
                pos2(a.left() - w - off, a.center().y - h + 36. * s),
                // At close range a bridge often leaves the hull horizontally.
                // Give the full plate a berth just below that lane on either side.
                pos2(a.left() - w - off, a.center().y + 17. * s),
                pos2(a.right() + off, a.center().y + 17. * s),
                pos2(a.right() + off, a.center().y - h * 0.52),
                pos2(a.left() - w - off, a.center().y - h * 0.52),
                pos2(a.center().x - w * 0.5, a.top() - h - 51. * s),
                pos2(a.center().x - w * 0.5, a.bottom() + 38. * s),
                pos2(a.right() + off, a.bottom() + 15. * s),
                pos2(a.left() - w - off, a.bottom() + 15. * s),
            ]);
        }
        candidates.extend([
            dock,
            pos2(starboard, top),
            pos2(screen.left() + 8., dock.y),
            pos2(screen.center().x - w * 0.5, top),
        ]);
        if self.panels.visible(Side::Inspector) {
            candidates.push(pos2(screen.right() - w - 390., top));
        }
        let mut best = (f32::INFINITY, dock);
        for (i, pt) in candidates.into_iter().enumerate() {
            let at = clamp(pt);
            let r = Rect::from_min_size(at, size);
            let body = r.shrink2(vec2(11. * s, 1.));
            let mut score = i as f32 * 340. + at.distance(pt) * 4.;
            for &hit in &self.panels.hits {
                score += overlap(r, hit) * 18.;
            }
            if let Some(radar) = self.panels.radar {
                score += overlap(r, radar.shrink(23. * s)) * 7.;
            }
            if let Some(f) = focus {
                score += overlap(r, f.expand(15. * s)) * 80.;
            }
            if score >= best.0 {
                continue;
            }
            // Account for the full width of the nameplate, including its
            // corners. A short protocol such as SQL can fit under one bevel.
            score += self.view.labels_in(r.expand(6. * s)) * 17.;
            for n in &self.book.page().nodes {
                let hull = self.view.rect(n).expand2(vec2(10., 26.) * s);
                score += overlap(body, hull) * 5.;
                if score >= best.0 {
                    break;
                }
            }
            if score < best.0 {
                best = (score, at);
            }
        }
        best.1
    }

    fn captain_site(&self, bounds: Rect, size: Vec2, s: f32) -> Pos2 {
        // A manually positioned projection stays pinned across navigation.
        // Temporarily yield to an open dossier or search until it closes.
        if let Some(origin) = self.companion.pinned {
            let pinned = clamp_origin(bounds, size, origin);
            let r = Rect::from_min_size(pinned, size);
            if !self
                .panels
                .hits
                .iter()
                .any(|hit| hit.height() > 86. * s && hit.intersects(r))
            {
                return pinned;
            }
        }
        if let Some(p) = self
            .companion
            .current
            .filter(|_| self.gesture.active() || self.flying())
        {
            return clamp_origin(bounds, size, p);
        }
        self.berth(bounds, size, s)
    }

    pub(super) fn captain(&mut self, ui: &mut Ui, screen: Rect, scale: f32) {
        let current = self.comms.voice.mode();
        let speaking = self.audio.level();
        let tint = match current {
            Some(Mode::Dictate) => GOLD,
            Some(Mode::Emma) => MINT,
            _ => ICE,
        };
        let small = screen.width() < 770. || screen.height() < 515.;
        let s = if small { scale * 0.88 } else { scale };
        let selected = !self.book.selection.is_empty() && self.tool == Tool::Select && !small;
        let base = if selected { 86. } else { 40. };
        let width = 232. * s;
        let portrait = if small { 105. * s } else { 182. * s };
        let size = vec2(width, portrait * 0.845 + base * s);
        let bounds = screen.shrink2(vec2(9., 7.));
        if small && self.panels.visible(Side::Inspector) || bounds.height() < size.y + 35. {
            self.mic_beacon(ui, screen, true);
            return;
        }
        let origin = self.captain_site(bounds, size, s);
        self.companion.current = Some(origin);
        let p = ui.painter().clone();
        let foot = Rect::from_min_size(origin + vec2(0., size.y - base * s), vec2(width, base * s));
        let center = foot.center_top() - vec2(0., portrait * 0.345);
        let avatar = Rect::from_center_size(center, Vec2::splat(portrait));
        let face = avatar.shrink2(vec2(avatar.width() * 0.18, avatar.height() * 0.08));
        let interactive = Rect::from_min_max(face.left_top(), pos2(face.right(), foot.top()));
        self.panels.claim(interactive);
        self.panels.claim(foot);
        let touch = ui
            .interact(
                interactive,
                ui.make_persistent_id("floating captain"),
                Sense::click_and_drag() - Sense::focusable_noninteractive(),
            )
            .on_hover_cursor(CursorIcon::Grab)
            .on_hover_text(
                "Message Emma   ·   Drag to reposition   ·   Right-click to follow selection",
            );
        if touch.dragged() {
            self.companion.pinned = Some(clamp_origin(bounds, size, origin + touch.drag_delta()));
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        } else if touch.secondary_clicked() {
            self.companion.pinned = None;
            self.audio.cue(Cue::Servo);
        } else if touch.clicked() {
            self.toggle_dossier(Panel::Emma);
        }
        let light = if touch.hovered() { 0.08 } else { 0.033 } + speaking * 0.17;
        for (n, a) in [(1., 0.62), (0.8, 0.64), (0.61, 0.85)] {
            p.circle_filled(center, portrait * n * 0.49, tint.gamma_multiply(light * a));
        }
        let bob = if self.view.motion {
            (self.time as f32 * 1.7).sin() * 1.6 * s
        } else {
            0.
        };
        self.avatar.set_brightness(self.audio.brightness());
        self.avatar.floating(
            &p,
            avatar.translate(vec2(0., bob)),
            self.time as f32,
            speaking,
            self.audio.listening(),
        );
        self.channel(ui, foot, s, tint, current);
        if selected {
            self.contact(ui, foot, s);
        }
    }

    fn channel(&mut self, ui: &mut Ui, foot: Rect, s: f32, tint: C, current: Option<Mode>) {
        let p = ui.painter().clone();
        plate(&p, foot, 9. * s, tint);
        let bar = rect(foot.left() + 5. * s, foot.top(), 141. * s, 40. * s);
        let name = target(
            ui,
            bar,
            "open communications",
            "Open communications with Emma",
        );
        let new_reply = self.comms.unread && matches!(current, Some(Mode::Text) | None);
        let status = if new_reply {
            "New reply".to_string()
        } else if current == Some(Mode::Dictate) {
            self.dictation_label()
        } else if current.is_some() || self.comms.voice.status() != "Off" {
            self.comms.voice.status().to_string()
        } else {
            "Fleet command".to_string()
        };
        let caption = bar.shrink2(vec2(9. * s, 0.));
        nameplate(
            &p,
            caption.translate(vec2(0., -6. * s)),
            "CAPT. EMMA",
            14.5 * s,
            if name.hovered() { GOLD } else { WHITE },
        );
        let led = caption.left_center() + vec2(2., 9. * s);
        let signal = if new_reply { GOLD } else { tint };
        if new_reply {
            glyph(
                &p,
                Icon::Chat,
                caption.right_center() + vec2(-9., 0.) * s,
                17. * s,
                GOLD,
            );
        }
        p.circle_filled(led, 2.5 * s, signal);
        text(
            &p,
            led + vec2(7. * s, 0.),
            A::LEFT_CENTER,
            shorten(&status, 19),
            11.5 * s,
            signal,
        );
        if name.clicked() {
            self.toggle_dossier(Panel::Emma)
        }
        for (i, (mode, icon, tip)) in [
            (
                Mode::Dictate,
                Icon::Mic,
                "Dictate to a field or note  ·  F3",
            ),
            (Mode::Emma, Icon::Headset, "Talk with Emma  ·  F4"),
        ]
        .into_iter()
        .enumerate()
        {
            let cell = rect(
                foot.right() - (86. - 41. * i as f32) * s,
                foot.top() + 4. * s,
                39. * s,
                32. * s,
            );
            let on = current == Some(mode);
            let press = target(
                ui,
                cell,
                ("voice link", i),
                if on { "Stop microphone" } else { tip },
            );
            blade(&p, cell, 6. * s, on, press.hovered());
            glyph(
                &p,
                if on { Icon::Stop } else { icon },
                cell.center(),
                18.5 * s,
                if on || press.hovered() { WHITE } else { ICE },
            );
            if press.clicked() {
                self.toggle_voice(mode, ui.ctx())
            }
        }
        let power = self.audio.level().min(1.);
        for i in 0..13 {
            let x = foot.center().x + (i as f32 - 6.) * 4. * s;
            let y = foot.top();
            let h = (1.8 + (i as f32 * 0.9 + self.time as f32 * 17.).sin().abs() * power * 17.) * s;
            line(&p, pos2(x, y - 1.), pos2(x, y - h - 1.), tint, 1.8 * s);
        }
    }

    fn contact(&mut self, ui: &mut Ui, foot: Rect, s: f32) {
        let p = ui.painter().clone();
        let data = rect(
            foot.left() + 9. * s,
            foot.top() + 41. * s,
            foot.width() - 18. * s,
            42. * s,
        );
        line(
            &p,
            data.left_top(),
            data.right_top(),
            STEEL.gamma_multiply(0.45),
            1.,
        );
        let locked = self.selection_locked();
        let mut node = false;
        let (name, detail) = if let Some(id) = self.book.single() {
            if let Some(n) = self.book.page().node(id) {
                node = true;
                let role = if !n.stack.trim().is_empty() && n.label != n.stack {
                    n.stack.as_str()
                } else if n.label != n.kind.name() {
                    n.kind.name()
                } else if n.note.trim().is_empty() {
                    "Add requirements"
                } else {
                    "Read brief"
                };
                (n.label.clone(), role.to_string())
            } else if let Some(e) = self.book.page().link(id) {
                (e.label.clone(), format!("{:?} link", e.route))
            } else {
                return;
            }
        } else {
            (
                format!("{} selected", self.book.selection.len()),
                "Open scope".to_string(),
            )
        };
        let label = data.shrink2(vec2(5. * s, 0.));
        let label = Rect::from_min_max(label.min, label.max - vec2(70. * s, 0.));
        let inspect = target(
            ui,
            label,
            "contact",
            "Details and implementation notes  ·  E",
        );
        nameplate(
            &p,
            label.translate(vec2(0., -7. * s)),
            if name.is_empty() { "Unlabelled" } else { &name },
            14.5 * s,
            if inspect.hovered() { ICE } else { GOLD },
        );
        text(
            &p,
            label.left_center() + vec2(0., 8. * s),
            A::LEFT_CENTER,
            shorten(&detail, 21),
            12. * s,
            WHITE,
        );
        if inspect.clicked() {
            self.toggle_dossier(Panel::Properties)
        }
        for (i, (icon, tip)) in [
            (
                if node { Icon::Pages } else { Icon::Pen },
                if node {
                    "Open or create detail diagram"
                } else {
                    "Edit details"
                },
            ),
            (
                if locked { Icon::Lock } else { Icon::Unlock },
                if locked { "Unlock scope" } else { "Lock scope" },
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let r = rect(
                foot.right() - (82. - 35. * i as f32) * s,
                data.top() + 3. * s,
                34. * s,
                35. * s,
            );
            let hit = target(ui, r, ("scope", i), tip);
            glyph(
                &p,
                icon,
                r.center(),
                18. * s,
                if hit.hovered() || locked && i == 1 {
                    GOLD
                } else {
                    ICE
                },
            );
            if hit.clicked() {
                if i == 1 {
                    self.act(Act::Lock)
                } else if node {
                    self.act(Act::Detail)
                } else {
                    self.inspect(Panel::Properties)
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_live_microphones_keep_a_stop_control_above_the_inspector() {
        let mut panels = panels::Panels::default();
        for width in [360., 640., 720., 1280.] {
            let area = rect(0., 0., width, 405.);
            panels.width = width;
            let s = panels.scale();
            for mode in [None, Some(Mode::Text)] {
                assert!(live_mic(mode, area, false, s).is_none());
            }
            for mode in [Mode::Dictate, Mode::Emma] {
                let (_, badge, _) = live_mic(Some(mode), area, true, s).unwrap();
                assert!(area.contains_rect(badge));
                assert!(badge.top() > 44. * s && badge.bottom() < 78. * s);
                let (_, quiet, _) = live_mic(Some(mode), area, false, s).unwrap();
                assert!(area.contains_rect(quiet) && quiet.top() < badge.top());
            }
        }
    }

    #[test]
    fn a_focus_flight_holds_the_current_position_until_arrival() {
        let mut d = Desk::default();
        let full = rect(0., 0., 1280., 720.);
        d.frame_page(full);
        d.time = 1.;
        let origin = pos2(286., 139.);
        let size = vec2(212., 218.);
        d.companion.current = Some(origin);
        d.focus_flight();
        assert!(d.flying());
        d.time += 0.16;
        d.frame_page(full);
        assert_eq!(d.captain_site(full, size, 1.), origin);
        d.time += 0.7;
        d.frame_page(full);
        assert!(!d.flying());
        assert_eq!(d.captain_site(full, size, 1.), d.berth(full, size, 1.));
    }

    #[test]
    fn pinned_captain_yields_to_a_dossier_and_returns() {
        let mut d = Desk::default();
        let full = rect(0., 0., 1280., 720.);
        d.frame_page(full);
        let origin = pos2(1010., 210.);
        let size = vec2(215., 215.);
        d.companion.pinned = Some(origin);
        let chat = rect(910., 62., 355., 610.);
        d.panels.claim(chat);
        let temporary = d.captain_site(full, size, 1.);
        assert!(!chat.intersects(Rect::from_min_size(temporary, size)));
        d.panels.begin();
        assert_eq!(d.captain_site(full, size, 1.), origin);
    }

    #[test]
    fn captain_keeps_the_selected_ship_clear_and_both_mics_in_reach() {
        let mut d = Desk::default();
        for (w, h) in [(1240., 720.), (1600., 900.), (1707., 960.)] {
            d.panels.width = w;
            let s = d.panels.scale();
            let screen = rect(0., 0., w, h);
            d.frame_page(screen);
            d.panels.radar = panels::radar_rect(screen, s);
            for i in 0..d.book.page().nodes.len() {
                d.book.selection = vec![d.book.page().nodes[i].id];
                let size = vec2(232., 240.) * s;
                let origin = d.berth(screen.shrink(10.), size, s);
                let zone = Rect::from_min_size(origin, size);
                assert!(screen.contains_rect(zone));
                assert!(!d.focus_hull().unwrap().intersects(zone));
            }
        }
    }
}
