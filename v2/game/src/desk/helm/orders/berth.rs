//! Choose a useful first cell so that a quick deployment works in a dense
//! chart. Only a preview is positioned. Authored geometry never moves.
use super::*;

// The rectangle's axes plus the segment normal are the three separating
// axes. Testing just the bounding box would reject space beside diagonals.
fn crosses(r: Rect, a: Pos2, b: Pos2) -> bool {
    if !r.intersects(Rect::from_two_pos(a, b)) {
        return false;
    }
    let normal = (b - a).rot90();
    (r.center() - a).dot(normal).abs() <= r.size().dot(normal.abs()) * 0.5
}

pub(super) fn initial(desk: &Desk, kind: Kind) -> Node {
    let page = desk.book.page();
    let view = &desk.view;
    let mut ship = Node::new(kind, 0., 0.);
    let source = desk
        .book
        .single()
        .and_then(|id| page.node(id))
        .filter(|n| !n.kind.backdrop() && view.area.contains(view.at(charts::contact(n))));
    let center = source.map_or(view.center, charts::contact);
    let origin = (center.to_vec2() / CELL).round() * CELL;
    let hulls: Vec<_> = page
        .nodes
        .iter()
        .filter(|n| !n.kind.backdrop())
        .map(|n| view.rect(n))
        .collect();
    let size = vec2(ship.w, ship.h) * view.scale;
    let safe = view.area.shrink2(vec2(16., 24.));
    let search = |paths: &[Vec<Pos2>], tags: &[(KeyId, Rect)], _: Option<Rect>| {
        let mut best = None;
        // Search close to the selected ship before considering the outer
        // rows. Prefer alignment with the same row or column on a clear map.
        for y in -18..=18 {
            for x in -18..=18 {
                let offset = vec2(x as f32, y as f32) * (2. * CELL);
                let q = (origin + offset).to_pos2();
                let r = Rect::from_center_size(view.at(q), size);
                let space = r.expand2(vec2(13., 22.) * view.scale);
                if hulls.iter().any(|other| space.intersects(*other)) {
                    continue;
                }
                let frame = r.expand(10.);
                let obscured = !safe.contains_rect(frame)
                    || desk.panels.hits.iter().any(|h| h.intersects(frame))
                    || desk.panels.radar.is_some_and(|h| h.intersects(frame));
                let cost = offset.length()
                    + if x != 0 && y != 0 { 54. } else { 0. }
                    + if source.is_some() && x <= 0 { 80. } else { 0. };
                let label = tags.iter().any(|(_, t)| t.intersects(frame));
                let lane = paths
                    .iter()
                    .any(|p| p.windows(2).any(|w| crosses(frame, w[0], w[1])));
                let score = (obscured, label, lane, cost as i32);
                if best.is_none_or(|(s, _)| score < s) {
                    best = Some((score, q));
                }
            }
        }
        best.map(|(_, q)| q)
    };
    let p = view
        .drawn_geometry(search)
        .unwrap_or_else(|| palette::free_center(&desk.book, view, kind));
    ship.x = (p.x / CELL).round() * CELL;
    ship.y = (p.y / CELL).round() * CELL;
    ship
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distinguishes_angled_lanes_from_empty_corners() {
        let r = rect(22., 30., 40., 40.);
        assert!(crosses(r, Pos2::ZERO, pos2(180., 180.)));
        assert!(!crosses(r, pos2(0., 140.), pos2(130., 10.)));
        assert!(crosses(r, pos2(40., 0.), pos2(40., 90.)));
        assert!(!crosses(r, pos2(40., 0.), pos2(40., 12.)));
    }

    #[test]
    fn empty_space_starts_at_center_and_extensions_prefer_the_selected_row() {
        let mut d = Desk::default();
        d.book.page_mut().nodes.clear();
        d.book.page_mut().links.clear();
        d.book.selection.clear();
        d.view.area = rect(0., 0., 1280., 740.);
        let first = initial(&d, Kind::Server);
        assert_eq!((first.x, first.y), (0., 0.));
        d.book.select(first.id, false);
        d.book.page_mut().nodes.push(first);
        let second = initial(&d, Kind::Database);
        assert!(second.x > 0. && second.y == 0.);
        assert_eq!(second.x % CELL, 0.);
        assert!(!occupied(d.book.page(), &second));
        d.panels.claim(d.view.rect(&second));
        let third = initial(&d, Kind::Database);
        assert!(!d.view.rect(&second).intersects(d.view.rect(&third)));
        assert!(!occupied(d.book.page(), &third));
    }
}
