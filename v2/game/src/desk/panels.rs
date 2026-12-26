//! Keep both tools in reach at every width. Desktop, single-sidebar and
//! phone-sized windows remember independent visibility preferences.
use super::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Side {
    Shapes,
    Inspector,
}

pub(super) struct Panels {
    pub width: f32,
    wide: [bool; 2],
    single: Option<Side>,
    small: Option<Side>,
}

impl Default for Panels {
    fn default() -> Self {
        Self {
            width: 1440.,
            wide: [true; 2],
            single: Some(Side::Shapes),
            small: None,
        }
    }
}

impl Panels {
    fn side(&mut self) -> &mut Option<Side> {
        if self.width < 570. {
            &mut self.small
        } else {
            &mut self.single
        }
    }

    pub fn visible(&self, side: Side) -> bool {
        if self.width < 570. {
            self.small == Some(side)
        } else if self.width < 910. {
            self.single == Some(side)
        } else {
            self.wide[side as usize]
        }
    }

    pub fn show(&mut self, side: Side) {
        if self.width >= 910. {
            self.wide[side as usize] = true;
        } else {
            *self.side() = Some(side);
        }
    }

    pub fn toggle(&mut self, side: Side) {
        if self.width >= 910. {
            self.wide[side as usize] ^= true;
        } else if self.visible(side) {
            *self.side() = None;
        } else {
            self.show(side);
        }
    }

    pub fn sizes(&self, panel: Panel) -> (f32, f32) {
        let w = self.width;
        let left = if !self.visible(Side::Shapes) {
            0.
        } else if w >= 1000. {
            210.
        } else {
            185.
        };
        let right = if !self.visible(Side::Inspector) {
            0.
        } else if w < 570. {
            w
        } else if panel == Panel::Emma {
            (w * 0.25).clamp(330., 426.).min(w - 255.)
        } else if w > 1300. {
            310.
        } else {
            292.
        };
        (left, right)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn inspector_and_shapes_can_open_at_every_width() {
        let mut panels = Panels::default();
        for width in [400., 540., 570., 800., 909., 910., 1280., 1800.] {
            panels.width = width;
            panels.show(Side::Inspector);
            let (left, right) = panels.sizes(Panel::Emma);
            assert!(right >= 285.);
            assert!(right == width || width - right - left >= 250.);
            panels.toggle(Side::Inspector);
            assert_eq!(panels.sizes(Panel::Emma).1, 0.);
            panels.show(Side::Shapes);
            let (left, right) = panels.sizes(Panel::Properties);
            assert!(left > 0. && width - left - right >= 200.);
        }
    }

    #[test]
    fn changing_window_size_keeps_the_desktop_layout() {
        let mut panels = Panels::default();
        panels.toggle(Side::Shapes);
        panels.width = 770.;
        panels.show(Side::Shapes);
        assert_eq!(panels.sizes(Panel::Properties), (185., 0.));
        panels.width = 1440.;
        assert_eq!(panels.sizes(Panel::Properties), (0., 310.));
    }
}
