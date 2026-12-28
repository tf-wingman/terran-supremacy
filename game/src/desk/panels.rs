//! Flight instruments occupy a few explicit hit regions. Opening a dossier
//! never resizes the diagram or changes its coordinate system.
use super::*;
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Side {
    Shapes,
    Inspector,
}

#[derive(Default)]
pub(super) struct Panels {
    pub width: f32,
    active: Option<Side>,
    pub hits: Vec<Rect>,
    pub radar: Option<Rect>,
    pub quiet: bool,
    pub build: Option<bool>,
    pub bay: hangar::Bay,
    pub mission: Option<bool>,
    pub command: usize,
    pub chart_cursor: Option<KeyId>,
    pub menu_fresh: bool,
}

pub(super) fn radar_rect(view: Rect, s: f32) -> Option<Rect> {
    if view.width() <= 700. || view.height() <= 460. {
        return None;
    }
    let dim = (view.height() * 0.285)
        .min(view.width() * 0.182)
        .clamp(135., 244. * s);
    Some(Rect::from_min_size(
        view.right_bottom() - vec2(dim + 34. * s, dim + 20. * s),
        Vec2::splat(dim),
    ))
}

impl Panels {
    pub fn scale(&self) -> f32 {
        (self.width / 1440.).clamp(0.82, 1.12)
    }
    pub(super) fn detailed(page: &station::Diagram) -> bool {
        page.nodes
            .iter()
            .any(|n| matches!(n.kind, Kind::Table | Kind::Lifeline) || n.kind.backdrop())
            || page.links.iter().any(|e| !e.trace.is_empty())
    }
    pub(super) fn log_open(&self, view: Rect, page: &station::Diagram) -> bool {
        self.mission.unwrap_or_else(|| {
            view.height() >= 670. && view.width() >= 1020. && !Self::detailed(page)
        })
    }
    pub(super) fn bays_open(&self, view: Rect) -> bool {
        self.build
            .unwrap_or(view.width() >= 720. && view.height() >= 490.)
    }

    pub fn visible(&self, side: Side) -> bool {
        self.active == Some(side)
    }
    pub fn show(&mut self, side: Side) {
        self.quiet = false;
        self.active = Some(side);
    }
    pub fn close(&mut self) -> bool {
        self.active.take().is_some()
    }
    pub fn toggle(&mut self, side: Side) {
        if self.visible(side) {
            self.close();
        } else {
            self.show(side);
        }
    }
    pub fn blocks(&self, pt: Pos2) -> bool {
        self.hits.iter().any(|r| r.contains(pt))
            || self.radar.is_some_and(|r| {
                let d = (pt - r.center()).abs();
                d.x + d.y <= r.width() * 0.5
            })
    }
    pub fn begin(&mut self) {
        self.hits.clear();
        self.radar = None;
    }
    pub fn claim(&mut self, r: Rect) {
        self.hits.push(r);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corners_outside_radar_belong_to_space() {
        let mut panels = Panels {
            radar: Some(rect(10., 10., 200., 200.)),
            ..Default::default()
        };
        assert!(panels.blocks(pos2(110., 15.)));
        assert!(!panels.blocks(pos2(15., 15.)));
        panels.claim(rect(0., 0., 30., 30.));
        assert!(panels.blocks(pos2(15., 15.)));
        panels.begin();
        assert!(!panels.blocks(pos2(110., 15.)));
        assert!(!panels.blocks(pos2(15., 15.)));
    }

    #[test]
    fn a_second_press_dismisses_the_current_dossier() {
        let mut desk = Desk::default();
        for kind in [Panel::Properties, Panel::Fleet, Panel::Emma] {
            desk.toggle_dossier(kind);
            assert!(desk.panels.visible(Side::Inspector) && desk.panel == kind);
            desk.toggle_dossier(kind);
            assert!(!desk.panels.visible(Side::Inspector));
        }
    }
    #[test]
    fn one_instrument_opens_at_a_time() {
        let mut p = Panels {
            quiet: true,
            ..Default::default()
        };
        p.show(Side::Inspector);
        assert!(!p.quiet);
        p.toggle(Side::Shapes);
        assert!(p.visible(Side::Shapes) && !p.visible(Side::Inspector));
        p.toggle(Side::Shapes);
        assert!(!p.visible(Side::Shapes));
    }
}
