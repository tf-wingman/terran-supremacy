//! Reapply edits made since the last confirmed library to the new host order.
//! A missing ID is a deletion. A changed or deleted object on both sides is a
//! conflict, including when that object only exists in an undo snapshot.
use station::{Library, Project};
use std::collections::HashMap;

pub(super) fn projects(base: &Library, local: &[Project], remote: &Library) -> Option<Library> {
    let mut mine: HashMap<_, _> = local.iter().map(|p| (p.id, p)).collect();
    let mut edits = HashMap::new();
    for original in &base.projects {
        let change = mine.remove(&original.id);
        if change != Some(original) {
            edits.insert(original.id, (original, change));
        }
    }
    let mut projects = Vec::new();
    for host in &remote.projects {
        match edits.remove(&host.id) {
            None => projects.push(host.clone()),
            Some((before, change)) if before == host => projects.extend(change.cloned()),
            Some((before, Some(changed))) => projects.push(diagrams(before, changed, host)?),
            Some((_, None)) => return None,
        }
    }
    if !edits.is_empty() {
        return None; // The host deleted a project changed locally.
    }
    // Append local creations in the user's order. Validation catches ID
    // collisions across independent creations and broken graph references.
    projects.extend(local.iter().filter(|p| mine.contains_key(&p.id)).cloned());
    let merged = Library {
        revision: remote.revision,
        projects,
    };
    merged.validate().ok()?;
    Some(merged)
}

// Inside one project, require an unchanged master, page order and membership.
// Copy only whole diagrams so a lock, node or route never changes under an edit.
fn diagrams(base: &Project, local: &Project, host: &Project) -> Option<Project> {
    let stable = |p: &Project| {
        p.name == base.name
            && p.diagrams
                .iter()
                .map(|d| d.id)
                .eq(base.diagrams.iter().map(|d| d.id))
    };
    if !stable(local) || !stable(host) {
        return None;
    }
    let mut result = host.clone();
    for (index, (before, edited)) in base.diagrams.iter().zip(&local.diagrams).enumerate() {
        if edited != before {
            if &host.diagrams[index] != before {
                return None;
            }
            result.diagrams[index].clone_from(edited);
        }
    }
    Some(result)
}
