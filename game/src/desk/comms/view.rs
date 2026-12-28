//! Local view commands share the operator's camera and HUD controls.
use super::*;
use cameras::SelectionMove;
use commands::{AdjustView, Backdrop, Track};
use editor::canvas::Sky;

fn percent(level: f32) -> i16 {
    (level * 100.).round() as i16
}

fn set_level(level: &mut f32, absolute: Option<i16>, delta: Option<i16>, low: i16, high: i16) {
    let change = delta.filter(|&points| points != 0);
    if let Some(points) = absolute.or_else(|| change.map(|d| percent(*level) + d)) {
        *level = f32::from(points.clamp(low, high)) / 100.;
    }
}

impl Desk {
    pub(super) fn view_settings(&self) -> Value {
        let sky = match self.view.sky {
            Sky::Orbit => Backdrop::BlackHole,
            Sky::WhiteHole => Backdrop::WhiteHole,
            Sky::Gravastar => Backdrop::Gravastar,
            Sky::DeepSpace => Backdrop::Stars,
        };
        json!({
            "track":Track::ALL.get(self.soundtrack),"mute":self.mute,
            "music":percent(self.music),"effects":percent(self.effects),
            "sky":sky,"motion":self.view.motion,"zoom":percent(self.view.scale),
            "grid":self.view.grid,"snap":self.view.snap,"labels":self.view.labels
        })
    }

    pub(super) fn adjust_view(&mut self, v: AdjustView) -> Result<Value, String> {
        if v.zoom.is_some() || v.zoom_delta.unwrap_or_default() != 0 {
            self.settle_camera()?;
            set_level(&mut self.view.scale, v.zoom, v.zoom_delta, 8, 400);
        }
        if let Some(sky) = v.sky {
            self.view.sky = match sky {
                Backdrop::BlackHole => Sky::Orbit,
                Backdrop::WhiteHole => Sky::WhiteHole,
                Backdrop::Gravastar => Sky::Gravastar,
                Backdrop::Stars => Sky::DeepSpace,
            };
            self.view.flat = false;
        }
        self.view.grid = v.grid.unwrap_or(self.view.grid);
        self.view.motion = v.motion.unwrap_or(self.view.motion);
        self.view.snap = v.snap.unwrap_or(self.view.snap);
        self.view.labels = v.labels.unwrap_or(self.view.labels);
        set_level(&mut self.music, v.music, v.music_delta, 0, 100);
        set_level(&mut self.effects, v.effects, v.effects_delta, 0, 100);
        self.mute = v.mute.unwrap_or(self.mute);
        self.apply_mix();
        if let Some(track) = v.track {
            self.soundtrack = track as usize;
            self.audio.soundtrack(self.soundtrack);
        }
        Ok(self.view_settings())
    }

    pub(super) fn visible_hud(&self) -> (bool, Option<&'static str>, Option<&'static str>) {
        let command = matches!(self.menu, Some((Menu::Command, _)));
        let hud = !self.panels.quiet && !command;
        let panel = if hud && self.panels.visible(Side::Inspector) {
            Some(match self.panel {
                Panel::Emma => "Emma",
                Panel::Fleet => "Fleet",
                Panel::Properties => "Properties",
            })
        } else if hud && self.panels.visible(Side::Shapes) {
            Some("Shapes")
        } else {
            None
        };
        let overlay = match self.dialog {
            Some(Dialog::Inventory) => Some("projects"),
            Some(Dialog::Help) => Some("help"),
            Some(Dialog::Settings) => Some("settings"),
            Some(Dialog::Report(_)) => Some("report"),
            Some(_) => Some("editing"),
            None if command => Some("command"),
            None if self.menu.is_some() || self.wheel.open() => Some("menu"),
            None => None,
        };
        (hud, panel, overlay)
    }

    pub(super) fn navigate_view(&mut self, target: &str) -> Result<Value, String> {
        if target == "reload" && !self.net.synced(&self.book) {
            return Err("Wait for edits to save before reloading.".into());
        }
        match target {
            "focus" => self.frame_selection(SelectionMove::Focus)?,
            "center" => self.frame_selection(SelectionMove::Pan)?,
            "properties" => self.inspect(Panel::Properties),
            "shapes" => {
                self.panels.show(Side::Shapes);
                self.focus_search = true;
            }
            "emma" => self.inspect(Panel::Emma),
            "fleet" => self.inspect(Panel::Fleet),
            "hud" | "unobstructed" => {
                self.panels.close();
                self.panels.quiet = target == "unobstructed";
                if self.panels.quiet {
                    self.show_notice("Instruments hidden. Press F10 or Esc to restore.");
                }
            }
            "fit" => self.execute(Act::Fit)?,
            "orbit" => self.execute(Act::Orbit)?,
            "flat" => self.execute(Act::Diagram)?,
            "reload" => self.net.reload(),
            "help" => self.execute(Act::Help)?,
            "settings" => self.execute(Act::Settings)?,
            "projects" => self.execute(Act::Inventory)?,
            _ => return Err("Unknown editor view.".into()),
        }
        self.wheel.close();
        self.menu = None;
        if !matches!(target, "help" | "settings" | "projects") {
            self.dialog = None;
        }
        Ok(json!({"opened":target}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn navigate(d: &mut Desk, target: &str) -> Result<Value, String> {
        d.command("nav", "navigate", json!({"target":target}))
            .map(Option::unwrap)
    }

    fn context(d: &mut Desk) -> Value {
        serde_json::from_str(&d.editor_context()).unwrap()
    }

    fn adjust(d: &mut Desk, patch: Value) -> Result<Value, String> {
        d.command("view", "adjust_view", patch).map(Option::unwrap)
    }

    #[test]
    fn score_and_mix_report_the_actual_settings_in_percent() {
        let mut d = Desk::default();
        let serial = d.book.serial;
        let start = adjust(&mut d, json!({})).unwrap();
        assert_eq!(start, context(&mut d)["settings"]);
        assert_eq!(start["track"], "Orbital Dawn");
        assert_eq!(start["music"], percent(crate::audio::DEFAULT_VOLUME[0]));
        assert_eq!(start["effects"], percent(crate::audio::DEFAULT_VOLUME[1]));
        let changed = adjust(
            &mut d,
            json!({"track":"Voyage","music_delta":10,"effects":0}),
        )
        .unwrap();
        assert_eq!(d.soundtrack, 1);
        assert_eq!(changed["track"], "Voyage");
        assert_eq!(changed["music"], start["music"].as_i64().unwrap() + 10);
        assert_eq!(d.effects, 0.);
        assert!(!d.mute);
        assert_eq!(changed, context(&mut d)["settings"]);
        let muted = adjust(&mut d, json!({"mute":true})).unwrap();
        assert_eq!(muted["music"], changed["music"]);
        assert_eq!(muted["mute"], true);
        adjust(&mut d, json!({"music_delta":100,"effects_delta":-10})).unwrap();
        assert_eq!((d.music, d.effects, d.mute), (1., 0., true));
        adjust(&mut d, json!({"track":"Orbital Dawn","mute":false})).unwrap();
        assert_eq!(
            (d.soundtrack, d.music, d.effects, d.mute),
            (0, 1., 0., false)
        );
        assert!(d.comms.voice.mode().is_none());
        assert_eq!(d.book.serial, serial);
    }

    #[test]
    fn invalid_or_stale_mix_changes_do_not_apply_partially() {
        let mut d = Desk::default();
        let state = d.view_settings();
        assert!(adjust(&mut d, json!({"zoom":100,"mute":true})).is_err());
        assert!(adjust(&mut d, json!({"zoom":401,"grid":true,"music":20})).is_err());
        assert!(adjust(&mut d, json!({"mute":true,"track":"Voyage","effects":101})).is_err());
        assert!(adjust(&mut d, json!({"music":90,"microphone":true})).is_err());
        let stamp = d.comms.stamp(&d.book).to_owned();
        d.book.selection.clear();
        assert!(
            d.bound_command(Some(&stamp), "id", "adjust_view", json!({"music":90}))
                .is_err()
        );
        assert_eq!(d.view_settings(), state);
        assert!(d.comms.voice.mode().is_none());
    }

    #[test]
    fn sky_uses_the_scene_selector_and_display_switches_are_independent() {
        let mut d = Desk::default();
        let serial = d.book.serial;
        for (name, sky) in [
            ("stars", Sky::DeepSpace),
            ("white_hole", Sky::WhiteHole),
            ("gravastar", Sky::Gravastar),
            ("black_hole", Sky::Orbit),
        ] {
            navigate(&mut d, "flat").unwrap();
            let changed = adjust(&mut d, json!({"sky":name})).unwrap();
            assert_eq!(d.view.sky, sky);
            assert_eq!(changed["sky"], name);
            assert_eq!(context(&mut d)["view"], "orbit");
        }
        navigate(&mut d, "flat").unwrap();
        adjust(
            &mut d,
            json!({"motion":false,"labels":false,"snap":false,"grid":true}),
        )
        .unwrap();
        let state = adjust(&mut d, json!({"snap":true})).unwrap();
        assert_eq!(state, context(&mut d)["settings"]);
        assert!(!d.view.motion && !d.view.labels && d.view.grid && d.view.snap && d.view.flat);
        assert_eq!(d.book.serial, serial);
    }

    #[test]
    fn zoom_after_a_pan_reaches_the_destination_and_clamps_relative_changes() {
        let mut d = Desk {
            time: 1.,
            music: 0.625,
            ..Default::default()
        };
        let area = rect(0., 0., 1280., 720.);
        d.frame_page(area);
        let n = &d.book.page().nodes[0];
        let (id, destination) = (n.id, pos2(n.x, n.y));
        d.book.select(id, false);
        navigate(&mut d, "center").unwrap();
        assert!(d.flying());
        adjust(&mut d, json!({"zoom_delta":0,"music_delta":0})).unwrap();
        assert!(d.flying());
        assert_eq!(d.music, 0.625);
        assert_eq!(adjust(&mut d, json!({"zoom":350})).unwrap()["zoom"], 350);
        d.time += 1.;
        d.frame_page(area);
        assert_eq!(d.view.center, destination);
        assert_eq!(d.view.scale, 3.5);
        assert_eq!(
            adjust(&mut d, json!({"zoom_delta":80})).unwrap()["zoom"],
            400
        );
        adjust(&mut d, json!({"zoom":30})).unwrap();
        assert_eq!(
            adjust(&mut d, json!({"zoom_delta":-50})).unwrap()["zoom"],
            8
        );
        assert_eq!(d.view.center, destination);
        assert_eq!(d.view.scale, 0.08);
    }

    #[test]
    fn instruments_report_only_visible_panels_and_can_always_be_restored() {
        let mut d = Desk::default();
        let serial = d.book.serial;
        assert!(context(&mut d)["panel"].is_null());
        for panel in ["Emma", "Shapes", "Properties", "Fleet"] {
            navigate(&mut d, &panel.to_lowercase()).unwrap();
            assert_eq!(context(&mut d)["panel"], panel);
        }
        d.menu = Some((Menu::Command, Pos2::ZERO));
        let command = context(&mut d);
        assert_eq!(command["overlay"], "command");
        assert!(command["panel"].is_null());
        assert_eq!(command["hud"], false);
        for target in ["unobstructed", "unobstructed", "hud", "hud"] {
            navigate(&mut d, target).unwrap();
            let state = context(&mut d);
            assert!(state["overlay"].is_null() && state["panel"].is_null());
            assert_eq!(state["hud"], target == "hud");
        }
        navigate(&mut d, "unobstructed").unwrap();
        navigate(&mut d, "emma").unwrap();
        assert_eq!(context(&mut d)["hud"], true);
        assert_eq!(context(&mut d)["panel"], "Emma");
        assert!(d.comms.voice.mode().is_none());
        assert_eq!(d.book.serial, serial);
    }

    #[test]
    fn inventory_settings_and_help_are_the_operator_dialogs() {
        let mut d = Desk::default();
        let page = d.book.page().id;
        for (target, dialog) in [
            ("projects", Dialog::Inventory),
            ("settings", Dialog::Settings),
            ("help", Dialog::Help),
        ] {
            navigate(&mut d, target).unwrap();
            assert!(d.dialog == Some(dialog));
            assert_eq!(context(&mut d)["overlay"], target);
        }
        assert!(
            d.command(
                "nav",
                "navigate",
                json!({"target":"projects","name":"Other"})
            )
            .is_err()
        );
        assert!(d.dialog == Some(Dialog::Help));
        assert_eq!(d.book.page().id, page);
        assert!(d.comms.voice.mode().is_none());
        d.dialog(Dialog::Plan);
        assert!(navigate(&mut d, "unobstructed").is_err());
        assert!(d.dialog == Some(Dialog::Plan) && !d.panels.quiet);
    }

    #[test]
    fn center_pans_and_focus_zooms_without_toggling_back() {
        let mut d = Desk::default();
        let area = rect(0., 0., 1280., 720.);
        d.frame_page(area);
        d.view.scale = 0.2;
        let node = &d.book.page().nodes[0];
        let (id, destination) = (node.id, pos2(node.x, node.y));
        let serial = d.book.serial;
        d.book.select(id, false);
        assert_eq!(navigate(&mut d, "center").unwrap()["opened"], "center");
        assert_eq!(d.view.center, destination);
        assert_eq!(d.view.scale, 0.2);
        d.time = 1.;
        navigate(&mut d, "focus").unwrap();
        assert!(d.flying());
        d.time += 0.5;
        d.frame_page(area);
        let zoom = d.view.scale;
        assert!(zoom > 0.2);
        navigate(&mut d, "focus").unwrap();
        assert!(!d.flying());
        assert_eq!(d.view.scale, zoom);
        assert_eq!(d.view.center, destination);
        assert_eq!(d.book.serial, serial);
        assert_eq!(d.book.single(), Some(id));
    }

    #[test]
    fn failed_focus_preserves_open_dialog_and_camera() {
        let mut d = Desk::default();
        d.frame_page(rect(0., 0., 1280., 720.));
        d.dialog(Dialog::Settings);
        d.book.selection.clear();
        let before = (d.view.center, d.view.scale);
        for target in ["focus", "center"] {
            assert!(navigate(&mut d, target).unwrap_err().contains("Select"));
            assert!(matches!(d.dialog, Some(Dialog::Settings)));
            assert_eq!((d.view.center, d.view.scale), before);
        }
    }
}
