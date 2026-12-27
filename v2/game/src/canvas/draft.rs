//! Draw the prospective route in the same layer as the deployed bridges,
//! with the destination reticle above the ship and the labels kept clear.
use super::{View, along, arrow_site, conduits, docks, path_length, targeting};
use crate::{
    art::{BLUE, DEEP, FG, MINT, RED, line},
    icons::{Icon, glyph},
};
use bevy_egui::egui::{layers::ShapeIdx, *};
use station::{Arrows, Kind, Link, Node};

/// Gesture input runs after draw. Reserve one slot under the hulls so the
/// full draft can be painted there in this same pass, without a frame of lag.
#[derive(Clone, Copy)]
pub(super) struct Underlay {
    layer: LayerId,
    pass: u64,
    slot: ShapeIdx,
    note: Option<(ShapeIdx, ShapeIdx)>,
}

impl Underlay {
    pub(super) fn reserve(p: &Painter) -> Self {
        Self {
            layer: p.layer_id(),
            pass: p.ctx().cumulative_pass_nr(),
            slot: p.add(Shape::Noop),
            note: None,
        }
    }

    fn next(self, p: &Painter) -> ShapeIdx {
        p.ctx().graphics_mut(|g| g.entry(self.layer).next_idx())
    }

    pub(super) fn tooltip(
        &mut self,
        p: &Painter,
        draw: impl FnOnce() -> Option<Rect>,
    ) -> Option<Rect> {
        let start = self.next(p);
        let rect = draw()?;
        self.note = Some((start, self.next(p)));
        Some(rect)
    }

    fn paint(self, p: &Painter, draw: impl FnOnce()) {
        if self.layer != p.layer_id() || self.pass != p.ctx().cumulative_pass_nr() {
            return draw();
        }
        let start = self.next(p);
        draw();
        p.ctx().graphics_mut(|g| {
            let list = g.entry(self.layer);
            let mut shapes = Vec::with_capacity(list.next_idx().0 - start.0);
            for i in start.0..list.next_idx().0 {
                list.mutate_shape(ShapeIdx(i), |item| {
                    shapes.push(std::mem::replace(&mut item.shape, Shape::Noop));
                });
            }
            list.set(self.slot, p.clip_rect(), Shape::Vec(shapes));
        });
    }
}

impl View {
    /// A pending click-to-connect can rest on a destination for long enough
    /// to trigger its note. Remove only that overlay while constructing.
    pub(super) fn hide_note(&self, ctx: &Context) {
        let mut cache = self.cache.0.borrow_mut();
        if let Some(layer) = &mut cache.draft
            && layer.pass == ctx.cumulative_pass_nr()
            && let Some((a, b)) = layer.note.take()
        {
            ctx.graphics_mut(|g| {
                let list = g.entry(layer.layer);
                for i in a.0..b.0.min(list.next_idx().0) {
                    list.reset_shape(ShapeIdx(i));
                }
            });
            cache.preview = None;
        }
    }

    pub(crate) fn draft_source(&self, p: &Painter, node: &Node, locked: bool) {
        self.hide_note(p.ctx());
        let r = self.rect(node);
        let (icon, label, color) = if locked {
            (Icon::Lock, "Diagram locked", RED)
        } else if p.ctx().input(|i| i.pointer.primary_down()) {
            (Icon::Close, "Choose another node", RED)
        } else {
            (Icon::Link, "Choose destination", BLUE)
        };
        targeting::brackets(p, r, color);
        self.build_tag(p, r, icon, label, color);
    }

    /// Paint a proposed connection under the current frame's hulls. Both
    /// pointer and controller previews supply the projected route in order.
    pub fn draft_link(
        &self,
        p: &Painter,
        path: &[Pos2],
        link: &Link,
        target: Option<&Node>,
        moving_source: bool,
    ) {
        let [first, .., last] = path else { return };
        self.hide_note(p.ctx());
        let (pin, end) = if moving_source {
            (*last, *first)
        } else {
            (*first, *last)
        };
        let color = if target.is_some() { MINT } else { BLUE };
        let tube = self.tube_scale();
        let cache = self.cache.0.borrow();
        let bridge = || {
            let mut ghost = p.clone();
            ghost.set_opacity(if target.is_some() { 0.91 } else { 0.72 });
            // The editing port is outside a narrow hull. Let the artwork
            // cover the inner rail. Stop short of the open center of a ring.
            let dock = |key, pt: Pos2, next, moving| {
                if moving && target.is_none() {
                    return None;
                }
                let &(kind, frame) = cache.hulls.get(&key)?;
                let depth = if kind == Kind::Cloud { 0.33 } else { 0.12 };
                let radius = frame.size().min_elem() * depth;
                docks::Lead::trace(frame.center(), pt, next, |dir| {
                    Some(frame.center() + dir * radius)
                })
            };
            let docks = [
                dock(link.from, *first, path[1], moving_source),
                dock(link.to, *last, path[path.len() - 2], !moving_source),
            ];
            if link.kind == station::LinkKind::Bridge {
                conduits::orbit_link(&ghost, path, docks, color, tube, true, None);
            } else {
                self.wire(
                    &ghost,
                    path,
                    docks,
                    super::signals::Wire {
                        edge: link,
                        tint: color,
                        hot: true,
                        time: p.ctx().input(|i| i.time as f32),
                    },
                );
            }
            let len = path_length(path);
            if len < 26. * tube.max(0.86) {
                return;
            }
            let arrow = |key, reverse| {
                let caption = cache.tags.iter().find(|(id, _)| *id == key).map(|t| t.1);
                if let Some((tip, dir)) = arrow_site(path, reverse, caption, None, tube.max(1.5)) {
                    conduits::chevron(p, tip, dir, tube.max(0.65), color);
                }
            };
            if link.arrows != Arrows::None {
                arrow(link.to, false);
            }
            if link.arrows == Arrows::Both {
                arrow(link.from, true);
            }
            if self.motion && len > 72. {
                let t = p.ctx().input(|i| (i.time / 1.8).fract() as f32);
                let f = 0.13 + 0.74 * if moving_source { 1. - t } else { t };
                if let Some((q, dir)) = along(path, f) {
                    let rim = dir.rot90() * tube * 5.;
                    targeting::bloom(p, q, Vec2::splat(14. * tube), color.gamma_multiply(0.65));
                    line(p, q - rim, q + rim, FG, 1.6);
                }
            }
        };
        if let Some(layer) = cache.draft {
            layer.paint(p, bridge);
        } else {
            bridge();
        }
        let scale = tube.clamp(0.76, 1.24);
        p.circle(pin, 5. * scale, DEEP, Stroke::new(1.8 * scale, BLUE));
        p.circle_filled(pin, 1.9 * scale, FG);
        targeting::bloom(p, end, Vec2::splat(19. * scale), color.gamma_multiply(0.50));
        p.circle(end, 8. * scale, DEEP, Stroke::new(1.8 * scale, color));
        if let Some(node) = target {
            targeting::brackets(p, self.rect(node), color);
            glyph(p, Icon::Check, end, 14. * scale, color);
        } else {
            p.circle_filled(end, 2.1 * scale, FG);
        }
    }
}

#[test]
fn draft_is_under_the_hulls_and_only_the_hover_note_disappears() {
    let ctx = Context::default();
    let view = View {
        area: Rect::from_min_size(Pos2::ZERO, vec2(440., 220.)),
        motion: false,
        ..Default::default()
    };
    let d = station::examples::atlas().diagrams.remove(0);
    let path = [pos2(65., 120.), pos2(289., 120.)];
    let render = |time| {
        let input = RawInput {
            screen_rect: Some(view.area),
            time: Some(time),
            ..Default::default()
        };
        ctx.run(input, |ctx| {
            let p = ctx.debug_painter();
            let mut layer = Underlay::reserve(&p);
            p.circle_filled(path[0], 13., FG);
            let note = layer.tooltip(&p, || {
                p.rect_filled(view.area, 0., RED);
                Some(view.area)
            });
            view.cache.0.borrow_mut().draft = Some(layer);
            view.cache.0.borrow_mut().preview = note;
            view.draft_link(&p, &path, &d.links[0], Some(&d.nodes[1]), false);
            view.drawn_geometry(|_, _, rect| assert!(rect.is_none()));
        })
        .shapes
    };
    let shapes = render(1.);
    assert!(matches!(&shapes[0].shape, Shape::Vec(bridge) if !bridge.is_empty()));
    assert!(matches!(&shapes[1].shape, Shape::Circle(hull) if hull.radius == 13.));
    assert!(matches!(shapes[2].shape, Shape::Noop));
    assert!(shapes.iter().any(|s| matches!(
        &s.shape, Shape::Circle(check) if check.center == path[1] && check.stroke.color == MINT
    )));
    assert_eq!(
        shapes,
        render(1.75),
        "reduced motion keeps the preview still"
    );
}
