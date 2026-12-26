//! Local view commands share the operator's camera and HUD controls.
use super::*;
use cameras::SelectionMove;

impl Desk {
    pub(super) fn navigate_view(&mut self, target: &str) -> Result<Value, String> {
        if target == "reload" && !self.net.synced(&self.book) {
            return Err("Wait for edits to save before reloading.".into());
        }
        match target {
            "focus" => self.frame_selection(SelectionMove::Focus)?,
            "center" => self.frame_selection(SelectionMove::Pan)?,
            "properties" => self.inspect(Panel::Properties),
            "emma" => self.inspect(Panel::Emma),
            "fleet" => self.inspect(Panel::Fleet),
            "fit" => self.execute(Act::Fit)?,
            "orbit" => self.execute(Act::Orbit)?,
            "flat" => self.execute(Act::Diagram)?,
            "reload" => self.net.reload(),
            "help" => self.execute(Act::Help)?,
            _ => return Err("Unknown editor view.".into()),
        }
        self.menu = None;
        if target != "help" {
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
