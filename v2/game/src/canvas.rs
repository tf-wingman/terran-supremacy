mod conduits;
mod construction;
mod docks;
mod draft;
mod operations;
mod signals;
mod structures;
mod targeting;
mod tender;

use crate::art::*;
use crate::icons::{Icon, glyph};
use bevy_egui::egui::*;
use station::{Diagram, Id as Key, Kind, Link, Node, geometry};
use std::{
    cell::{RefCell, RefMut},
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher},
    sync::Arc,
};

/// Bounded camera response keeps the celestial body in frame even after
/// a very long pan. The near star layer follows more of the camera travel.
struct SkyCamera {
    pan: Vec2,
    dolly: f32,
}

impl SkyCamera {
    fn new(center: Pos2, scale: f32) -> Self {
        Self {
            pan: vec2((center.x / 1350.).tanh(), (center.y / 920.).tanh()),
            dolly: (scale.log2() * 0.64).tanh(),
        }
    }

    fn uv(&self, source: Vec2, viewport: Vec2, focus: Vec2, t: f32) -> Rect {
        let scaled = viewport / source;
        let size = scaled / scaled.max_elem() * (0.936 - self.dolly * 0.042);
        let margin = Vec2::splat(1.) - size;
        let origin = margin * focus;
        let travel = origin.min(margin - origin).min(size * 0.024);
        let drift = vec2((t * 0.019).sin(), (t * 0.033).sin());
        let shift = (self.pan * 0.8 + drift * 0.18) * travel;
        Rect::from_min_size((origin + shift).to_pos2(), size)
    }

    fn stars(&self, rect: Rect) -> Rect {
        rect.expand2(rect.size() * (0.065 + 0.025 * self.dolly))
            .translate(-self.pan * rect.size() * 0.04)
    }

    /// Orbit's planet occupies the lower-left 590 × 305 source pixels.
    /// Keep the curved horizon above the ship palette without moving the
    /// black hole. Feather the two interior edges into the distant sky.
    fn horizon(&self, field: Rect, source: Vec2, texture: TextureId) -> Mesh {
        let scale =
            (field.height() / source.y).min(field.width() / 1250.) * (1.82 + 0.10 * self.dolly);
        let anchor =
            field.left_bottom() + vec2(-12. - self.pan.x * 10., 7. - self.pan.y * 6.) * scale;
        let mut mesh = Mesh::with_texture(texture);
        mesh.reserve_vertices(16);
        mesh.reserve_triangles(18);
        for (y, top) in [(305., 0.), (263., 0.45), (220., 1.), (0., 1.)] {
            for (x, side) in [(0., 1.), (480., 1.), (535., 0.5), (590., 0.)] {
                let offset = vec2(x, -y);
                mesh.vertices.push(epaint::Vertex {
                    pos: anchor + offset * scale,
                    uv: (offset / source + Vec2::DOWN).to_pos2(),
                    color: Color32::WHITE.gamma_multiply(top * side),
                });
            }
        }
        for row in 0..3 {
            for col in 0..3 {
                let i = row * 4 + col;
                mesh.add_triangle(i, i + 1, i + 4);
                mesh.add_triangle(i + 1, i + 5, i + 4);
            }
        }
        mesh
    }
}

/// The same projected routes drive drawing and hit-testing.
#[derive(Default)]
pub struct GeometryCache(RefCell<Projection>);

#[derive(Default)]
struct Projection {
    stamp: Option<(u64, u64)>,
    world: Vec<Vec<[f32; 2]>>,
    paths: Vec<Vec<Pos2>>,
    tags: Vec<(Key, Rect)>,
    hulls: HashMap<Key, (Kind, Rect)>,
    placements: HashMap<Key, Option<Rect>>,
    pixels_per_point: f32,
    preview: Option<Rect>,
    inspected: Option<Key>,
    overlays: Vec<Rect>,
    draft: Option<draft::Underlay>,
    feedback: targeting::Feedback,
    resizing: Option<(Key, usize)>,
}

/// Measure the lock as part of the label so its hit target matches the paint.
struct Caption {
    rect: Rect,
    text: Option<Arc<Galley>>,
    lock: f32,
    detail: bool,
    inlay: bool,
}

enum TagStyle {
    Diagram(Color32),
    Name(Option<Color32>),
    Protocol,
}

impl Caption {
    fn new(text: Option<Arc<Galley>>, locked: bool, scale: f32, padding: Vec2) -> Self {
        let lock = if locked { 16. * scale } else { 0. };
        let size = match &text {
            Some(g) => vec2(g.size().x + lock, g.size().y.max(lock)) + padding,
            None => Vec2::splat(lock + 4.),
        };
        Self {
            rect: Rect::from_center_size(Pos2::ZERO, size),
            text,
            lock,
            detail: false,
            inlay: false,
        }
    }

    fn paint(&self, p: &Painter, tint: Color32, style: TagStyle) {
        let center = self.rect.center();
        let text_size = self.text.as_ref().map_or(Vec2::ZERO, |g| g.size());
        match style {
            TagStyle::Diagram(border) => {
                p.rect_filled(
                    self.rect,
                    4.,
                    Color32::from_rgba_unmultiplied(7, 14, 24, 245),
                );
                outline(p, self.rect, border, 4.);
            }
            TagStyle::Name(_) if self.inlay => {}
            TagStyle::Name(accent) => targeting::field_tag(p, self.rect, accent, false),
            TagStyle::Protocol => targeting::field_tag(p, self.rect, None, true),
        }
        if self.lock > 0. {
            let q = center - vec2(text_size.x * 0.5 + 1., 0.);
            if self.detail {
                glyph(p, Icon::External, q, self.lock * 0.80, BLUE);
            } else {
                glyph(p, Icon::Lock, q, self.lock, AMBER);
            }
        }
        if let Some(g) = &self.text {
            let pos = center + vec2(self.lock * 0.5, 0.) - text_size * 0.5;
            // Center-aligned galleys have a negative left bearing.
            p.galley(pos - g.rect.min.to_vec2(), g.clone(), tint);
        }
    }
}

fn crosses(rect: Rect, path: &[Pos2]) -> bool {
    path.windows(2).any(|ab| {
        // Test the two box axes and the segment's normal. A bounding-box
        // test alone would rule out most useful space beside a diagonal.
        if !Rect::from_two_pos(ab[0], ab[1]).intersects(rect) {
            return false;
        }
        let normal = (ab[1] - ab[0]).rot90();
        (rect.center() - ab[0]).dot(normal).abs() <= rect.size().dot(normal.abs()) * 0.5
    })
}

fn obstruction(candidate: Rect, occupied: &[Rect], routes: &[Vec<Pos2>], gap: f32) -> f32 {
    let mut overlap = 0.;
    for rect in occupied {
        let shared = rect.intersect(candidate);
        if shared.is_positive() {
            overlap += shared.area();
        }
    }
    if routes.iter().any(|run| crosses(candidate.expand(gap), run)) {
        overlap += candidate.area() * 0.25;
    }
    overlap
}

fn inset_delta(tag: Rect, area: Rect) -> Vec2 {
    tag.min.max(area.min).min(area.max - tag.size()) - tag.min
}

/// Keep the full name until the hull center leaves the viewport, then
/// ease the offset back to zero as the rest of the name follows it out.
fn near_edge(tag: Rect, area: Rect) -> Rect {
    let delta = inset_delta(tag, area);
    let clipped = delta.x.abs();
    let x = clipped
        .min((tag.width() - clipped).max(0.))
        .copysign(delta.x);
    let y = if delta.y.abs() <= 10. { delta.y } else { 0. };
    tag.translate(vec2(x, y))
}

/// During a pan, slide along a long bridge instead of hopping between
/// sample points. Check the new anchor is still on the run after a bend.
fn slide_protocol(tag: Rect, area: Rect, center: Pos2, dir: Vec2, path: &[Pos2]) -> Rect {
    let delta = inset_delta(tag, area);
    let anchor = center + dir * delta.dot(dir);
    if delta.abs().max_elem() <= 10.
        || (delta.dot(dir.rot90()).abs() <= 10.
            && crosses(Rect::from_center_size(anchor, Vec2::splat(8.)), path))
    {
        tag.translate(delta)
    } else {
        tag
    }
}

fn clipped_area(tag: Rect, area: Rect) -> f32 {
    let visible = tag.intersect(area);
    tag.area()
        - if visible.is_positive() {
            visible.area()
        } else {
            0.
        }
}

/// A long protocol on a short, diagonal run can just graze the next ship.
/// Slide along the shallower overlap axis without drifting far from the run.
fn clear_protocol(tag: Rect, occupied: &[Rect], limit: f32) -> Rect {
    let mut result = tag;
    for block in occupied {
        // Reserved margins are six points around hulls, three around text.
        let block = block.shrink(2.5);
        if !block.intersects(result) {
            continue;
        }
        let d = result.center() - block.center();
        let overlap = (result.size() + block.size()) * 0.5 - d.abs();
        let offset = if overlap.x < overlap.y {
            vec2(overlap.x.copysign(d.x), 0.)
        } else {
            vec2(0., overlap.y.copysign(d.y))
        };
        let shifted = result.translate(offset);
        if tag.center().distance(shifted.center()) <= limit {
            result = shifted;
        }
    }
    result
}

/// Preserve a centered call sign. An entry port on the lower edge gets a
/// clear run to its arrow when the opposite side has enough room.
fn place_name(
    below: Rect,
    node: Rect,
    area: Rect,
    occupied: &[Rect],
    routes: &[Vec<Pos2>],
) -> Rect {
    let above = below.translate(vec2(0., 2. * (node.center().y - below.center().y)));
    let mut best = below;
    let mut least = f32::MAX;
    for candidate in [below, above] {
        let tag = near_edge(candidate, area);
        let cost = obstruction(tag, occupied, routes, 5.) + clipped_area(tag, area) * 2.;
        if cost < least {
            best = tag;
            least = cost;
        }
        if cost == 0. {
            break;
        }
    }
    best
}

/// Prefer the midpoint beside the run, then try both sides closer to each
/// endpoint. In a crowded drawing retain the least obstructed label.
fn link_caption(
    path: &[Pos2],
    size: Vec2,
    occupied: &[Rect],
    routes: &[Vec<Pos2>],
    gap: f32,
    area: Rect,
) -> Option<Rect> {
    let mut best = None;
    let mut least_overlap = f32::MAX;
    if area != Rect::EVERYTHING && !crosses(area.expand(6.), path) {
        return None;
    }
    let (offsets, stops): (&[f32], &[f32]) = if area == Rect::EVERYTHING {
        (&[0., size.y + 4.], &[0.5, 0.37, 0.63, 0.23, 0.77])
    } else {
        (
            &[0., size.y + 4., size.y * 0.75, size.y * 1.7],
            &[0.5, 0.37, 0.63, 0.23, 0.77, 0.1, 0.9],
        )
    };
    for &extra in offsets {
        for &progress in stops {
            let (center, dir) = along(path, progress)?;
            let mut normal = dir.rot90();
            if normal.y > 0.5 {
                normal = -normal;
            }
            let offset = normal * (gap + extra + normal.abs().dot(size) * 0.5);
            for pos in [center + offset, center - offset] {
                let mut candidate = Rect::from_center_size(pos, size);
                if area != Rect::EVERYTHING {
                    candidate = slide_protocol(candidate, area, center, dir, path);
                    candidate = clear_protocol(candidate, occupied, gap * 1.5);
                }
                let overlap = obstruction(candidate, occupied, routes, gap * 0.55)
                    + clipped_area(candidate, area) * 2.;
                if overlap == 0. {
                    return Some(candidate);
                }
                if overlap < least_overlap {
                    best = Some(candidate);
                    least_overlap = overlap;
                }
            }
        }
    }
    best
}

struct PreviewSpace<'a> {
    occupied: &'a [Rect],
    routes: &'a [Vec<Pos2>],
    overlays: &'a [Rect],
}

fn preview_rect(pt: Pos2, size: Vec2, area: Rect, space: PreviewSpace<'_>) -> Rect {
    let mut best = Rect::NOTHING;
    let mut score = f32::MAX;
    for align in [
        Align2::LEFT_BOTTOM,
        Align2::LEFT_TOP,
        Align2::RIGHT_BOTTOM,
        Align2::RIGHT_TOP,
        Align2::CENTER_BOTTOM,
        Align2::CENTER_TOP,
        Align2::LEFT_CENTER,
        Align2::RIGHT_CENTER,
    ] {
        let outer = align.anchor_size(pt, size + Vec2::splat(36.));
        let pos = (outer.min + Vec2::splat(18.))
            .min(area.max - size)
            .max(area.min);
        let candidate = Rect::from_min_size(pos, size);
        let mut cost = obstruction(candidate, space.occupied, space.routes, 6.)
            + 10. * obstruction(candidate.expand(5.), space.overlays, &[], 0.);
        if candidate.expand(10.).contains(pt) {
            cost += candidate.area() * 3.;
        }
        if cost < score {
            best = candidate;
            score = cost;
        }
    }
    best
}

/// Walk back from a port along the actual route, clearing the node caption
/// and the bend handle. This works for bottom-entry curves and both directions.
fn arrow_site(
    path: &[Pos2],
    reverse: bool,
    caption: Option<Rect>,
    handle: Option<Pos2>,
    size: f32,
) -> Option<(Pos2, Vec2)> {
    let length = path_length(path);
    if length <= 0.001 {
        return None;
    }
    let mut distance = (7. * size).min(length * 0.2);
    loop {
        let fraction = distance / length;
        let (tip, dir) = along(path, if reverse { fraction } else { 1. - fraction })?;
        let dir = if reverse { -dir } else { dir };
        let under_name = caption.is_some_and(|r| r.expand(6. * size).contains(tip));
        let under_handle =
            handle.is_some_and(|q| q.distance(tip - dir * (5. * size)) < 9. + 5. * size);
        if distance >= length * 0.70 || !(under_name || under_handle) {
            return Some((tip, dir));
        }
        distance = (distance + 3.).min(length * 0.70);
    }
}

fn note(p: &Painter, n: &Node, rect: Rect, scale: f32) {
    conventional(p, n.kind, rect, AMBER, Color32::from_rgb(58, 45, 30));
    let body = rect.shrink2(vec2(8., 5.));
    if !body.is_positive() {
        return;
    }
    let p = p.with_clip_rect(body);
    // The fold scales with the note, while type scales more slowly with zoom.
    let fold = rect.min + rect.size() * vec2(0.78, 0.23);
    let title_width = (fold.x - body.left() - 4.).max(1.);
    let mut title = text::LayoutJob::simple(n.label.clone(), font(15. * scale), AMBER, title_width);
    title.wrap.max_rows = 1;
    let heading = p.layout_job(title);
    let y = (body.top() + heading.size().y).max(fold.y) + 3.;
    p.galley(body.min, heading, AMBER);
    let font = FontId::proportional(12.5 * scale);
    let rows = (body.bottom() - y) / p.fonts_mut(|fonts| fonts.row_height(&font));
    if rows >= 1. {
        let mut job = text::LayoutJob::simple(n.note.clone(), font, FG, body.width());
        job.wrap.max_rows = rows as usize;
        p.galley(pos2(body.left(), y), p.layout_job(job), FG);
    }
}

fn idle_pointer(ctx: &Context) -> Option<Pos2> {
    if ctx.wants_keyboard_input() {
        return None;
    }
    ctx.input(|i| {
        let pointer = &i.pointer;
        pointer.hover_pos().filter(|_| {
            !pointer.any_down()
                && pointer.time_since_last_movement() >= 0.55
                && pointer.time_since_last_click() >= 0.55
                && i.smooth_scroll_delta == Vec2::ZERO
        })
    })
}

#[derive(Clone, Copy, PartialEq, Debug, Default, serde::Serialize, serde::Deserialize)]
pub enum Sky {
    #[default]
    Orbit,
    WhiteHole,
    Gravastar,
    DeepSpace,
}
impl Sky {
    /// Project the gravastar on the starboard side, clear of the mission log.
    /// Mirror after computing the crop so the sky pans with the other layers.
    pub fn texture_uv(self, mut crop: Rect) -> Rect {
        if self == Self::Gravastar {
            crop.min.x = 1. - crop.min.x;
            crop.max.x = 1. - crop.max.x;
        }
        crop
    }
}

pub struct View {
    pub scale: f32,
    pub center: Pos2,
    pub area: Rect,
    pub flat: bool,
    pub sky: Sky,
    pub grid: bool,
    pub motion: bool,
    pub snap: bool,
    pub labels: bool,
    /// Controller / keyboard focus can be the opposite end of a selected
    /// lane. A mouse selection keeps its separate editing handles.
    pub target: Option<Key>,
    #[doc(hidden)]
    pub cache: GeometryCache,
}
impl Default for View {
    fn default() -> Self {
        Self {
            scale: 1.,
            center: Pos2::ZERO,
            area: Rect::NOTHING,
            flat: false,
            sky: Sky::Orbit,
            grid: true,
            motion: true,
            snap: true,
            labels: true,
            target: None,
            cache: GeometryCache::default(),
        }
    }
}

impl View {
    pub fn fit(&mut self, d: &Diagram) {
        let mut bounds = Rect::NOTHING;
        for n in &d.nodes {
            let mut r = Rect::from_center_size(pos2(n.x, n.y), vec2(n.w, n.h));
            r.max.y += 40.;
            bounds = bounds.union(r);
        }
        for e in &d.links {
            for point in self.path(d, e) {
                bounds.extend_with(point.into());
            }
        }
        if !bounds.is_positive() {
            self.center = Pos2::ZERO;
            self.scale = 1.;
            return;
        }
        self.center = bounds.center();
        let available = self.area.size();
        let padding = (available * 0.10).clamp(vec2(58., 56.), vec2(220., 180.));
        self.scale = ((available - padding) / bounds.size())
            .min_elem()
            .clamp(0.08, 3.2);
    }
    pub fn at(&self, q: Pos2) -> Pos2 {
        self.area.center() + (q - self.center) * self.scale
    }
    pub fn world(&self, q: Pos2) -> Pos2 {
        self.center + (q - self.area.center()) / self.scale
    }
    pub fn zoom(&mut self, factor: f32, focus: Pos2) {
        let before = self.world(focus);
        self.scale = (self.scale * factor).clamp(0.08, 4.);
        self.center += before - self.world(focus);
    }
    pub fn rect(&self, n: &Node) -> Rect {
        Rect::from_center_size(self.at(pos2(n.x, n.y)), vec2(n.w, n.h) * self.scale)
    }
    fn tube_scale(&self) -> f32 {
        self.scale.sqrt().clamp(0.4, 1.65)
    }
    fn ship_frame(&self, r: Rect) -> Rect {
        r.expand((r.size().min_elem() * 0.065).min(5. * self.tube_scale().max(0.86)))
    }
    pub fn ports(&self, n: &Node) -> [Pos2; 4] {
        let r = self.rect(n);
        [
            r.left_center(),
            r.center_top(),
            r.right_center(),
            r.center_bottom(),
        ]
    }
    /// World coordinates of the current view's rails. The fleet projection
    /// never writes its generated turns back to the source diagram.
    pub fn path(&self, d: &Diagram, edge: &Link) -> Vec<[f32; 2]> {
        if self.flat {
            geometry::path(d, edge)
        } else {
            geometry::orbital_path(d, edge)
        }
    }
    /// Screen coordinates for one bridge, including an uncommitted preview.
    pub fn route(&self, d: &Diagram, edge: &Link) -> Vec<Pos2> {
        self.path(d, edge)
            .into_iter()
            .map(|q| self.at(q.into()))
            .collect()
    }
    // Live drags and controller previews can move geometry between saved
    // revisions. Sharing routes depends only on these inputs.
    fn route_stamp(&self, d: &Diagram) -> u64 {
        let mut graph = DefaultHasher::new();
        (d.id, self.flat).hash(&mut graph);
        for n in &d.nodes {
            (n.id, n.kind as u8).hash(&mut graph);
            [n.x, n.y, n.w, n.h].map(f32::to_bits).hash(&mut graph);
        }
        for e in &d.links {
            (e.id, e.from, e.to, e.from_port, e.to_port, e.route as u8).hash(&mut graph);
            e.bend.map(|b| b.map(f32::to_bits)).hash(&mut graph);
            e.trace.start.map(|b| b.map(f32::to_bits)).hash(&mut graph);
            e.trace.end.map(|b| b.map(f32::to_bits)).hash(&mut graph);
            e.trace.via.len().hash(&mut graph);
            for p in &e.trace.via {
                p.map(f32::to_bits).hash(&mut graph);
            }
        }
        graph.finish()
    }
    fn routes(&self, d: &Diagram) -> Vec<Vec<[f32; 2]>> {
        d.links.iter().map(|e| self.path(d, e)).collect()
    }
    fn projection(&self, d: &Diagram) -> RefMut<'_, Projection> {
        let mut screen = DefaultHasher::new();
        (d.locked, self.labels).hash(&mut screen);
        let origin = self.at(Pos2::ZERO);
        [
            origin.x,
            origin.y,
            self.scale,
            self.area.width(),
            self.area.height(),
        ]
        .map(f32::to_bits)
        .hash(&mut screen);
        for n in &d.nodes {
            (n.locked, &n.label, &n.stack, n.detail).hash(&mut screen);
        }
        for e in &d.links {
            (
                e.locked,
                &e.label,
                e.kind,
                e.trace.label.map(|b| b.map(f32::to_bits)),
            )
                .hash(&mut screen);
        }
        let mut view = self.cache.0.borrow_mut();
        let stamp = (self.route_stamp(d), screen.finish());
        // Pan, zoom, label changes and locks never rerun obstacle routing.
        if view.stamp.is_none_or(|last| last.0 != stamp.0) {
            view.world = self.routes(d);
        }
        if view.stamp != Some(stamp) {
            view.paths = view
                .world
                .iter()
                .map(|run| run.iter().map(|&q| self.at(q.into())).collect())
                .collect();
            view.tags.clear();
            view.hulls.clear();
            view.placements.clear();
            view.preview = None;
            view.stamp = Some(stamp);
        }
        view
    }
    fn handle(&self, edge: &Link, path: &[Pos2]) -> Option<Pos2> {
        if path.len() < 2 {
            return None;
        }
        edge.trace
            .via
            .first()
            .copied()
            .or(edge.bend)
            .map(|b| self.at(b.into()))
            .or_else(|| along(path, 0.5).map(|(q, _)| q))
    }
    /// Screen position shared by the visible handle and the gesture layer.
    pub fn link_handle(&self, d: &Diagram, edge: &Link) -> Option<Pos2> {
        self.handle(edge, &self.route(d, edge))
    }
    /// Supply the previous frame's HUD bounds before draw. Suppress only
    /// the inspected item's note, leaving its ports and handles interactive.
    pub fn note_context(&self, inspected: Option<Key>, overlays: &[Rect]) {
        let mut cache = self.cache.0.borrow_mut();
        cache.inspected = inspected;
        cache.overlays.clear();
        cache.overlays.extend_from_slice(overlays);
    }
    /// Read the last projected paths in link order, visible caption bounds
    /// and open note preview. Call after draw. Do not reproject via hit or
    /// draw from the callback while these screen coordinates are borrowed.
    pub fn drawn_geometry<R>(
        &self,
        f: impl FnOnce(&[Vec<Pos2>], &[(Key, Rect)], Option<Rect>) -> R,
    ) -> R {
        let cache = self.cache.0.borrow();
        f(&cache.paths, &cache.tags, cache.preview)
    }
    /// Reuse world paths on secondary surfaces when the graph matches.
    /// A chart of a different revision must never evict the active preview.
    pub fn with_world_paths<R>(&self, d: &Diagram, draw: impl FnOnce(&[Vec<[f32; 2]>]) -> R) -> R {
        let cache = self.cache.0.borrow();
        if cache
            .stamp
            .is_some_and(|(stamp, _)| stamp == self.route_stamp(d))
        {
            draw(&cache.world)
        } else {
            drop(cache);
            draw(&self.routes(d))
        }
    }
    /// Visible area of node and link captions covered by a proposed overlay,
    /// in square screen points. Exclude transient notes so a hovering
    /// pointer can't push the HUD away and then back again.
    pub fn labels_in(&self, zone: Rect) -> f32 {
        let zone = self.area.intersect(zone);
        self.drawn_geometry(|_, tags, _| {
            tags.iter()
                .map(|(_, tag)| tag.intersect(zone))
                .filter(|r| r.is_positive())
                .map(|r| r.area())
                .sum()
        })
    }

    pub fn hit(&self, d: &Diagram, pt: Pos2) -> Option<Key> {
        self.hit_for(d, pt, false)
    }

    pub(crate) fn hit_for(&self, d: &Diagram, pt: Pos2, connecting: bool) -> Option<Key> {
        // At overview zoom two six-point hit margins can completely cover
        // a short rail. Defer only the invisible padding. Keep the full
        // drop target for an active connection and the handles themselves.
        let mut margin = None;
        for n in d.nodes.iter().rev() {
            let r = self.rect(n);
            if structures::hit(n, r, pt, true) {
                if connecting
                    || self.flat
                    || r.expand(2.).contains(pt)
                    || self.ports(n).iter().any(|q| q.distance(pt) <= 4.)
                {
                    return Some(n.id);
                }
                margin.get_or_insert(n.id);
            }
        }
        let projection = self.projection(d);
        // A visible protocol wins over an adjacent nameplate's hot margin.
        for pad in [0., 2.] {
            for &(id, tag) in projection.tags.iter().rev() {
                if tag.expand(pad).contains(pt) {
                    return Some(id);
                }
            }
        }
        let radius = if margin.is_some() { 3. } else { 8. };
        for (e, path) in d.links.iter().zip(&projection.paths).rev() {
            if path.windows(2).any(|w| {
                let d = w[1] - w[0];
                let t = ((pt - w[0]).dot(d) / d.length_sq().max(0.001)).clamp(0., 1.);
                pt.distance(w[0] + d * t) < radius
            }) {
                return Some(e.id);
            }
        }
        margin.or_else(|| {
            d.nodes
                .iter()
                .rev()
                .find(|n| structures::hit(n, self.rect(n), pt, false))
                .map(|n| n.id)
        })
    }
    fn node_caption(&self, p: &Painter, n: &Node, locked: bool, size: f32) -> Option<Caption> {
        let show = self.labels && self.scale >= 0.28 && !matches!(n.kind, Kind::Text | Kind::Note);
        if !show && !locked {
            return None;
        }
        if show && structures::wide(n) {
            let r = self.rect(n);
            let badge = locked || n.detail.is_some();
            let pad = vec2(8., 4.) * size;
            let width = if self.flat {
                match n.kind {
                    Kind::User => r.width() - r.height() * 0.7,
                    Kind::Gateway | Kind::Model => r.width() * 0.72,
                    Kind::Process | Kind::External | Kind::Queue => r.width() * 0.79,
                    _ => r.width() * 0.94,
                }
            } else {
                r.width()
            };
            let room = vec2(
                width - pad.x - if badge { 16. * size } else { 0. },
                r.height() * 0.69,
            );
            let g = structures::manifest(p, n, self.scale, room);
            let mut tag = Caption::new(Some(g), badge, size, pad);
            tag.detail = !locked && n.detail.is_some();
            tag.inlay = self.flat;
            let mut location = if self.flat {
                r.center()
            } else {
                r.center_bottom() + vec2(0., 4. * self.scale)
            };
            if self.flat {
                match n.kind {
                    Kind::User => location.x += r.height() * 0.35,
                    Kind::Database | Kind::Wallet | Kind::Bucket => location.y += r.height() * 0.12,
                    _ => {}
                }
            }
            tag.rect.set_center(location);
            return Some(tag);
        }
        let (height, padding) = if self.flat {
            (17. * size, vec2(16., 6.))
        } else {
            let padding = vec2(12., 4.) * (self.scale * 1.4).clamp(0.67, 1.);
            ((17.5 * self.scale.sqrt()).clamp(13., 24.), padding)
        };
        let r = self.rect(n);
        let badge = locked || n.detail.is_some();
        if n.kind == Kind::Decision && show && !n.label.trim().is_empty() {
            let fraction = if n.label.contains('\n') {
                vec2(0.41, 0.33)
            } else {
                vec2(0.53, 0.21)
            };
            let room = r.size() * fraction - vec2(if badge { 16. * size } else { 0. }, 0.);
            let text = structures::manifest(p, n, self.scale, room);
            let mut tag = Caption::new(Some(text), badge, size, padding);
            if targeting::fits_decision(r, tag.rect.size() - padding) {
                tag.inlay = true;
                tag.detail = !locked && n.detail.is_some();
                tag.rect.set_center(r.center());
                return Some(tag);
            }
        }
        let name = show
            .then(|| p.layout_no_wrap(shorten(&n.label.replace('\n', " "), 26), font(height), FG));
        let mut tag = Caption::new(name, badge, size, padding);
        tag.detail = !locked && n.detail.is_some();
        let center = if show {
            r.center_bottom() + vec2(0., tag.rect.height() * 0.5 + (9. * size).max(7.))
        } else {
            r.right_top() + vec2(-1., 1.) * tag.rect.size() * 0.5
        };
        tag.rect.set_center(center);
        Some(tag)
    }
    fn preview(
        &self,
        p: &Painter,
        d: &Diagram,
        id: Key,
        pt: Pos2,
        space: PreviewSpace<'_>,
    ) -> Option<Rect> {
        let (label, stack, note, limit) = if let Some(n) = d.node(id) {
            (&n.label, n.stack.trim(), n.note.trim(), 26)
        } else {
            let e = d.link(id)?;
            (&e.label, "", e.note.trim(), 22)
        };
        if stack.is_empty() && note.is_empty() && self.labels && label.chars().count() <= limit {
            return None;
        }
        let width = (self.area.width() - 60.).clamp(80., 245.);
        let mut job = text::LayoutJob::simple(shorten(label, 64), font(15.), FG, width);
        job.wrap.max_rows = 6;
        for (body, color) in [(stack, BLUE), (note, FG)] {
            if !body.is_empty() {
                let prefix = if job.text.is_empty() { "" } else { "\n" };
                let excerpt = body.chars().take(350).collect::<String>();
                job.append(
                    &format!("{prefix}{excerpt}"),
                    0.,
                    TextFormat::simple(FontId::proportional(13.), color),
                );
            }
        }
        if job.text.is_empty() {
            return None;
        }
        let g = p.layout_job(job);
        let size = g.size() + vec2(42., 17.);
        let tip = preview_rect(pt, size, self.area.shrink(6.), space);
        p.rect_filled(tip, 5., PANEL);
        outline(p, tip, LINE, 5.);
        glyph(p, Icon::Note, tip.min + vec2(16., 17.), 15., BLUE);
        p.galley(tip.min + vec2(30., 8.), g, FG);
        Some(tip)
    }
    fn background(&self, p: &Painter, art: &Art, t: f32) {
        let r = self.area;
        p.rect_filled(r, 0., if self.flat { PANEL } else { DEEP });
        if !self.flat && r.is_positive() {
            let sky = if self.motion {
                SkyCamera::new(self.center, self.scale)
            } else {
                SkyCamera::new(Pos2::ZERO, 1.)
            };
            if let Some((texture, focus)) = art.backdrop(p.ctx(), self.sky) {
                let uv = sky.uv(texture.size_vec2(), r.size(), focus, t);
                p.image(texture.id(), r, self.sky.texture_uv(uv), Color32::WHITE);
                if self.sky == Sky::Orbit {
                    let limb = sky.horizon(r, texture.size_vec2(), texture.id());
                    p.with_clip_rect(r).add(Shape::mesh(limb));
                }
                p.rect_filled(r, 0., Color32::from_rgba_unmultiplied(6, 19, 37, 72));
            }
            stars(&p.with_clip_rect(r), sky.stars(r), t);
        }
        if self.grid {
            let mut step = 32. * self.scale;
            while step < 22. {
                step *= 2.
            }
            let origin = self.at(Pos2::ZERO) - r.min;
            let mut x = origin.x.rem_euclid(step);
            let tint =
                Color32::from_rgba_unmultiplied(137, 185, 225, if self.flat { 28 } else { 16 });
            while x < r.width() {
                line(
                    p,
                    r.min + vec2(x, 0.),
                    r.left_bottom() + vec2(x, 0.),
                    tint,
                    1.,
                );
                x += step;
            }
            let mut y = origin.y.rem_euclid(step);
            while y < r.height() {
                line(
                    p,
                    r.min + vec2(0., y),
                    r.right_top() + vec2(0., y),
                    tint,
                    1.,
                );
                y += step;
            }
        }
    }
    pub fn draw(
        &self,
        p: &Painter,
        art: &Art,
        d: &Diagram,
        selected: &[Key],
        hover: Option<Key>,
        time: f32,
    ) {
        let t = if self.motion { time } else { 0. };
        self.background(p, art, t);
        let tube_scale = self.tube_scale();
        let size = tube_scale.max(0.86);
        let mut projection = self.projection(d);
        let corner = hover
            .filter(|id| !self.flat && !d.locked && selected.contains(id))
            .and_then(|id| d.node(id))
            .filter(|node| !node.locked)
            .map(|node| (node.id, self.rect(node)));
        let focus = targeting::resize_focus(p.ctx(), &mut projection.resizing, corner);
        if projection.pixels_per_point != p.pixels_per_point() {
            projection.placements.clear();
            projection.pixels_per_point = p.pixels_per_point();
        }
        let Projection {
            paths,
            world,
            tags,
            hulls,
            placements,
            feedback,
            draft,
            inspected,
            overlays,
            preview,
            ..
        } = &mut *projection;
        feedback.update(d, selected, (self.motion && !self.flat).then_some(t));
        tags.clear();
        let field = if self.flat {
            Rect::EVERYTHING
        } else {
            self.area.shrink(3.)
        };
        let mut occupied: Vec<_> = d
            .nodes
            .iter()
            .map(|n| {
                let r = self.rect(n);
                if n.kind.backdrop() || n.kind == Kind::Lifeline {
                    structures::header(n, r)
                } else {
                    r
                }
            })
            .map(|r| r.expand(6.))
            .collect();
        let mut captions = HashMap::new();
        for n in &d.nodes {
            let r = self.rect(n);
            if structures::special(n.kind) {
                if self.area.intersects(r) {
                    self.foundation(p, n, color(n.color));
                }
                continue;
            }
            if !self.flat && n.kind.ship() {
                hulls.entry(n.id).or_insert_with(|| {
                    let frame = if structures::wide(n) && self.labels {
                        let mut frame = r;
                        frame.max.y -= r.height() * 0.10;
                        frame
                    } else {
                        r
                    };
                    (n.kind, self.ship_frame(frame))
                });
            }
            if let Some(mut tag) = self.node_caption(p, n, d.locked || n.locked, size) {
                if !self.flat && tag.text.is_some() && !tag.inlay && !structures::wide(n) {
                    let placed = placements
                        .entry(n.id)
                        .or_insert_with(|| Some(place_name(tag.rect, r, field, &occupied, paths)));
                    tag.rect = placed.unwrap_or(tag.rect);
                }
                occupied.push(tag.rect.expand(3.));
                captions.insert(n.id, tag);
            }
        }
        let mut link_labels = Vec::new();
        let mut sockets = Vec::new();
        let mut directions = Vec::new();
        let mut handles = Vec::new();
        for ((e, path), route) in d.links.iter().zip(paths.iter()).zip(world.iter()) {
            let chosen = selected.contains(&e.id);
            let c = if chosen { AMBER } else { signals::tint(e) };
            if path.len() < 2 {
                continue;
            }
            let connected = !self.flat
                && self
                    .target
                    .is_some_and(|id| selected == [id] && (e.from == id || e.to == id));
            let hot = chosen || connected || hover == Some(e.id);
            let mut dock = |key, port, next| {
                let &(kind, frame) = hulls.get(&key)?;
                let socket = docks::Socket::new(art, kind, frame, port, next, tube_scale, c)?;
                let lead = socket.endpoint();
                if e.kind == station::LinkKind::Bridge {
                    sockets.push(socket);
                }
                Some(lead)
            };
            let last = path.len() - 1;
            let docks = [
                dock(e.from, path[0], path[1]),
                dock(e.to, path[last], path[last - 1]),
            ];
            if e.kind != station::LinkKind::Bridge {
                self.wire(
                    p,
                    path,
                    docks,
                    signals::Wire {
                        edge: e,
                        tint: c,
                        hot,
                        time: t,
                    },
                );
            } else if self.flat {
                let width = if hot { 3.0_f32 } else { 1.75 };
                p.add(Shape::line(path.clone(), Stroke::new(width, c)));
            } else {
                let traffic = self.motion.then_some(conduits::Traffic {
                    time: t,
                    world: route,
                    link: e,
                });
                conduits::orbit_link(p, path, docks, c, tube_scale, hot, traffic);
            }
            let locked = d.locked || e.locked;
            let handle = if chosen && !locked && self.target.is_none() {
                self.handle(e, path)
            } else {
                None
            };
            if e.arrows != station::Arrows::None {
                let mut point_to = |key, reverse| {
                    let tag = captions.get(&key).map(|tag| tag.rect);
                    if let Some((tip, dir)) = arrow_site(path, reverse, tag, handle, size) {
                        directions.push((tip, dir, c));
                    }
                };
                point_to(e.to, false);
                if e.arrows == station::Arrows::Both {
                    point_to(e.from, true);
                }
            }
            let show = self.labels && self.scale > 0.34 && !e.label.is_empty();
            if show || locked {
                let (height, padding, tint) = if self.flat {
                    (14. * size, vec2(10., 4.), c)
                } else {
                    let tint = if c == BLUE {
                        Color32::from_rgb(123, 224, 255)
                    } else {
                        c
                    };
                    let padding = vec2(8., 3.) * (self.scale * 1.4).clamp(0.5, 1.);
                    ((13. * tube_scale).clamp(11., 13.), padding, tint)
                };
                let text = show.then(|| {
                    if e.trace.label.is_some() {
                        let units = if e.kind.sequence() { 15. } else { 14. };
                        let face = FontId::proportional((units * self.scale).clamp(9.5, 21.));
                        p.layout_no_wrap(e.label.clone(), face, tint)
                    } else {
                        p.layout_no_wrap(shorten(&e.label, 22), FontId::proportional(height), tint)
                    }
                });
                let lock_scale = if self.flat || !show {
                    size
                } else {
                    tube_scale.max(0.74)
                };
                let mut tag = Caption::new(text, locked, lock_scale, padding);
                let placed = placements.entry(e.id).or_insert_with(|| {
                    if let Some(offset) = e.trace.label {
                        signals::label(path, tag.rect.size(), offset, self.scale)
                            .map(|r| clear_protocol(r, &occupied, 13. * size))
                    } else {
                        link_caption(path, tag.rect.size(), &occupied, paths, 9. * size, field)
                    }
                });
                if let Some(rect) = *placed {
                    tag.rect = rect;
                    occupied.push(rect.expand(3.));
                    tags.push((e.id, rect));
                    link_labels.push((tag, tint));
                }
            }
            if let Some(q) = handle {
                handles.push(q);
                handles.extend(e.trace.via.iter().skip(1).map(|&pt| self.at(pt.into())));
            }
        }
        *draft = (!self.flat).then(|| draft::Underlay::reserve(p));
        for socket in &sockets {
            socket.cast_shadow(p, art);
        }
        for socket in sockets {
            socket.paint(p);
        }
        // Reciprocal links can share the same physical port. Finish every
        // truss before painting the direction and editing overlays.
        for (tip, dir, c) in directions {
            if self.flat {
                arrow(p, tip, dir, 11. * size, c);
            } else {
                conduits::chevron(p, tip, dir, tube_scale.max(0.55), c);
            }
        }
        for (tag, c) in link_labels {
            let style = if self.flat || tag.text.is_none() {
                TagStyle::Diagram(c.gamma_multiply(0.28))
            } else {
                TagStyle::Protocol
            };
            tag.paint(p, c, style);
        }
        for q in handles {
            p.circle(q, 5., DEEP, Stroke::new(2.0_f32, AMBER));
            p.circle_filled(q, 2., FG);
        }
        for (i, n) in d.nodes.iter().enumerate() {
            let r = self.rect(n);
            let sel = selected.contains(&n.id);
            let hot = hover == Some(n.id);
            let locked = d.locked || n.locked;
            let tracked = self.target == Some(n.id);
            let c = if locked || tracked {
                AMBER
            } else {
                color(n.color)
            };
            if !self.area.intersects(r.expand(68.)) {
                continue;
            }
            let ship = hulls.get(&n.id);
            if structures::special(n.kind) {
                if let Some(caption) = self.structure(p, art, n, c, locked) {
                    tags.push((n.id, caption));
                }
            } else if let Some(&(_, frame)) = ship {
                let offset = if self.motion {
                    (t * 1.34 + i as f32 * 2.7).sin() * (r.height() * 0.025).min(2.)
                } else {
                    0.
                };
                let span = r.size().min_elem();
                targeting::bloom(
                    p,
                    r.center(),
                    Vec2::splat(span * 0.88),
                    c.gamma_multiply(if tracked {
                        0.37
                    } else if sel || hot {
                        0.24
                    } else {
                        0.145
                    }),
                );
                if let Some(age) = feedback.ignition(n.id, t) {
                    targeting::ignite(p, r, c, age);
                }
                let hull = frame.translate(vec2(0., offset));
                let draw = || art.ship(p, n.kind, hull);
                // Active work already has a dedicated construction drone.
                if sel
                    && !locked
                    && selected.len() == 1
                    && self.motion
                    && self.scale > 1.85
                    && span >= 130.
                {
                    tender::inspect(p, hull, t, self.scale, draw);
                } else {
                    draw();
                }
            } else if self.flat && structures::wide(n) {
                structures::flat_component(p, n, r, c);
            } else if n.kind == Kind::Decision && !self.flat {
                let inlay = captions.get(&n.id).is_some_and(|tag| tag.inlay);
                targeting::decision(p, r, c, inlay);
            } else if n.kind == Kind::Note && !self.flat {
                targeting::note(p, n, r, tube_scale, locked);
            } else if n.kind == Kind::Note {
                note(p, n, r, size);
            } else if n.kind == Kind::Text {
                text(
                    p,
                    r.center(),
                    Align2::CENTER_CENTER,
                    &n.label,
                    17. * size,
                    if n.color == 0 { FG } else { c },
                );
            } else {
                conventional(p, n.kind, r, c, Color32::from_rgb(15, 39, 59));
            }
            // Paint the reticle under the caption even during the closing arc.
            let ring = tracked && !self.flat && ship.is_some();
            if ring {
                targeting::track(p, r, t, feedback.acquisition(n.id, t));
            }
            if let Some(tag) = captions.get(&n.id) {
                tags.push((n.id, tag.rect));
                let style = if (self.flat && !tag.inlay) || tag.text.is_none() {
                    TagStyle::Diagram(if sel { c } else { LINE })
                } else {
                    TagStyle::Name((sel || tracked).then_some(c))
                };
                tag.paint(p, FG, style);
            }
            if !ring && (sel || hot || tracked) {
                let tint = if sel { c } else { c.gamma_multiply(0.65) };
                if self.flat {
                    outline(p, r, tint, 4.);
                } else {
                    targeting::brackets(p, r, tint);
                    if ship.is_some() && sel {
                        targeting::lock_on(p, r, tint, t, feedback.acquisition(n.id, t));
                    }
                }
                if sel && !locked && self.target.is_none() {
                    for (index, q) in targeting::corners(r).into_iter().enumerate() {
                        if !self.flat && focus != Some((n.id, index)) {
                            continue;
                        }
                        let handle = Rect::from_center_size(q, Vec2::splat(7.));
                        p.rect_filled(handle, 1., DEEP);
                        outline(p, handle, c, 1.);
                    }
                }
                if !d.locked && self.target.is_none() {
                    for q in self.ports(n) {
                        p.circle(q, 4.0, PANEL, Stroke::new(1.6_f32, c));
                        if !self.flat {
                            p.circle_filled(q, 1.25, if sel { FG } else { c });
                        }
                    }
                }
            }
        }
        *preview = if let Some(id) = hover.filter(|id| Some(*id) != *inspected)
            && let Some(pt) = idle_pointer(p.ctx())
            && self.area.contains(pt)
            && p.ctx()
                .layer_id_at(pt)
                .is_none_or(|layer| layer.order <= p.layer_id().order)
        {
            let show = || {
                self.preview(
                    p,
                    d,
                    id,
                    pt,
                    PreviewSpace {
                        occupied: &occupied,
                        routes: paths,
                        overlays,
                    },
                )
            };
            match draft {
                Some(layer) => layer.tooltip(p, show),
                None => show(),
            }
        } else {
            None
        };
        *inspected = None;
        overlays.clear();
    }
}
fn path_length(path: &[Pos2]) -> f32 {
    path.windows(2).map(|ab| ab[0].distance(ab[1])).sum()
}
pub fn along(path: &[Pos2], fraction: f32) -> Option<(Pos2, Vec2)> {
    // At the final dock, subtracting many rounded segment lengths can
    // leave a positive residual and make the last shuttle sample vanish.
    if fraction == 1. {
        return path.windows(2).rev().find_map(|w| {
            let delta = w[1] - w[0];
            (delta.length() > 0.001).then(|| (w[1], delta.normalized()))
        });
    }
    let mut left = fraction * path_length(path);
    for w in path.windows(2) {
        let delta = w[1] - w[0];
        let length = delta.length();
        if left <= length && length > 0.001 {
            return Some((w[0] + delta * left / length, delta / length));
        }
        left -= length;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn final_bridge_sample_lands_exactly_on_the_last_dock() {
        let end = pos2(3., 5.);
        let path = [Pos2::ZERO, pos2(1., 1.), pos2(2., 4.), end, end];
        let (q, dir) = along(&path, 1.).unwrap();
        assert_eq!(q, end);
        assert_eq!(dir, vec2(1., 1.).normalized());
        assert_eq!(along(&[end, end], 1.), None);
    }

    #[test]
    fn zoom_keeps_cursor_anchored_and_labels_clickable() {
        let mut view = View {
            area: Rect::from_min_size(Pos2::ZERO, vec2(850., 650.)),
            ..Default::default()
        };
        let p = station::examples::atlas();
        let d = &p.diagrams[0];
        view.fit(d);
        let q = view.at(pos2(d.nodes[0].x, d.nodes[0].y));
        let world = view.world(q);
        view.zoom(1.7, q);
        assert!(view.world(q).distance(world) < 0.001);
        assert_eq!(view.hit(d, q), Some(d.nodes[0].id));
    }

    #[test]
    fn fit_includes_routed_extents_and_large_canvas_cap() {
        let mut view = View {
            area: Rect::from_min_size(pos2(210., 104.), vec2(1500., 880.)),
            ..Default::default()
        };
        let mut d = Diagram::new("Path");
        d.nodes.push(Node::new(Kind::App, 10., 10.));
        view.fit(&d);
        assert_eq!(view.scale, 3.2);
        d.nodes.push(Node::new(Kind::Server, 250., 10.));
        let mut edge = Link::new(d.nodes[0].id, d.nodes[1].id);
        edge.route = station::Route::Curve;
        edge.bend = Some([470., -620.]);
        d.links.push(edge);
        view.fit(&d);
        for point in view.route(&d, &d.links[0]) {
            assert!(view.area.shrink(23.).contains(point));
        }
        assert_eq!(
            view.link_handle(&d, &d.links[0]),
            Some(view.at(pos2(470., -620.)))
        );
        d.links[0].bend = None;
        let point = view.link_handle(&d, &d.links[0]).unwrap();
        assert_eq!(view.hit(&d, point), Some(d.links[0].id));
    }

    #[test]
    fn overlay_cost_counts_only_visible_label_intersections() {
        let view = View {
            area: Rect::from_min_size(Pos2::ZERO, vec2(200., 100.)),
            ..Default::default()
        };
        let zone = Rect::from_min_size(pos2(50., 10.), vec2(180., 80.));
        assert_eq!(view.labels_in(zone), 0.);
        view.cache.0.borrow_mut().tags.extend([
            (
                Key::now_v7(),
                Rect::from_min_size(pos2(20., 25.), vec2(60., 20.)),
            ),
            (
                Key::now_v7(),
                Rect::from_min_size(pos2(175., 80.), vec2(40., 20.)),
            ),
            (
                Key::now_v7(),
                Rect::from_min_size(pos2(260., 130.), vec2(10., 10.)),
            ),
        ]);
        assert_eq!(view.labels_in(zone), 30. * 20. + 25. * 10.);
        assert_eq!(view.labels_in(Rect::NOTHING), 0.);
    }

    #[test]
    fn changing_projection_invalidates_both_caption_and_preview_bounds() {
        let mut view = View {
            area: Rect::from_min_size(Pos2::ZERO, vec2(900., 600.)),
            ..Default::default()
        };
        let d = station::examples::atlas().diagrams.remove(0);
        let tag = (d.nodes[0].id, view.rect(&d.nodes[0]));
        let preview = tag.1.translate(vec2(60., 30.));
        view.projection(&d).tags.push(tag);
        view.projection(&d).preview = Some(preview);
        view.drawn_geometry(|paths, tags, tip| {
            assert_eq!(paths[0], view.route(&d, &d.links[0]));
            assert_eq!(tags, [tag]);
            assert_eq!(tip, Some(preview));
        });
        view.center.x += 8.;
        drop(view.projection(&d));
        view.drawn_geometry(|_, tags, tip| {
            assert!(tags.is_empty());
            assert!(tip.is_none());
        });
    }

    #[test]
    fn hit_areas_track_dragged_routes_between_revisions() {
        let view = View {
            area: Rect::from_min_size(Pos2::ZERO, vec2(1000., 700.)),
            ..Default::default()
        };
        let mut d = station::examples::atlas().diagrams.remove(0);
        let edge = d.links[0].id;
        let mid = view.link_handle(&d, &d.links[0]).unwrap();
        assert_eq!(view.hit(&d, mid), Some(edge));
        let tag = mid - vec2(0., 42.);
        view.projection(&d)
            .tags
            .push((edge, Rect::from_center_size(tag, vec2(55., 18.))));
        assert_eq!(view.hit(&d, tag), Some(edge));
        d.nodes[0].y -= 200.;
        assert_eq!(view.hit(&d, tag), None);
        assert_eq!(view.hit(&d, mid), None);
    }

    #[test]
    fn zoom_and_locks_only_invalidate_screen_placement() {
        let mut view = View {
            area: Rect::from_min_size(Pos2::ZERO, vec2(900., 600.)),
            ..Default::default()
        };
        let mut d = station::examples::atlas().diagrams.remove(0);
        let id = d.links[0].id;
        let graph = view.projection(&d).stamp.unwrap().0;
        view.projection(&d).placements.insert(id, Some(view.area));
        d.links[0].note.push_str("Edit");
        assert!(view.projection(&d).placements.contains_key(&id));
        view.zoom(1.5, Pos2::ZERO);
        assert!(view.projection(&d).placements.is_empty());
        assert_eq!(view.projection(&d).paths[0], view.route(&d, &d.links[0]));
        view.projection(&d).placements.insert(id, Some(view.area));
        d.links[0].locked = true;
        assert!(view.projection(&d).placements.is_empty());
        assert_eq!(view.projection(&d).stamp.unwrap().0, graph);
        d.links[0].from_port = Some(station::Port::Top);
        assert_ne!(view.projection(&d).stamp.unwrap().0, graph);
        d.links[0].from_port = None;
        d.links[0].to_port = Some(station::Port::Right);
        assert_ne!(view.projection(&d).stamp.unwrap().0, graph);
        d.links[0].to_port = None;
        d.links[0].bend = Some([44., 102.]);
        assert_ne!(view.projection(&d).stamp.unwrap().0, graph);
    }

    #[test]
    fn changing_view_reroutes_the_drawing_and_its_hit_targets_without_editing() {
        let mut view = View {
            area: Rect::from_min_size(Pos2::ZERO, vec2(1280., 720.)),
            ..Default::default()
        };
        let mut d = Diagram::new("Offset");
        d.nodes = vec![
            Node::new(Kind::Server, -300., -100.),
            Node::new(Kind::Worker, 300., 100.),
        ];
        let mut e = Link::new(d.nodes[0].id, d.nodes[1].id);
        e.trace.start = Some([1., 0.5]);
        e.trace.end = Some([0., 0.5]);
        d.links.push(e.clone());
        let direct = geometry::path(&d, &e);
        let orbital = geometry::orbital_path(&d, &e);
        assert_ne!(direct, orbital);
        for zoom in [0.6, 1., 1.8] {
            view.scale = zoom;
            let sample = |path: &[[f32; 2]]| {
                let screen = path.iter().map(|&q| view.at(q.into())).collect::<Vec<_>>();
                along(&screen, 0.23).unwrap().0
            };
            let a = sample(&orbital);
            let b = sample(&direct);
            for flat in [false, true, false] {
                view.flat = flat;
                assert_eq!(view.hit(&d, a), (!flat).then_some(e.id));
                assert_eq!(view.hit(&d, b), flat.then_some(e.id));
                view.drawn_geometry(|paths, _, _| assert_eq!(paths[0], view.route(&d, &e)));
            }
        }
        assert_eq!(d.links, [e]);
    }

    #[test]
    fn a_radar_read_of_the_saved_page_keeps_the_live_move_and_tags_intact() {
        let view = View {
            area: Rect::from_min_size(Pos2::ZERO, vec2(1280., 720.)),
            ..Default::default()
        };
        let saved = station::examples::atlas().diagrams.remove(0);
        let mut preview = saved.clone();
        let source = preview.links[0].from;
        let ship = preview.nodes.iter_mut().find(|n| n.id == source).unwrap();
        ship.y += 192.;
        let tag = (source, view.rect(ship));
        view.projection(&preview).tags.push(tag);
        let stored = view.path(&saved, &saved.links[0]);
        assert_ne!(stored, view.path(&preview, &preview.links[0]));
        view.with_world_paths(&saved, |paths| assert_eq!(paths[0], stored));
        view.drawn_geometry(|paths, tags, _| {
            assert_eq!(paths[0], view.route(&preview, &preview.links[0]));
            assert_eq!(tags, [tag]);
        });
        let cached = view.cache.0.borrow().world.as_ptr();
        view.with_world_paths(&preview, |paths| assert_eq!(paths.as_ptr(), cached));
    }

    #[test]
    fn a_short_rail_remains_selectable_between_padded_docking_targets() {
        let view = View {
            area: Rect::from_min_size(Pos2::ZERO, vec2(1280., 720.)),
            scale: 0.43,
            ..Default::default()
        };
        let mut d = Diagram::new("Short span");
        d.nodes = vec![
            Node::new(Kind::Server, 0., 0.),
            Node::new(Kind::Worker, 159., 17.),
        ];
        let mut e = Link::new(d.nodes[0].id, d.nodes[1].id);
        e.trace.start = Some([1., 0.5]);
        e.trace.end = Some([0., 0.5]);
        d.links.push(e.clone());
        let point = view.link_handle(&d, &e).unwrap();
        assert_eq!(view.hit(&d, point), Some(e.id));
        assert!(d.node(view.hit_for(&d, point, true).unwrap()).is_some());
        for (n, port) in [(&d.nodes[0], 2), (&d.nodes[1], 0)] {
            assert_eq!(view.hit(&d, view.ports(n)[port]), Some(n.id));
        }
    }

    #[test]
    fn names_clear_vertical_ports_and_respect_sky_edges() {
        let area = Rect::from_min_size(Pos2::ZERO, vec2(400., 510.));
        let node = Rect::from_center_size(pos2(145., 161.), vec2(47., 34.));
        let name = Rect::from_center_size(pos2(145., 197.), vec2(80., 21.));
        let route = vec![node.center_bottom(), pos2(145., 224.)];
        let above = place_name(name, node, area, &[node], std::slice::from_ref(&route));
        assert!(above.bottom() + 6. < node.top());
        assert_eq!(above.center().x, node.center().x);
        assert!(!crosses(above, &route));
        // In a crowded graph a neighboring title still takes priority.
        assert_eq!(place_name(name, node, area, &[above], &[route]), name);
        let side = name.translate(vec2(-110., 0.));
        assert_eq!(near_edge(side, area).left(), area.left());
        let offscreen = side.translate(vec2(-100., 0.));
        assert_eq!(near_edge(offscreen, area), offscreen);
    }

    #[test]
    fn call_sign_tracks_visible_hull_center_across_both_side_edges() {
        let area = Rect::from_min_size(Pos2::ZERO, vec2(400., 510.));
        for side in [Vec2::LEFT, Vec2::RIGHT] {
            let mut previous = None;
            for step in 150..=250 {
                let center = area.center() + side * step as f32;
                let name = Rect::from_center_size(center, vec2(80., 21.));
                let placed = near_edge(name, area);
                if area.contains(center) {
                    assert!(area.contains_rect(placed) && placed.contains(center));
                } else if !area.intersects(name) {
                    assert_eq!(placed, name);
                }
                if let Some(last) = previous {
                    assert!(placed.center().distance(last) <= 2.);
                }
                previous = Some(placed.center());
            }
        }
    }

    #[test]
    fn cramped_protocols_shift_away_from_hulls_within_the_offset_limit() {
        let hull = Rect::from_center_size(pos2(140., 100.), vec2(50., 40.));
        let tag = Rect::from_center_size(pos2(92., 100.), vec2(44., 15.));
        let moved = clear_protocol(tag, &[hull.expand(6.)], 10.);
        assert!(moved.right() < hull.left() - 3.);
        assert_eq!(moved.center().y, tag.center().y);
        assert_eq!(clear_protocol(tag, &[hull.expand(6.)], 1.), tag);
    }

    #[test]
    fn panning_slides_protocols_smoothly_along_visible_runs() {
        let area = Rect::from_min_size(Pos2::ZERO, vec2(800., 580.));
        let size = vec2(62., 22.);
        for (center, dir) in [(pos2(21.5, 90.), Vec2::RIGHT), (pos2(90., 1.5), Vec2::DOWN)] {
            let slide = |pan: f32| {
                let path = [center - dir * (300. + pan), center + dir * (300. - pan)];
                link_caption(&path, size, &[], &[], 9., area)
            };
            let a = slide(0.).unwrap();
            let b = slide(1.).unwrap();
            assert!(area.contains_rect(a) && area.contains_rect(b));
            assert!(a.center().distance(b.center()) < 2.);
            assert!(slide(400.).is_none());
        }
    }

    #[test]
    fn protocols_never_slide_past_an_elbow_into_empty_space() {
        let path = [pos2(-100., 90.), pos2(12., 90.), pos2(12., 180.)];
        let center = pos2(-30., 90.);
        let tag = Rect::from_center_size(center + vec2(0., -20.), vec2(62., 22.));
        let area = Rect::from_min_size(Pos2::ZERO, vec2(400., 300.));
        assert_eq!(slide_protocol(tag, area, center, Vec2::RIGHT, &path), tag);
    }

    #[test]
    fn captions_leave_midpoint_clear_and_swap_sides_for_adjacent_links() {
        let path = [pos2(50., 100.), pos2(180., 100.)];
        let mid = pos2(115., 100.);
        let area = Rect::EVERYTHING;
        let first = link_caption(&path, vec2(70., 23.), &[], &[], 9., area).unwrap();
        let second =
            link_caption(&path, vec2(65., 25.), &[first.expand(3.)], &[], 9., area).unwrap();
        assert!(first.max.y < mid.y - 6.);
        assert!(second.min.y > mid.y + 6.);
        let routes = [vec![pos2(66., 70.), pos2(170., 85.)]];
        let alternate = link_caption(&path, vec2(65., 25.), &[], &routes, 9., area).unwrap();
        assert_eq!(alternate, second);
    }

    #[test]
    fn arrows_entering_a_bottom_port_clear_the_name_in_both_directions() {
        let path = [pos2(100., 230.), pos2(100., 134.)];
        let tag = Rect::from_center_size(pos2(100., 155.), vec2(110., 26.));
        let (tip, dir) = arrow_site(&path, false, Some(tag), None, 1.).unwrap();
        assert!(tip.y > tag.bottom() + 5.);
        assert_eq!(dir, Vec2::UP);
        let inverted = [path[1], path[0]];
        let (reverse, dir) = arrow_site(&inverted, true, Some(tag), None, 1.).unwrap();
        assert!(tip.distance(reverse) < 0.001);
        assert_eq!(dir, Vec2::UP);
        let handle = path[0].lerp(path[1], 0.5);
        let (selected, _) = arrow_site(&path, false, Some(tag), Some(handle), 1.).unwrap();
        assert!(selected.y > handle.y + 8.);
    }

    #[test]
    fn note_previews_wait_for_a_pause_and_hide_as_soon_as_a_drag_starts() {
        let ctx = Context::default();
        let pt = pos2(25., 70.);
        let frame = |time, events| {
            let mut idle = None;
            let input = RawInput {
                time: Some(time),
                events,
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| idle = idle_pointer(ctx));
            idle
        };
        assert_eq!(frame(1., vec![Event::PointerMoved(pt)]), None);
        assert_eq!(frame(1.7, vec![]), Some(pt));
        let down = Event::PointerButton {
            pos: pt,
            button: PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        };
        assert_eq!(frame(1.8, vec![down]), None);
        assert_eq!(frame(2.6, vec![]), None);
    }

    #[test]
    fn a_preview_near_the_canvas_edge_clears_the_connectors_and_stays_inside() {
        let area = Rect::from_min_size(Pos2::ZERO, vec2(792., 576.));
        let pt = pos2(710., 166.);
        let routes = [vec![pos2(512., 186.), pos2(760., 186.)]];
        let tip = preview_rect(
            pt,
            vec2(238., 52.),
            area,
            PreviewSpace {
                occupied: &[],
                routes: &routes,
                overlays: &[],
            },
        );
        assert!(area.contains_rect(tip));
        assert!(!tip.expand(10.).contains(pt));
        assert!(tip.bottom() < pt.y);
    }

    #[test]
    fn notes_clear_the_captain_without_affecting_her_next_berth() {
        let area = Rect::from_min_size(Pos2::ZERO, vec2(1440., 900.));
        let view = View {
            area,
            ..Default::default()
        };
        let foot = Rect::from_min_max(pos2(596., 235.), pos2(828., 322.));
        let overlays = [
            foot,
            Rect::from_min_max(pos2(1092., 78.), pos2(1428., 666.)),
        ];
        let selected = Key::now_v7();
        view.note_context(Some(selected), &overlays);
        let tip = preview_rect(
            pos2(578., 427.),
            vec2(273., 112.),
            area,
            PreviewSpace {
                occupied: &[],
                routes: &[],
                overlays: &view.cache.0.borrow().overlays,
            },
        );
        assert!(overlays.iter().all(|r| !tip.intersects(*r)));
        assert_eq!(view.cache.0.borrow().inspected, Some(selected));
        view.cache.0.borrow_mut().preview = Some(tip);
        assert_eq!(view.labels_in(tip), 0.);
        view.note_context(None, &[]);
        assert!(view.cache.0.borrow().overlays.is_empty());
    }
}

#[test]
fn gravastar_clears_the_log_and_keeps_the_direction_of_camera_travel() {
    let texture = vec2(1672., 941.);
    let screen = vec2(1280., 800.);
    let source = vec2(0.151, 0.206);
    let position = |cx| {
        let camera = SkyCamera::new(pos2(cx, 0.), 3.49);
        let region = camera.uv(texture, screen, vec2(0.849, 0.206), 0.);
        let sample = Sky::Gravastar.texture_uv(region);
        assert_eq!(Sky::Orbit.texture_uv(region), region);
        (source - sample.min.to_vec2()) / sample.size() * screen
    };
    let center = position(0.);
    assert!(center.x > screen.x * 0.8 && center.y > 110.);
    assert!(position(100.).x < center.x);
}

#[test]
fn stellar_discs_stay_round_and_inside_the_viewport() {
    let image = vec2(1672., 941.);
    for screen in [vec2(600., 890.), vec2(1280., 720.), vec2(2190., 720.)] {
        for focus in [vec2(0.151, 0.206), vec2(0.851, 0.151)] {
            for eye in [pos2(-1e6, 1e6), Pos2::ZERO, pos2(1e6, -1e6)] {
                for zoom in [0.08, 1., 4.] {
                    let camera = SkyCamera::new(eye, zoom);
                    let area = Rect::from_min_size(Pos2::ZERO, screen);
                    assert!(camera.stars(area).contains_rect(area));
                    for time in [0., 75., 300.] {
                        let uv = camera.uv(image, screen, focus, time);
                        let scale = uv.size() * image / screen;
                        assert!((scale.x - scale.y).abs() < 0.001);
                        assert!(Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)).contains_rect(uv));
                        assert!(uv.shrink2(uv.size() * 0.12).contains(focus.to_pos2()));
                    }
                }
            }
        }
    }
}

#[test]
fn planetary_limb_reaches_the_lower_middle_and_fades_inside_the_viewport() {
    let image = vec2(1672., 941.);
    let field = Rect::from_min_size(pos2(8., 16.), vec2(1540., 866.));
    for (pan, zoom) in [(-1e6, 0.08), (0., 1.), (1e6, 4.)] {
        let sky = SkyCamera::new(pos2(pan, pan), zoom);
        let mesh = sky.horizon(field, image, TextureId::default());
        assert!(mesh.is_valid());
        let v = &mesh.vertices;
        assert!(v[12].pos.x < field.left() && v[12].pos.y > field.bottom());
        assert!((v[13].pos.x - field.center().x).abs() < field.width() * 0.08);
        for (i, vertex) in v.iter().enumerate() {
            assert!((0.0..=1.).contains(&vertex.uv.x));
            assert!((0.0..=1.).contains(&vertex.uv.y));
            assert_eq!(vertex.color.a() == 0, i < 4 || i % 4 == 3);
        }
    }
}

#[test]
fn sky_dollies_gently_and_near_stars_pan_faster() {
    let size = vec2(1280., 720.);
    let area = Rect::from_min_size(Pos2::ZERO, size);
    let background = |cam: &SkyCamera| cam.uv(size, size, vec2(0.851, 0.151), 0.);
    let home = SkyCamera::new(Pos2::ZERO, 1.);
    let right = SkyCamera::new(pos2(200., 0.), 1.);
    let near = SkyCamera::new(Pos2::ZERO, 4.);
    let far = SkyCamera::new(Pos2::ZERO, 0.08);
    let stars = home.stars(area).left() - right.stars(area).left();
    let sky = (background(&right).left() - background(&home).left()) * size.x;
    assert!(0. < sky && sky < stars && stars < 20.);
    let zoom = background(&far).width() / background(&near).width();
    assert!((1.04..1.12).contains(&zoom));
}
