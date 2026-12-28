//! Only explicit project navigation may leave the active project.
use super::{Book, Diagram, Id, Node, Project, item, resolve};

fn page(book: &Book, name: &str) -> Result<Id, String> {
    resolve(
        name,
        book.project()
            .diagrams
            .iter()
            .map(|d| (d.id, d.name.as_str())),
    )
}

fn source<'a>(book: &'a Book, node: Option<&str>) -> Result<&'a Node, String> {
    let error = "Name a node or select exactly one node on this diagram.";
    let id = match node {
        Some(name) => item(book.page(), name, true)?,
        None => book.single().ok_or(error)?,
    };
    book.page().node(id).ok_or_else(|| error.into())
}

pub(super) fn destination(book: &Book, target: &str, name: Option<&str>) -> Result<Id, String> {
    match target {
        "project" => {
            let id = resolve(
                name.ok_or("Supply the project name or ID.")?,
                book.data.projects.iter().map(|p| (p.id, p.name.as_str())),
            )?;
            book.data
                .projects
                .iter()
                .find(|p| p.id == id)
                .and_then(|p| p.diagrams.first())
                .map(|d| d.id)
                .ok_or_else(|| "Missing master diagram.".into())
        }
        "diagram" => page(book, name.ok_or("Supply the diagram name or ID.")?),
        "master" if name.is_none() => Ok(book.project().diagrams[0].id),
        "master" => Err("Omit name to open this project's master diagram.".into()),
        "detail" => {
            let detail = source(book, name)?
                .detail
                .ok_or("This node has no detail diagram.")?;
            book.project()
                .diagrams
                .iter()
                .find(|d| d.id == detail)
                .map(|d| d.id)
                .ok_or_else(|| "Missing detail diagram in this project.".into())
        }
        _ => Err("Unknown navigation target.".into()),
    }
}

pub(super) fn create(
    book: &mut Book,
    kind: &str,
    name: &str,
    node: Option<&str>,
) -> Result<(), String> {
    let name = name.trim();
    match kind {
        "detail" => {
            let n = source(book, node)?;
            if n.detail.is_some() {
                return Err(
                    "This node already links to a diagram. Open it or detach it first.".into(),
                );
            }
            book.add_page(Diagram::new(name), Some(n.id))
        }
        _ if node.is_some() => Err("Only a new detail diagram takes a source node.".into()),
        "project" => book.add_project(Project::new(name)),
        "diagram" => book.add_page(Diagram::new(name), None),
        _ => Err("Create a project, diagram or detail diagram.".into()),
    }
}

pub(super) fn link(book: &Book, name: &str) -> Result<Option<Id>, String> {
    if name.is_empty() {
        return Ok(None);
    }
    let id = page(book, name)?;
    if id == book.page().id {
        return Err("Choose a different diagram for the detail link.".into());
    }
    Ok(Some(id))
}
