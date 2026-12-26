//! Clockwise from twelve. Keep the same compass slots even when a command
//! is unavailable so a learned controller flick never changes meaning.
use super::*;
use editor::icons::Icon;
use std::f32::consts::{FRAC_PI_2, FRAC_PI_4};

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Quick,
    Selection,
    Build { here: bool },
}

struct Dial {
    mode: Mode,
    point: Pos2,
    world: Pos2,
    page: KeyId,
    selection: Vec<KeyId>,
    sector: Option<usize>,
    opened: f64,
    fresh: bool,
}

#[derive(Default)]
pub(super) struct Wheel(Option<Dial>);

impl Wheel {
    pub(super) fn open(&self) -> bool {
        self.0.is_some()
    }
    pub(super) fn close(&mut self) {
        self.0 = None
    }
}

#[derive(Clone, Copy)]
enum Command {
    Action(Act),
    Panel(Panel),
    Ship(Kind),
    Build,
    Plan,
    More,
    Notes,
}

impl Command {
    // An explicit allow-list keeps future actions behind a click or Cross.
    fn flick(self) -> bool {
        matches!(
            self,
            Self::Action(Act::Tool(_) | Act::Inventory | Act::Fit | Act::Detail)
                | Self::Panel(_)
                | Self::Ship(_)
                | Self::Build
                | Self::More
                | Self::Notes
        )
    }
}

#[derive(Clone, Copy)]
struct Slot {
    name: &'static str,
    icon: Icon,
    command: Command,
    enabled: bool,
}

fn slots(mode: Mode, book: &Book) -> [Slot; 8] {
    use Command::{Action, Ship};
    use Icon::*;
    let slot = |name, icon, command, enabled| Slot {
        name,
        icon,
        command,
        enabled,
    };
    let edit = !book.page().locked;
    let connect = slot("Connect", Link, Action(Act::Tool(Tool::Connect)), edit);
    match mode {
        Mode::Quick => [
            slot("Build", Plus, Command::Build, edit),
            connect,
            slot("Redo", Redo, Action(Act::Redo), book.can_redo()),
            slot("Fleet", Fleet, Command::Panel(Panel::Fleet), true),
            slot("Diagrams", Pages, Action(Act::Inventory), true),
            slot("Fit view", Fit, Action(Act::Fit), true),
            slot("Undo", Undo, Action(Act::Undo), book.can_undo()),
            slot(
                "Note",
                Note,
                Action(Act::Tool(Tool::Place(Kind::Note))),
                edit,
            ),
        ],
        Mode::Selection => {
            let node = book.single().and_then(|id| book.page().node(id));
            let locked = book.selection.iter().all(|&id| book.page().locked(id));
            let detail = node.is_some_and(|n| n.detail.is_some());
            [
                slot(
                    "Inspect",
                    Inspector,
                    Command::Panel(Panel::Properties),
                    true,
                ),
                connect,
                slot("Duplicate", Copy, Action(Act::Duplicate), edit),
                slot(
                    if detail { "Open detail" } else { "New detail" },
                    Page,
                    Action(Act::Detail),
                    detail || node.is_some() && !locked,
                ),
                slot("Plan", Plan, Command::Plan, true),
                slot(
                    if locked { "Unlock" } else { "Lock" },
                    if locked { Unlock } else { Lock },
                    Action(Act::Lock),
                    edit,
                ),
                slot("More", More, Command::More, true),
                slot("Notes", Note, Command::Notes, book.single().is_some()),
            ]
        }
        Mode::Build { .. } => [
            Kind::Server,
            Kind::App,
            Kind::User,
            Kind::External,
            Kind::Cloud,
            Kind::Queue,
            Kind::Worker,
            Kind::Database,
        ]
        .map(|k| slot(k.name(), Plus, Ship(k), edit)),
    }
}

fn axis(index: usize) -> Vec2 {
    Vec2::angled(index as f32 * FRAC_PI_4 - FRAC_PI_2)
}

fn sector(v: Vec2) -> Option<usize> {
    (v != Vec2::ZERO).then(|| {
        let slot = ((v.angle() + FRAC_PI_2) / FRAC_PI_4).round() as i32;
        slot.rem_euclid(8) as usize
    })
}

struct Ring {
    center: Pos2,
    scale: f32,
}

impl Ring {
    fn new(screen: Rect, point: Pos2) -> Self {
        // The visual center may move in from a corner. The diagram anchor
        // always stays at the original click or reticle.
        let scale = (screen.size().min_elem() / 400.).clamp(0.01, 1.);
        Self {
            center: screen.shrink(195. * scale).clamp(point),
            scale,
        }
    }

    fn hit(&self, point: Pos2) -> Option<usize> {
        let delta = (point - self.center) / self.scale;
        (64.0..=186.)
            .contains(&delta.length())
            .then(|| sector(delta))
            .flatten()
    }
}

/// Prefer an aligned ship to a closer one nearly perpendicular to the
/// requested direction. Use visible targets before moving the camera.
fn nearest(book: &Book, view: &View, point: Pos2, direction: Vec2) -> Option<Pos2> {
    let current = view.hit(book.page(), point);
    book.page()
        .nodes
        .iter()
        .filter_map(|node| {
            let target = view.at(pos2(node.x, node.y));
            let delta = target - point;
            if current == Some(node.id) || delta.dot(direction) <= 0.5 {
                return None;
            }
            let score = delta.length() + delta.dot(direction.rot90()).abs() * 1.6;
            Some((!view.area.contains(target), score, target))
        })
        .min_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)))
        .map(|(_, _, target)| target)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sectors_match_at_all_edges_and_scales() {
        assert_eq!(sector(Vec2::ZERO), None);
        assert_eq!(sector(Vec2::UP), Some(0));
        assert_eq!(sector(Vec2::RIGHT), Some(2));
        for size in [vec2(1040., 780.), vec2(310., 240.)] {
            let screen = Rect::from_min_size(pos2(30., 40.), size);
            for anchor in [screen.left_top(), screen.right_bottom(), screen.center()] {
                let ring = Ring::new(screen, anchor);
                assert_eq!(ring.hit(ring.center), None);
                for i in 0..8 {
                    let ray = axis(i) * ring.scale;
                    assert!(screen.contains(ring.center + ray * 190.));
                    assert_eq!(ring.hit(ring.center + ray * 130.), Some(i));
                    assert_eq!(ring.hit(ring.center + ray * 191.), None);
                }
            }
        }
    }

    #[test]
    fn plan_history_locks_and_deletion_cannot_run_by_flick() {
        for action in [Act::Undo, Act::Redo, Act::Lock, Act::Delete] {
            assert!(!Command::Action(action).flick());
        }
        assert!(!Command::Plan.flick());
        assert!(Command::Action(Act::Fit).flick());
        assert!(Command::Ship(Kind::Server).flick());
    }

    #[test]
    fn hops_skip_current_and_favor_aligned_visible_targets() {
        let mut book = Book::new(station::examples::library());
        let view = View {
            area: Rect::from_min_size(Pos2::ZERO, vec2(800., 600.)),
            scale: 1.,
            center: Pos2::ZERO,
            ..Default::default()
        };
        let page = book.page_mut();
        page.links.clear();
        page.nodes = [(0., 0.), (55., 170.), (275., 0.), (440., 0.)]
            .map(|(x, y)| Node::new(Kind::App, x, y))
            .to_vec();
        let point = view.at(pos2(-30., 0.));
        assert_eq!(
            nearest(&book, &view, point, Vec2::RIGHT),
            Some(view.at(pos2(275., 0.)))
        );
        assert_eq!(nearest(&book, &view, point, Vec2::LEFT), None);
        assert_eq!(
            nearest(&book, &view, point, Vec2::DOWN),
            Some(view.at(pos2(55., 170.)))
        );
    }
}
