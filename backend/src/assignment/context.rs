//! Project a frozen design into semantic data. Keep UI geometry, display
//! settings and unrelated pages out of the provider's context.
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use station::{Arrows, Diagram, Id, Kind, fleet::Run};
use std::collections::{HashMap, HashSet};

// Rows convey order in a sequence. Only consult the frozen scope so a
// connector to an unlocked participant can't disclose that participant's data.
fn timeline(d: &Diagram) -> HashMap<Id, (usize, Option<&str>)> {
    let mut events = Vec::new();
    for link in d.links.iter().filter(|e| e.kind.sequence()) {
        let row = |id, pin: Option<[f32; 2]>| {
            let n = d.node(id)?;
            Some(n.y + n.h * (pin?[1] - 0.5))
        };
        let at = row(link.from, link.trace.start).or_else(|| row(link.to, link.trace.end));
        events.push((link.id, at));
    }
    // Without the participants, preserve the drawing's original order.
    if events.iter().all(|(_, at)| at.is_some()) {
        events.sort_by(|a, b| a.1.unwrap().total_cmp(&b.1.unwrap()));
    }
    events
        .into_iter()
        .enumerate()
        .map(|(i, (id, at))| {
            let phase = at.and_then(|y| {
                d.nodes
                    .iter()
                    .filter(|n| n.kind == Kind::Phase && n.y < y)
                    .max_by(|a, b| a.y.total_cmp(&b.y))
                    .map(|n| n.label.as_str())
            });
            (id, (i + 1, phase))
        })
        .collect()
}

pub(super) fn payload(run: &Run, code: &[(String, String)]) -> Result<Value> {
    let brief = &run.brief;
    let diagram = &brief.diagram;
    let mut selection: HashSet<_> = brief.selection.iter().copied().collect();
    let whole = selection.is_empty();
    // Remove each ID exactly once to reject extra or repeated elements
    // without rescanning the full diagram for each lock.
    let mut in_scope = |id, locked| (diagram.locked || locked) && (whole || selection.remove(&id));
    ensure!(
        diagram.ids().next().is_some()
            && (!whole || diagram.locked)
            && diagram.nodes.iter().all(|n| in_scope(n.id, n.locked))
            && diagram.links.iter().all(|l| in_scope(l.id, l.locked))
            && selection.is_empty(),
        "The assignment must match a nonempty locked scope"
    );

    let mut endpoints = HashMap::new();
    let mut nodes = Vec::new();
    for node in &diagram.nodes {
        endpoints.insert(node.id, (&node.label, false));
        let mut data = json!({
            "id":node.id, "kind":node.kind.name(), "label":node.label, "note":node.note
        });
        if node.kind == Kind::Table {
            data["fields"] = json!(node.stack.lines().collect::<Vec<_>>());
        } else {
            data["stack"] = json!(node.stack);
        }
        if node.kind == Kind::Frame {
            let members = diagram
                .nodes
                .iter()
                .filter(|n| {
                    !n.kind.backdrop()
                        && (n.x - node.x).abs() <= node.w * 0.5
                        && (n.y - node.y).abs() <= node.h * 0.5
                })
                .map(|n| n.id)
                .collect::<Vec<_>>();
            data["members"] = json!(members);
        }
        nodes.push(data);
    }
    for (id, label) in &brief.context {
        endpoints.entry(*id).or_insert((label, true));
    }
    let endpoint = |id: Id| -> Result<Value> {
        let (label, outside) = endpoints
            .get(&id)
            .context("Missing endpoint in the locked diagram")?;
        Ok(json!({"id":id, "label":label, "outside_scope":outside}))
    };
    let timeline = timeline(diagram);
    let mut connections = Vec::new();
    for link in &diagram.links {
        let direction = match link.arrows {
            Arrows::Forward => "from → to",
            Arrows::Both => "bidirectional",
            Arrows::None => "undirected",
        };
        let mut data = json!({
            "from":endpoint(link.from)?, "to":endpoint(link.to)?, "direction":direction,
            "kind":link.kind, "label":link.label, "note":link.note
        });
        if let Some([from, to]) = link.cardinality {
            data["from"]["cardinality"] = json!(from.symbol());
            data["to"]["cardinality"] = json!(to.symbol());
        }
        if let Some(&(order, phase)) = timeline.get(&link.id) {
            data["step"] = json!(order);
            if let Some(name) = phase {
                data["phase"] = json!(name);
            }
        }
        connections.push(data);
    }
    // The caller supplies only release::source output, with document history,
    // hidden paths and credential files already excluded.
    let files = code
        .iter()
        .map(|(path, content)| json!({"path":path,"content":content}))
        .collect::<Vec<_>>();
    Ok(json!({
        "project":brief.project, "diagram":diagram.name, "revision":brief.revision,
        "scope":if whole {"whole diagram"} else {"locked selection"},
        "nodes":nodes, "connections":connections,
        "operator_direction":run.instruction,
        "baseline":{"release":run.baseline,"files":files}
    }))
}
