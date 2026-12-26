//! Manual diagram views survive navigation, even when it was Emma or undo
//! that switched pages. Auto framing keeps room to draw on sparse pages.
use super::*;
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq)]
struct Pose(Pos2, f32);

#[derive(Default)]
pub(super) struct Cameras {
    page: Option<KeyId>,
    manual: HashMap<KeyId, Pose>,
    automatic: Option<Pose>,
    refit: bool,
    pub explicit: bool,
}

impl Desk {
    pub(super) fn reveal(&mut self, r: Rect) {
        if !self.view.area.contains_rect(r) {
            // Respect a manual zoom. Shift the camera only if the object
            // would otherwise be entirely outside the viewport.
            if self.cameras.automatic == Some(Pose(self.view.center, self.view.scale)) {
                self.cameras.refit = true;
            } else if !self.view.area.intersects(r) {
                self.view.center = self.view.world(r.center());
            }
        }
    }

    pub(super) fn frame_page(&mut self, area: Rect) {
        let s = self.panels.scale();
        let page = self.book.page();
        let camera = &mut self.cameras;
        let pose = Pose(self.view.center, self.view.scale);
        let switched = camera.page != Some(page.id);
        let resized = area.size() != self.view.area.size();
        self.view.area = area;
        if camera.automatic != Some(pose) {
            camera.automatic = None;
        }
        if switched {
            if let Some(previous) = camera.page.replace(page.id)
                && camera.automatic.is_none()
            {
                camera.manual.insert(previous, pose);
            }
            if let Some(Pose(center, scale)) = camera.manual.remove(&page.id) {
                self.view.scale = scale;
                self.view.center = center;
                camera.automatic = None;
            } else {
                camera.refit = true;
            }
        } else if resized && camera.automatic.is_some() {
            camera.refit = true;
        }
        if camera.refit || camera.explicit {
            // The map always occupies the window. Frame the ships a little
            // inside the controls, then restore that full camera projection.
            let pad = vec2(
                (area.width() * 0.05).min(84. * s),
                (area.height() * 0.072).min(76. * s),
            );
            self.view.area = area.shrink2(pad);
            self.view.fit(page);
            self.view.area = area;
            camera.automatic = if camera.explicit {
                None
            } else {
                self.view.scale = self.view.scale.min(1.25);
                Some(Pose(self.view.center, self.view.scale))
            };
            camera.explicit = false;
            camera.refit = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_view_survives_tab_switch_resize_and_remote_edits() {
        let mut d = Desk::default();
        let area = rect(0., 0., 1000., 650.);
        let small = rect(0., 0., 650., 550.);
        d.frame_page(area);
        d.view.center = pos2(150., -80.);
        d.view.scale = 1.73;
        let here = d.book.page().id;
        d.book.adjacent(1);
        d.frame_page(area);
        d.view.center = Pos2::ZERO;
        d.view.scale = 0.4;
        d.open(here);
        d.frame_page(small);
        d.frame_page(area);
        assert_eq!(d.view.center, pos2(150., -80.));
        assert_eq!(d.view.scale, 1.73);
        d.book.adjacent(1);
        d.frame_page(area);
        assert_eq!(d.view.scale, 0.4);
    }

    #[test]
    fn explicit_fit_can_zoom_closer_than_initial_framing() {
        let mut d = Desk::default();
        let area = rect(0., 0., 1040., 690.);
        d.book
            .add_page(station::Diagram::new("Detail"), None)
            .unwrap();
        d.book.add(Node::new(Kind::Server, 0., 0.)).unwrap();
        d.frame_page(area);
        assert_eq!(d.view.scale, 1.25);
        d.act(Act::Fit);
        d.frame_page(area);
        assert!(d.view.scale > 1.25);
    }
}
