use super::CAPTION;
use crate::{Diagram, Node};
use std::collections::HashMap;

const ROW_GAP: f32 = CAPTION + 52.;
const COLUMN_GAP: f32 = 124.;

// Reverse DFS postorder preserves the topological order of a DAG. On a cycle
// only the edges leading back into a visited rank stop influencing the layout.
// Use an explicit stack so a long imported chain cannot exhaust the WASM stack.
fn ranks(out: &[Vec<usize>], inputs: &[usize]) -> Vec<usize> {
    let mut order = Vec::with_capacity(out.len());
    let mut seen = vec![false; out.len()];
    let roots = (0..out.len()).filter(|&i| inputs[i] == 0);
    for seed in roots.chain(0..out.len()) {
        if seen[seed] {
            continue;
        }
        seen[seed] = true;
        let mut stack = vec![(seed, 0)];
        while let Some((node, next)) = stack.last_mut() {
            if let Some(&child) = out[*node].get(*next) {
                *next += 1;
                if !seen[child] {
                    seen[child] = true;
                    stack.push((child, 0));
                }
            } else {
                order.push(*node);
                stack.pop();
            }
        }
    }
    let mut rank = vec![0; out.len()];
    for &i in order.iter().rev() {
        seen[i] = false;
        for &next in &out[i] {
            if seen[next] {
                rank[next] = rank[next].max(rank[i] + 1);
            }
        }
    }
    rank
}

#[derive(Default, Clone)]
struct Column {
    rows: Vec<usize>,
    headroom: f32,
}

// Lay out each weakly connected component separately. A page containing only
// unrelated shapes gets a compact grid rather than a single tall column.
fn groups(d: &Diagram) -> Vec<Vec<Column>> {
    let n = d.nodes.len();
    let indices: HashMap<_, _> = d
        .nodes
        .iter()
        .enumerate()
        .map(|(i, node)| (node.id, i))
        .collect();
    let mut out = vec![vec![]; n];
    let mut inputs = vec![0; n];
    let mut neighbors = vec![vec![]; n];
    for link in &d.links {
        let (Some(&a), Some(&b)) = (indices.get(&link.from), indices.get(&link.to)) else {
            continue;
        };
        out[a].push(b);
        inputs[b] += 1;
        neighbors[a].push(b);
        neighbors[b].push(a);
    }
    let rank = ranks(&out, &inputs);
    let mut groups = Vec::new();
    let mut unconnected = vec![];
    let mut seen = vec![false; n];
    let mut row = vec![0; n];
    for seed in 0..n {
        if seen[seed] {
            continue;
        }
        if neighbors[seed].is_empty() {
            unconnected.push(seed);
            continue;
        }
        let mut columns = Vec::new();
        let mut stack = vec![seed];
        seen[seed] = true;
        while let Some(i) = stack.pop() {
            if columns.len() <= rank[i] {
                columns.resize_with(rank[i] + 1, Column::default);
            }
            columns[rank[i]].rows.push(i);
            for &other in &neighbors[i] {
                if !seen[other] {
                    seen[other] = true;
                    stack.push(other);
                }
            }
        }
        // Order each column by the average row of its upstream neighbors to
        // uncross sibling branches. Keep insertion order for ties.
        let mut furthest = 0;
        for (r, column) in columns.iter_mut().enumerate() {
            // A return link or shortcut in a chain needs a clear center line.
            // Reserve a channel without changing any connector's route style.
            if furthest > r && column.rows.len() == 1 {
                column.headroom = d.nodes[column.rows[0]].h + 64.;
            }
            column.rows.sort_unstable();
            column.rows.sort_by_cached_key(|&i| {
                let mut sum = 0;
                let mut count = 0;
                for &j in &neighbors[i] {
                    if rank[j] < rank[i] {
                        sum += row[j];
                        count += 1;
                    }
                }
                sum / count.max(1)
            });
            for (j, &i) in column.rows.iter().enumerate() {
                row[i] = j;
                for &neighbor in &neighbors[i] {
                    furthest = furthest.max(rank[neighbor]);
                }
            }
        }
        groups.push(columns);
    }
    if !unconnected.is_empty() {
        let width = (unconnected.len() as f32).sqrt().ceil() as usize;
        let mut grid = vec![Column::default(); width];
        for (i, index) in unconnected.into_iter().enumerate() {
            grid[i % width].rows.push(index);
        }
        groups.push(grid);
    }
    groups
}

/// Arrange a page left to right, preserving node order, IDs, locks and captions.
/// The first fixed node, or the first node on a free page, anchors the design.
pub fn layout(d: &mut Diagram) {
    if d.locked || d.nodes.len() < 2 || d.nodes.iter().all(|n| n.locked) {
        return;
    }
    let mut columns: Vec<Vec<usize>> = vec![];
    let mut target = vec![[0., 0.]; d.nodes.len()];
    let mut top = 0.;
    let height = |column: &Column| {
        column.headroom
            + column
                .rows
                .iter()
                .map(|&i| d.nodes[i].h + ROW_GAP)
                .sum::<f32>()
    };
    for group in groups(d) {
        let max_height = group.iter().map(height).fold(0., f32::max);
        for (rank, column) in group.into_iter().enumerate() {
            if columns.len() == rank {
                columns.push(vec![]);
            }
            let mut y = top + (max_height - height(&column)) * 0.5 + column.headroom;
            for i in column.rows {
                columns[rank].push(i);
                target[i][1] = y + d.nodes[i].h * 0.5;
                y += d.nodes[i].h + ROW_GAP;
            }
        }
        top += max_height + 56.;
    }
    let mut left = 0.;
    for column in &columns {
        let width = column.iter().map(|&i| d.nodes[i].w).fold(0., f32::max);
        for &i in column {
            target[i][0] = left + width * 0.5;
        }
        left += width + COLUMN_GAP;
    }

    let anchor = d.nodes.iter().position(|n| n.locked).unwrap_or(0);
    let dx = d.nodes[anchor].x - target[anchor][0];
    let dy = d.nodes[anchor].y - target[anchor][1];
    let mut fixed: Vec<&Node> = d.nodes.iter().filter(|n| n.locked).collect();
    fixed.sort_by(|a, b| (a.y - a.h * 0.5).total_cmp(&(b.y - b.h * 0.5)));
    for column in columns {
        let mut bottom = f32::NEG_INFINITY;
        for i in column {
            let node = &d.nodes[i];
            if node.locked {
                continue;
            }
            let x = target[i][0] + dx;
            let mut y = (target[i][1] + dy).max(bottom + node.h * 0.5);
            // A fixed node may be anywhere, even in another component's column.
            // Push intersecting shapes below it and retain their relative order.
            for other in &fixed {
                let space = (node.h + other.h) * 0.5 + ROW_GAP;
                if other.y - y >= space {
                    break;
                }
                if (x - other.x).abs() < (node.w + other.w) * 0.5 + 24. && y - other.y < space {
                    y = other.y + space;
                }
            }
            if !crate::position(x) || !crate::position(y) {
                return;
            }
            target[i] = [x, y];
            bottom = y + node.h * 0.5 + ROW_GAP;
        }
    }
    for (node, [x, y]) in d.nodes.iter_mut().zip(target) {
        if !node.locked {
            node.x = x;
            node.y = y;
        }
    }
    for link in &mut d.links {
        if !link.locked {
            link.bend = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Kind, Link};
    fn graph(count: usize, links: &[(usize, usize)]) -> Diagram {
        let mut d = Diagram::new("Flow");
        d.nodes = (0..count)
            .map(|_| Node::new(Kind::Server, 0., 0.))
            .collect();
        for &(a, b) in links {
            d.links.push(Link::new(d.nodes[a].id, d.nodes[b].id));
        }
        d
    }
    fn separated(d: &Diagram) {
        for (i, a) in d.nodes.iter().enumerate() {
            for b in &d.nodes[i + 1..] {
                assert!(
                    (b.x - a.x).abs() >= (a.w + b.w) * 0.5
                        || (b.y - a.y).abs() >= (a.h + b.h) * 0.5 + CAPTION
                );
            }
        }
    }

    #[test]
    fn cycle_and_independent_subgraphs_share_no_footprints() {
        let mut d = graph(9, &[(0, 1), (1, 2), (2, 0), (3, 4)]);
        d.nodes[1].w = 450.;
        d.nodes[2].h = 390.;
        d.nodes[5].h = 360.;
        layout(&mut d);
        assert!(d.nodes[0].x < d.nodes[1].x && d.nodes[1].x < d.nodes[2].x);
        assert_eq!(d.nodes[0].y, d.nodes[2].y);
        assert!(d.nodes[1].y - d.nodes[1].h * 0.5 > d.nodes[0].y);
        assert!(d.nodes[3].x < d.nodes[4].x);
        separated(&d);
        let once = d.clone();
        layout(&mut d);
        assert_eq!(d, once);
    }

    #[test]
    fn fan_in_layers_keep_fixed_shapes_and_locked_bends() {
        let mut d = graph(5, &[(0, 1), (0, 2), (1, 3), (2, 3)]);
        d.nodes[0].locked = true;
        d.nodes[4].locked = true;
        d.nodes[4].x = 282.;
        d.links[0].locked = true;
        for link in &mut d.links {
            link.bend = Some([50., 50.]);
        }
        let before = d.clone();
        layout(&mut d);
        assert_eq!(d.nodes[1].x, d.nodes[2].x);
        assert!(d.nodes[3].x > d.nodes[1].x);
        assert_eq!(d.nodes[0], before.nodes[0]);
        assert_eq!(d.nodes[4], before.nodes[4]);
        assert_eq!(d.links[0], before.links[0]);
        assert!(d.links[1].bend.is_none());
        separated(&d);
        d.locked = true;
        let after = d.clone();
        layout(&mut d);
        assert_eq!(d, after);
    }
}
