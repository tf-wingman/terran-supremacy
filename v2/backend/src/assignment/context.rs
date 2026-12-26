//! Project a frozen design into semantic data. Keep UI geometry, display
//! settings and unrelated pages out of the provider's context.
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use station::{Arrows, Id, fleet::Run};
use std::collections::{HashMap, HashSet};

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
        nodes.push(json!({
            "id":node.id, "kind":node.kind.name(), "label":node.label,
            "stack":node.stack, "note":node.note
        }));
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
    let mut connections = Vec::new();
    for link in &diagram.links {
        let direction = match link.arrows {
            Arrows::Forward => "from → to",
            Arrows::Both => "bidirectional",
            Arrows::None => "undirected",
        };
        connections.push(json!({
            "from":endpoint(link.from)?, "to":endpoint(link.to)?, "direction":direction,
            "label":link.label, "note":link.note
        }));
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
