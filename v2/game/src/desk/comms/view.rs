//! Local view commands share the operator's camera and HUD controls.
use super::*;
use cameras::SelectionMove;

impl Desk {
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
