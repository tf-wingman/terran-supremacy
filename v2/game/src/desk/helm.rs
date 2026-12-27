//! Target IDs survive camera motion. A direction acquires one real object,
//! even when its sprite is only a few pixels wide or hidden behind the HUD.
mod instruments;
mod orders;
use super::*;
use station::Diagram;

#[derive(Default)]
pub(super) struct Helm {
    pub(super) keyboard: bool,
    order: Option<orders::Order>,
    last: Option<(KeyId, KeyId, Vec2)>,
    bridge: Option<(KeyId, KeyId)>,
}

fn nearest(page: &Diagram, center: Pos2, skip: Option<KeyId>) -> Option<KeyId> {
    page.nodes
        .iter()
        .filter(|n| !n.kind.backdrop() && Some(n.id) != skip)
        .min_by(|a, b| {
            charts::contact(a)
                .distance_sq(center)
                .total_cmp(&charts::contact(b).distance_sq(center))
        })
        .map(|n| n.id)
}

/// Among ships in the requested 90-degree sector, prefer the same row
/// or column. Background frames never intercept a directional move.
fn neighbor(page: &Diagram, from: Pos2, direction: Vec2) -> Option<KeyId> {
    let aim = direction.normalized();
    page.nodes
        .iter()
        .filter(|n| !n.kind.backdrop())
        .filter_map(|n| {
            let delta = charts::contact(n) - from;
            let forward = delta.dot(aim);
            let cross = delta.dot(aim.rot90()).abs();
            (forward > 0.001 && forward + 0.001 >= cross)
                .then_some((delta.length() + cross * 1.6, n.id))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, id)| id)
}

fn cycle(
    mut items: impl Iterator<Item = KeyId> + Clone,
    current: Option<KeyId>,
    delta: i32,
) -> Option<KeyId> {
    let count = items.clone().count() as i32;
    if count == 0 {
        return None;
    }
    let index = items
        .clone()
        .position(|id| Some(id) == current)
        .map_or(if delta < 0 { count - 1 } else { 0 }, |i| {
            (i as i32 + delta).rem_euclid(count)
        });
    items.nth(index as usize)
}

impl Desk {
    pub(super) fn flight_mode(&self) -> bool {
        self.pad_snap
            || self.ordering()
            || (self.helm.keyboard
                && self.tool == Tool::Select
                && !self.panels.visible(Side::Shapes))
    }

    pub(super) fn preview_hull(&self) -> Option<Rect> {
        match &self.helm.order.as_ref()?.task {
            orders::Task::Grid { ship, .. } => Some(self.view.rect(ship)),
            orders::Task::Link(edge) => self.book.page().node(edge.to).map(|n| self.view.rect(n)),
        }
    }

    pub(super) fn station_focus(&self) -> Pos2 {
        self.helm
            .order
            .as_ref()
            .and_then(|o| o.task.point(self.book.page()))
            .or_else(|| self.book.single().and_then(|id| self.object_at(id)))
            .map(|q| self.view.at(q))
            .filter(|p| self.view.area.contains(*p))
            .unwrap_or(self.view.area.center())
    }

    pub(super) fn pad_back(&mut self, ctx: &Context) {
        if let Some(id) = ctx.memory(|m| m.focused()) {
            ctx.memory_mut(|m| m.surrender_focus(id));
        }
        if self.panels.quiet {
            self.panels.quiet = false;
        } else if !self.panels.close() {
            if let Some(id) = self.bridge_source() {
                self.helm.bridge = None;
                self.acquire(id);
                return;
            } else if !self.book.selection.is_empty() {
                self.book.selection.clear();
            } else if self.previous_page().is_some() {
                self.act(Act::Previous);
                return;
            } else {
                self.toggle_menu(Menu::Command, self.view.area.min);
                return;
            }
        }
        self.audio.cue(Cue::Cancel);
    }

    fn object_at(&self, id: KeyId) -> Option<Pos2> {
        let page = self.book.page();
        page.node(id).map(charts::contact).or_else(|| {
            page.link(id)
                .and_then(|e| self.view.link_handle(page, e))
                .map(|p| self.view.world(p))
        })
    }

    fn keep_in_view(&mut self, point: Pos2) {
        let area = self.view.area;
        if !area.is_positive() {
            return;
        }
        if self.flying() {
            let _ = self.settle_camera();
        }
        let p = self.view.at(point);
        let inset = (area.size() * 0.14).min(vec2(68., 87.));
        if !area.shrink2(inset).contains(p) || self.panels.blocks(p) {
            self.view.center = point;
        }
    }

    fn acquire(&mut self, id: KeyId) {
        if let Some(at) = self.object_at(id) {
            let dx = (self.view.at(at).x - self.view.area.center().x)
                / (self.view.area.width() * 0.5).max(1.);
            self.book.select(id, false);
            self.keep_in_view(at);
            self.audio.cue_at(Cue::Step, dx.clamp(-1., 1.));
        }
    }

    pub(super) fn steer(&mut self, direction: Vec2) {
        let page = self.book.page();
        let current = self.book.single();
        let origin = current.and_then(|id| self.object_at(id));
        let back = self.helm.last.and_then(|(previous, here, way)| {
            (current == Some(here)
                && way.dot(direction.normalized()) < -0.999
                && page.node(previous).is_some_and(|n| !n.kind.backdrop()))
            .then_some(previous)
        });
        let Some(id) = back
            .or_else(|| neighbor(page, origin.unwrap_or(self.view.center), direction))
            .or_else(|| {
                if origin.is_none() {
                    nearest(page, self.view.center, None)
                } else {
                    None
                }
            })
        else {
            return;
        };
        self.helm.last = current.map(|source| (source, id, direction.normalized()));
        self.helm.bridge = None;
        self.acquire(id);
    }

    pub(super) fn cycle_target(&mut self, delta: i32) {
        let page = self.book.page();
        let ids = page
            .nodes
            .iter()
            .map(|n| n.id)
            .chain(page.links.iter().map(|e| e.id));
        if let Some(id) = cycle(ids, self.book.single(), delta) {
            self.helm.last = None;
            self.helm.bridge = None;
            self.acquire(id);
        }
    }

    /// Keep the starting ship while the player browses its bridges. Inbound
    /// links are traversable too, with the original arrow direction unchanged.
    pub(super) fn cycle_bridge(&mut self, delta: i32) {
        let page = self.book.page();
        let Some(selected) = self.book.single() else {
            return;
        };
        let start = self
            .bridge_source()
            .or_else(|| page.link(selected).map(|e| e.from))
            .unwrap_or(selected);
        let links = page
            .links
            .iter()
            .filter(|e| e.from == start || e.to == start)
            .map(|e| e.id);
        if let Some(id) = cycle(links, Some(selected), delta) {
            self.helm.last = None;
            self.helm.bridge = Some((start, id));
            self.acquire(id);
        } else {
            self.show_notice("No bridges on this ship.");
        }
    }

    pub(super) fn bridge_source(&self) -> Option<KeyId> {
        let (start, id) = self.helm.bridge?;
        let e = self.book.page().link(id)?;
        (self.book.single() == Some(id) && (start == e.from || start == e.to)).then_some(start)
    }

    pub(super) fn bridge_destination(&self) -> Option<KeyId> {
        let source = self.bridge_source()?;
        let edge = self.book.page().link(self.book.single()?)?;
        Some(if source == edge.from {
            edge.to
        } else {
            edge.from
        })
    }

    pub(super) fn activate_target(&mut self) {
        let page = self.book.page();
        if let Some(id) = self
            .book
            .single()
            .and_then(|id| page.node(id))
            .and_then(|n| n.detail)
        {
            self.open(id);
        } else if let Some(end) = self.bridge_destination() {
            if let Some(at) = self.object_at(end)
                && self.view.area.is_positive()
                && (!self.view.area.shrink(36.).contains(self.view.at(at))
                    || self.panels.blocks(self.view.at(at)))
            {
                self.fly_bridge(end, at);
            } else {
                self.acquire(end);
            }
            self.helm.bridge = None;
        } else if !self.book.selection.is_empty() {
            self.toggle_dossier(Panel::Properties);
        } else if let Some(id) = nearest(page, self.view.center, None) {
            self.acquire(id);
        } else {
            self.launch_wheel(false, self.view.area.center());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chart() -> Desk {
        let mut d = Desk::default();
        d.book.selection.clear();
        let page = d.book.page_mut();
        page.links.clear();
        page.nodes = [(0., 0.), (55., 170.), (275., 0.), (440., 0.)]
            .map(|(x, y)| Node::new(Kind::Server, x, y))
            .to_vec();
        page.nodes.push(Node::new(Kind::Frame, 50., 0.));
        page.links
            .push(station::Link::new(page.nodes[1].id, page.nodes[0].id));
        page.links
            .push(station::Link::new(page.nodes[0].id, page.nodes[2].id));
        d.frame_page(rect(0., 0., 1050., 740.));
        d
    }

    #[test]
    fn directional_selection_ignores_frames_preserves_zoom_and_backtracks() {
        let mut d = chart();
        let n = d.book.page().nodes.clone();
        d.book.select(n[0].id, false);
        d.view.scale = 3.1;
        d.steer(Vec2::RIGHT);
        assert_eq!(d.book.single(), Some(n[2].id));
        assert!(d.view.area.contains(d.view.at(charts::contact(&n[2]))));
        d.steer(Vec2::LEFT);
        assert_eq!(d.book.single(), Some(n[0].id));
        d.steer(Vec2::DOWN);
        assert_eq!(d.book.single(), Some(n[1].id));
        d.steer(Vec2::DOWN);
        assert_eq!(d.book.single(), Some(n[1].id));
        assert_eq!(d.view.scale, 3.1);
        assert_eq!(d.book.serial, 0);
    }

    #[test]
    fn remote_bridges_travel_both_ways_at_the_current_zoom_and_respect_reduced_motion() {
        for reverse in [false, true] {
            for motion in [false, true] {
                let mut d = chart();
                let page = d.book.page_mut();
                page.nodes[2].x = 2000.;
                let (start, finish) = if reverse { (2, 0) } else { (0, 2) };
                let from = page.nodes[start].id;
                let to = page.nodes[finish].id;
                let end = charts::contact(&page.nodes[finish]);
                d.book.select(from, false);
                d.time = 1.;
                d.view.scale = 2.4;
                d.view.motion = motion;
                d.cycle_bridge(if reverse { 1 } else { -1 });
                let mid = d.view.center;
                d.activate_target();
                assert_eq!(d.book.single(), Some(to));
                assert_eq!(d.flying(), motion);
                d.time += 0.12;
                d.frame_page(d.view.area);
                if motion {
                    assert!(d.view.center.distance(end) < mid.distance(end));
                    assert_ne!(d.view.center, end);
                }
                d.time += 0.16;
                d.frame_page(d.view.area);
                assert_eq!(d.view.center, end);
                assert_eq!(d.view.scale, 2.4);
                assert!(!d.flying() && !d.book.can_undo());
            }
        }
    }

    #[test]
    fn can_reach_every_item_and_trace_both_directions_without_edits() {
        let mut d = chart();
        let n = d.book.page().nodes.clone();
        let original = d.book.page().clone();
        let mut visited = std::collections::HashSet::new();
        for _ in original.ids() {
            d.cycle_target(1);
            visited.insert(d.book.single().unwrap());
        }
        assert_eq!(visited.len(), original.ids().count());
        d.cycle_target(1);
        assert_eq!(d.book.single(), Some(n[0].id));
        d.cycle_bridge(1);
        assert_eq!(d.book.single(), Some(original.links[0].id));
        d.cycle_bridge(-1);
        assert_eq!(d.book.single(), Some(original.links[1].id));
        d.cycle_bridge(1);
        d.activate_target();
        assert_eq!(d.book.single(), Some(n[1].id));
        d.cycle_bridge(1);
        d.activate_target();
        assert_eq!(d.book.single(), Some(n[0].id));
        assert_eq!(*d.book.page(), original);
        assert!(!d.book.can_undo());
    }
}
