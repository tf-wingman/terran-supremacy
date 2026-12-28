//! Emma's editor tools. Edits use the same undo history and assignment guards
//! as manual gestures. Network operations and view changes belong to the desk.
use crate::book::Book;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use station::{
    Arrows, Cardinality, Diagram, Id, Kind, Link, LinkKind, Node, Port, Project, Provider, Route,
    fleet::{Phase, Run},
    geometry,
};
use std::collections::HashSet;

mod diagrams;
mod view;
pub use view::{AdjustView, Backdrop, Track};

// An omitted side leaves the endpoint untouched. Auto explicitly unpins it.
#[derive(Deserialize, Serialize)]
enum Side {
    Auto,
    #[serde(untagged)]
    Pinned(Port),
    #[serde(untagged)]
    At([f32; 2]),
}

fn routing(
    link: &mut Link,
    route: Option<Route>,
    arrows: Option<Arrows>,
    from_port: Option<Side>,
    to_port: Option<Side>,
    kind: Option<LinkKind>,
    cardinality: Option<[Cardinality; 2]>,
) {
    if let Some(kind) = kind {
        link.set_kind(kind);
    }
    if let Some(ends) = cardinality {
        // Library validation rejects multiplicities on non-relationships.
        link.cardinality = Some(ends);
    }
    if let Some(route) = route {
        link.route = route;
        link.trace.via.clear();
        link.trace.label = None;
        link.bend = None;
    }
    link.arrows = arrows.unwrap_or(link.arrows);
    for (port, fraction, setting) in [
        (&mut link.from_port, &mut link.trace.start, from_port),
        (&mut link.to_port, &mut link.trace.end, to_port),
    ] {
        if let Some(side) = setting {
            (*port, *fraction) = match side {
                Side::Auto => (None, None),
                Side::Pinned(side) => (Some(side), None),
                Side::At(f) => (None, Some(f)),
            };
        }
    }
}

fn attachment(side: Option<Port>, fraction: Option<[f32; 2]>) -> Side {
    fraction.map_or_else(|| side.map_or(Side::Auto, Side::Pinned), Side::At)
}

#[derive(Debug)]
pub enum Effect {
    Reply(Value),
    Navigate(String),
    AdjustView(AdjustView),
    Plan {
        provider: Provider,
        all: bool,
        instruction: String,
    },
    Show(Id),
    Cancel(Id),
    Tool {
        path: &'static str,
        args: Value,
    },
}

// Mirror the function schemas in backend/src/emma.rs. There is deliberately
// no command which approves a plan or dispatches a build.
#[derive(Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
enum Command {
    Inspect {
        view: String,
    },
    Navigate {
        target: String,
        name: Option<String>,
    },
    AdjustView(AdjustView),
    Create {
        kind: String,
        name: String,
        node: Option<String>,
    },
    AddNode {
        kind: Kind,
        label: String,
        stack: Option<String>,
        note: Option<String>,
        x: Option<f32>,
        y: Option<f32>,
        width: Option<f32>,
        height: Option<f32>,
        color: Option<u8>,
        detail: Option<String>,
    },
    Connect {
        from: String,
        to: String,
        label: Option<String>,
        note: Option<String>,
        color: Option<u8>,
        route: Option<Route>,
        arrows: Option<Arrows>,
        from_port: Option<Side>,
        to_port: Option<Side>,
        link_kind: Option<LinkKind>,
        cardinality: Option<[Cardinality; 2]>,
    },
    Update {
        target: String,
        kind: Option<Kind>,
        label: Option<String>,
        stack: Option<String>,
        note: Option<String>,
        x: Option<f32>,
        y: Option<f32>,
        width: Option<f32>,
        height: Option<f32>,
        color: Option<u8>,
        detail: Option<String>,
        route: Option<Route>,
        arrows: Option<Arrows>,
        from_port: Option<Side>,
        to_port: Option<Side>,
        link_kind: Option<LinkKind>,
        cardinality: Option<[Cardinality; 2]>,
    },
    Select {
        items: Vec<String>,
    },
    Edit {
        action: String,
        name: Option<String>,
    },
    Plan {
        provider: Provider,
        scope: String,
        instruction: String,
    },
    Agent {
        action: String,
        run: Id,
    },
    ListFiles {
        run: Id,
    },
    ReadCode {
        run: Id,
        path: String,
    },
    WebSearch {
        query: String,
    },
    Browser {
        run: Id,
        action: String,
        target: Option<String>,
        text: Option<String>,
    },
}

pub fn apply(book: &mut Book, runs: &[Run], name: &str, args: Value) -> Result<Effect, String> {
    if !args
        .as_object()
        .is_some_and(|a| a.values().all(|v| !v.is_null()))
    {
        return Err("Supply named arguments and omit unused fields.".into());
    }
    let input = [(name.to_owned(), args)].into_iter().collect();
    let command: Command = serde_json::from_value(Value::Object(input))
        .map_err(|e| short(&format!("Invalid tool request. {e}"), 240))?;
    let result = match command {
        Command::Inspect { view } => inspect(book, runs, &view)?,
        Command::AdjustView(settings) => {
            settings.validate()?;
            return Ok(Effect::AdjustView(settings));
        }
        Command::Navigate { target, name } => {
            if matches!(
                target.as_str(),
                "projects"
                    | "properties"
                    | "shapes"
                    | "emma"
                    | "fleet"
                    | "fit"
                    | "focus"
                    | "center"
                    | "orbit"
                    | "flat"
                    | "reload"
                    | "help"
                    | "settings"
                    | "unobstructed"
                    | "hud"
            ) {
                if name.is_some() {
                    return Err(
                        "Omit name for an editor view. Select items before focus or center.".into(),
                    );
                }
                return Ok(Effect::Navigate(target));
            }
            let page = diagrams::destination(book, &target, name.as_deref())?;
            if !book.open(page) {
                return Err("The diagram is no longer available.".into());
            }
            location(book)
        }
        Command::Create { kind, name, node } => {
            diagrams::create(book, &kind, &name, node.as_deref())?;
            location(book)
        }
        Command::AddNode {
            kind,
            label,
            stack,
            note,
            x,
            y,
            width,
            height,
            color,
            detail,
        } => {
            let mut n = Node::new(kind, x.unwrap_or_default(), y.unwrap_or_default());
            n.w = width.unwrap_or(n.w);
            n.h = height.unwrap_or(n.h);
            n.color = color.unwrap_or(n.color);
            n.label = label;
            n.stack = stack.unwrap_or_default();
            n.note = note.unwrap_or_default();
            if let Some(detail) = detail {
                n.detail = diagrams::link(book, &detail)?;
            }
            if x.is_none() || y.is_none() {
                place(&mut n, book.page(), x.is_some(), y.is_some())?;
            }
            let reply = json!({"id":n.id,"x":n.x,"y":n.y});
            book.add(n)?;
            reply
        }
        Command::Connect {
            from,
            to,
            label,
            note,
            color,
            route,
            arrows,
            from_port,
            to_port,
            link_kind,
            cardinality,
        } => {
            let a = item(book.page(), &from, true)?;
            let b = item(book.page(), &to, true)?;
            let mut link = Link::new(a, b);
            link.label = label.unwrap_or_default();
            link.note = note.unwrap_or_default();
            link.color = color.unwrap_or(link.color);
            routing(
                &mut link,
                route,
                arrows,
                from_port,
                to_port,
                link_kind,
                cardinality,
            );
            let id = link.id;
            book.connect(link)?;
            json!({"id":id,"from":a,"to":b})
        }
        Command::Update {
            target,
            kind,
            label,
            stack,
            note,
            x,
            y,
            width,
            height,
            color,
            detail,
            route,
            arrows,
            from_port,
            to_port,
            link_kind,
            cardinality,
        } => {
            let id = item(book.page(), &target, false)?;
            if book.page().locked(id) {
                return Err("The item is locked.".into());
            }
            let node_only = kind.is_some()
                || stack.is_some()
                || x.is_some()
                || y.is_some()
                || width.is_some()
                || height.is_some()
                || detail.is_some();
            if node_only && book.page().node(id).is_none() {
                return Err("Only nodes have kind, position, size, stack or detail.".into());
            }
            let link_only = route.is_some()
                || arrows.is_some()
                || from_port.is_some()
                || to_port.is_some()
                || link_kind.is_some()
                || cardinality.is_some();
            if link_only && book.page().link(id).is_none() {
                return Err(
                    "Only connections have connector types, cardinality, routes, arrows or ports."
                        .into(),
                );
            }
            if !node_only && !link_only && label.is_none() && note.is_none() && color.is_none() {
                return Err("Provide a field to update.".into());
            }
            let detail = detail
                .as_deref()
                .map(|name| diagrams::link(book, name))
                .transpose()?;
            book.edit(|b| {
                let page = b.page_mut();
                if let Some(n) = page.nodes.iter_mut().find(|n| n.id == id) {
                    n.kind = kind.unwrap_or(n.kind);
                    n.x = x.unwrap_or(n.x);
                    n.y = y.unwrap_or(n.y);
                    n.w = width.unwrap_or(n.w);
                    n.h = height.unwrap_or(n.h);
                    n.color = color.unwrap_or(n.color);
                    if let Some(link) = detail {
                        n.detail = link;
                    }
                    if let Some(v) = label {
                        n.label = v;
                    }
                    if let Some(v) = note {
                        n.note = v;
                    }
                    if let Some(v) = stack {
                        n.stack = v;
                    }
                } else if let Some(e) = page.links.iter_mut().find(|e| e.id == id) {
                    e.color = color.unwrap_or(e.color);
                    routing(e, route, arrows, from_port, to_port, link_kind, cardinality);
                    if let Some(v) = label {
                        e.label = v;
                    }
                    if let Some(v) = note {
                        e.note = v;
                    }
                }
            })?;
            json!({"updated":id})
        }
        Command::Select { items } => {
            let mut seen = HashSet::new();
            let mut ids = Vec::new();
            for name in items {
                let id = item(book.page(), &name, false)?;
                if seen.insert(id) {
                    ids.push(id);
                }
            }
            book.selection = ids;
            selection(book)
        }
        Command::Edit { action, name } => {
            edit(book, &action, name.as_deref())?;
            selection(book)
        }
        Command::Plan {
            provider,
            scope,
            instruction,
        } => {
            let all = match scope.as_str() {
                "selection" if book.selection.is_empty() => {
                    return Err("Select items before planning.".into());
                }
                "selection" => false,
                "diagram" if book.page().nodes.is_empty() => {
                    return Err("Add a node before planning.".into());
                }
                "diagram" => true,
                _ => return Err("Choose diagram or selection scope.".into()),
            };
            if instruction.len() > 8192 || instruction.contains('\0') {
                return Err("Use an instruction of at most 8192 bytes.".into());
            }
            // Reject overlaps before the desk locks a wider scope. A pair of
            // selected endpoints also assigns the connector between them.
            let ids = if all {
                vec![]
            } else {
                book.page().scope(&book.selection)
            };
            if runs.iter().any(|r| {
                r.phase.active()
                    && r.brief.diagram.id == book.page().id
                    && (all
                        || r.brief.selection.is_empty()
                        || r.brief
                            .selection
                            .iter()
                            .any(|id| ids.binary_search(id).is_ok()))
            }) {
                return Err(
                    "Part of this scope already has an active assignment. Check Fleet.".into(),
                );
            }
            return Ok(Effect::Plan {
                provider,
                all,
                instruction,
            });
        }
        Command::Agent { action, run } => {
            let run = assignment(book, runs, run, false)?;
            match action.as_str() {
                "report" => report(run),
                "show" => return Ok(Effect::Show(run.id)),
                "cancel" if run.phase.active() => return Ok(Effect::Cancel(run.id)),
                "cancel" => return Err("That agent has already stopped.".into()),
                _ => {
                    return Err(
                        "Agents support report, show or cancel. Only the operator can approve."
                            .into(),
                    );
                }
            }
        }
        Command::ListFiles { run } => {
            assignment(book, runs, run, true)?;
            return Ok(Effect::Tool {
                path: "/api/manifest",
                args: json!({"run":run}),
            });
        }
        Command::ReadCode { run, path } => {
            assignment(book, runs, run, true)?;
            // The changed-file list omits inherited files. The server resolves
            // these paths inside the selected, immutable release.
            if path.len() > 240
                || path
                    .split('/')
                    .any(|s| s.is_empty() || s.starts_with('.') || s.contains(['\\', ':', '\0']))
            {
                return Err("Supply a relative source path in this release.".into());
            }
            return Ok(Effect::Tool {
                path: "/api/file",
                args: json!({"run":run,"path":path}),
            });
        }
        Command::WebSearch { query } => {
            if query.trim().is_empty() || query.len() > 1200 || query.contains('\0') {
                return Err("Use a short public search question.".into());
            }
            return Ok(Effect::Tool {
                path: "/api/search",
                args: json!({"query":query}),
            });
        }
        Command::Browser {
            run,
            action,
            target,
            text,
        } => {
            if assignment(book, runs, run, true)?.preview.is_none() {
                return Err("This release has no web preview.".into());
            }
            let target = target.unwrap_or_default();
            if action != "fill" && text.as_ref().is_some_and(|s| !s.is_empty()) {
                return Err("Only fill takes sample text.".into());
            }
            match action.as_str() {
                "open" | "snapshot" | "close" => {
                    if !target.is_empty() {
                        return Err("The run ID selects the preview. Omit target.".into());
                    }
                }
                "click" | "fill" => {
                    let reference = target.strip_prefix('@').unwrap_or(&target);
                    if !reference.strip_prefix('e').is_some_and(|s| {
                        (1..=8).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit())
                    }) {
                        return Err("Use an @eN reference from the current snapshot.".into());
                    }
                    if action == "fill" {
                        let input = text.as_ref().ok_or("Provide sample text to fill.")?;
                        if input.len() > 1024
                            || input.trim_start().starts_with('-')
                            || input
                                .chars()
                                .any(|c| c.is_control() && !matches!(c, '\n' | '\t'))
                        {
                            return Err("Use short sample text without command flags.".into());
                        }
                    }
                }
                _ => return Err("Unknown browser action.".into()),
            }
            return Ok(Effect::Tool {
                path: "/api/browser",
                args: json!({"run":run,"action":action,"target":target,"text":text.unwrap_or_default()}),
            });
        }
    };
    Ok(Effect::Reply(result))
}

// Never reinterpret a stale or out-of-scope ID as somebody else's label.
// A spoken label must identify exactly one item.
fn resolve<'a>(name: &str, choices: impl Iterator<Item = (Id, &'a str)>) -> Result<Id, String> {
    let id = name.parse::<Id>().ok();
    let mut found = None;
    let mut ambiguous = false;
    for (key, label) in choices {
        if Some(key) == id {
            return Ok(key);
        }
        if id.is_none() && !name.trim().is_empty() && label == name {
            ambiguous |= found.replace(key).is_some();
        }
    }
    if ambiguous {
        return Err("That name is ambiguous. Inspect and use an ID.".into());
    }
    found.ok_or_else(|| {
        format!(
            "No match for ‘{}’. Inspect and use an exact label or ID.",
            short(name, 80)
        )
    })
}

fn item(page: &Diagram, name: &str, nodes_only: bool) -> Result<Id, String> {
    let nodes = page.nodes.iter().map(|n| (n.id, n.label.as_str()));
    let links = page
        .links
        .iter()
        .filter(|_| !nodes_only)
        .map(|e| (e.id, e.label.as_str()));
    resolve(name, nodes.chain(links))
}

// Fill rows next to the first node. A supplied axis stays fixed. Include room
// for the captions below orbital shapes as well as the shape bounds.
fn place(node: &mut Node, page: &Diagram, fixed_x: bool, fixed_y: bool) -> Result<(), String> {
    let Some(first) = page.nodes.first() else {
        return Ok(());
    };
    if !fixed_x {
        node.x = first.x;
    }
    if !fixed_y {
        node.y = first.y;
    }
    for _ in 0..4096 {
        let collision = page.nodes.iter().find(|n| {
            (node.x - n.x).abs() < (node.w + n.w) / 2. + 48.
                && (node.y - n.y).abs() < (node.h + n.h) / 2. + 72.
        });
        let Some(n) = collision else {
            return Ok(());
        };
        let next_x = n.x + (node.w + n.w) / 2. + 56.;
        if fixed_x || (!fixed_y && next_x > first.x + 900.) {
            node.y = n.y + (node.h + n.h) / 2. + 80.;
            if !fixed_x {
                node.x = first.x;
            }
        } else {
            node.x = next_x;
        }
    }
    Err("No free slot nearby. Supply both x and y.".into())
}

fn edit(book: &mut Book, action: &str, name: Option<&str>) -> Result<(), String> {
    match action {
        "rename_project" | "rename_diagram" => {
            let name = name.unwrap_or_default().trim();
            if name.is_empty() || name.len() > 256 || name.contains('\0') {
                return Err("Supply a new name of up to 256 bytes.".into());
            }
            if action == "rename_project" {
                book.edit(|b| b.project_mut().name = name.into())
            } else {
                book.writable()?;
                book.edit(|b| b.page_mut().name = name.into())
            }
        }
        _ if name.is_some() => Err("Only rename actions accept a name.".into()),
        "undo" if !book.can_undo() => Err("Nothing to undo.".into()),
        "redo" if !book.can_redo() => Err("Nothing to redo.".into()),
        "undo" | "redo" => book.undo(action == "redo"),
        "lock" | "unlock" | "lock_page" | "unlock_page" => {
            book.lock(action.ends_with("_page"), action.starts_with("lock"))
        }
        "layout" => {
            book.writable()?;
            book.edit(|b| geometry::layout(b.page_mut()))
        }
        "reverse" => {
            book.writable()?;
            let selected: HashSet<_> = book.selection.iter().copied().collect();
            let editable = book
                .page()
                .links
                .iter()
                .filter(|e| !e.locked && selected.contains(&e.id))
                .count();
            if editable == 0 || editable != selected.len() {
                return Err("Select only unlocked connections to reverse.".into());
            }
            book.edit(|b| {
                for e in b
                    .page_mut()
                    .links
                    .iter_mut()
                    .filter(|e| selected.contains(&e.id))
                {
                    e.reverse();
                }
            })
        }
        "duplicate" => {
            book.writable()?;
            book.copy()?;
            book.paste()
        }
        "delete" => {
            // Manual delete keeps locked survivors. A tool call must either
            // delete the entire selection or leave everything alone.
            let ids = &book.selection;
            if ids.is_empty() {
                return Err("Select items to delete.".into());
            }
            if ids.iter().any(|&id| book.page().locked(id))
                || book
                    .page()
                    .links
                    .iter()
                    .any(|e| e.locked && (ids.contains(&e.from) || ids.contains(&e.to)))
            {
                return Err("Selection includes a locked item or endpoint.".into());
            }
            book.delete()
        }
        _ => Err("Unknown edit action.".into()),
    }
}

fn assignment<'a>(
    book: &Book,
    runs: &'a [Run],
    id: Id,
    completed: bool,
) -> Result<&'a Run, String> {
    let run = runs
        .iter()
        .find(|r| r.id == id && r.brief.project_id == book.project().id)
        .ok_or("No such run in the current project.")?;
    if completed && run.phase != Phase::Complete {
        return Err("Wait for a completed release.".into());
    }
    Ok(run)
}

fn location(book: &Book) -> Value {
    json!({
        "project":book.project().name, "project_id":book.project().id,
        "diagram":book.page().name, "diagram_id":book.page().id,
        "master_id":book.project().diagrams[0].id,
        "locked":book.page().locked,
    })
}

fn selection(book: &Book) -> Value {
    let mut out = location(book);
    out["selection"] = json!(book.selection.iter().take(64).collect::<Vec<_>>());
    out["selected_count"] = json!(book.selection.len());
    out
}

// Keep replies usable in a realtime conversation. Truncate text at UTF-8
// boundaries and collections between complete JSON records. Counts let Emma
// distinguish partial results from a genuinely empty list.
fn short(text: &str, bytes: usize) -> String {
    if text.len() <= bytes {
        return text.to_owned();
    }
    format!("{}…", &text[..text.floor_char_boundary(bytes)])
}

fn rows(values: impl Iterator<Item = Value>, mut bytes: usize) -> Value {
    Value::Array(
        values
            .take_while(|v| {
                let Some(left) = bytes.checked_sub(v.to_string().len() + 1) else {
                    return false;
                };
                bytes = left;
                true
            })
            .collect(),
    )
}

fn inspect(book: &Book, runs: &[Run], view: &str) -> Result<Value, String> {
    let page = book.page();
    let mut out = selection(book);
    match view {
        "diagram" => {
            let selected = &book.selection.iter().copied().collect::<HashSet<_>>();
            // Show selected items first so individual notes on a large
            // diagram remain accessible through select followed by inspect.
            let nodes = [true, false].into_iter().flat_map(|priority| {
                page.nodes
                    .iter()
                    .filter(move |n| selected.contains(&n.id) == priority)
                    .map(move |n| {
                        json!({
                            "id":n.id,"label":n.label,"kind":n.kind,"stack":n.stack,
                            "note":short(&n.note,if priority { 2048 } else { 512 }),
                            "x":n.x,"y":n.y,"width":n.w,"height":n.h,"color":n.color,
                            "locked":n.locked,"detail":n.detail,
                        })
                    })
            });
            out["node_count"] = json!(page.nodes.len());
            out["nodes"] = rows(nodes, 12288);
            let links = [true, false].into_iter().flat_map(|priority| {
                page.links
                    .iter()
                    .filter(move |e| selected.contains(&e.id) == priority)
                    .map(move |e| {
                        json!({
                            "id":e.id,"label":e.label,"from":e.from,"to":e.to,
                            "note":short(&e.note,if priority { 2048 } else { 512 }),
                            "locked":e.locked,"arrows":e.arrows,"route":e.route,"color":e.color,
                            "link_kind":e.kind, "cardinality":e.cardinality,
                            "from_port":attachment(e.from_port,e.trace.start),
                            "to_port":attachment(e.to_port,e.trace.end),
                        })
                    })
            });
            out["link_count"] = json!(page.links.len());
            // Fractional pins cost more than side names. Give complete links the
            // remaining reply budget after notes and the selected IDs.
            let remaining = 23_980usize.saturating_sub(out.to_string().len());
            out["links"] = rows(links, remaining);
        }
        "projects" => {
            let projects = &book.data.projects;
            out["project_count"] = json!(projects.len());
            out["projects"] = rows(
                projects.iter().map(|p| {
                    json!({
                        "id":p.id,"name":p.name,"diagram_count":p.diagrams.len(),
                    })
                }),
                6144,
            );
            let current = book.project();
            let ordered =
                std::iter::once(current).chain(projects.iter().filter(|p| p.id != current.id));
            out["diagrams"] = rows(
                ordered.flat_map(|p| {
                    p.diagrams.iter().enumerate().map(move |(i, d)| {
                        json!({
                            "project_id":p.id,"id":d.id,"name":d.name,
                            "master":i==0,"locked":d.locked,
                        })
                    })
                }),
                12288,
            );
        }
        "fleet" => {
            let recent = runs
                .iter()
                .filter(|r| r.brief.project_id == book.project().id);
            out["run_count"] = json!(recent.clone().count());
            out["runs"] = rows(recent.map(summary), 12288);
        }
        _ => return Err("Inspect diagram, projects or fleet.".into()),
    }
    Ok(out)
}

fn summary(run: &Run) -> Value {
    json!({
        "id":run.id, "provider":run.provider, "phase":run.phase, "created_at":run.created_at,
        "diagram":run.brief.diagram.name, "diagram_id":run.brief.diagram.id,
        "revision":run.brief.revision,"scope":if run.brief.selection.is_empty() { "diagram" } else { "selection" },
        "progress":short(&run.progress,400), "approved":run.approved_at.is_some(), "preview":run.preview.is_some(),
    })
}

fn report(run: &Run) -> Value {
    let mut out = summary(run);
    // The live diagram may have changed since planning. Report the original
    // names and IDs from the assignment, including any internal connectors.
    let scope = &run.brief.diagram;
    let nodes = scope
        .nodes
        .iter()
        .map(|n| json!({"id":n.id, "label":n.label, "kind":n.kind}));
    let links = scope
        .links
        .iter()
        .map(|e| json!({"id":e.id, "label":e.label, "from":e.from, "to":e.to}));
    out["items"] = rows(nodes.chain(links), 3072);
    out["item_count"] = json!(scope.nodes.len() + scope.links.len());
    out["instruction"] = json!(short(&run.instruction, 1024));
    out["changed_files"] = rows(run.files.iter().map(|path| json!(path)), 4096);
    out["changed_count"] = json!(run.files.len());
    out["documents"] = run.documents.as_ref().map_or(Value::Null, |d| {
        let mut docs = json!({});
        for (name, text) in d.sections() {
            docs[name.to_lowercase()] = json!(short(text, 2048));
        }
        docs
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    mod diagrams;
    mod properties;
    mod view;
    use station::{
        Library,
        fleet::{Brief, Documents},
    };

    fn book() -> Book {
        Book::new(Library {
            revision: 1,
            projects: vec![Project::new("Alpha")],
        })
    }

    fn call(book: &mut Book, name: &str, args: Value) -> Value {
        let Effect::Reply(value) = apply(book, &[], name, args).unwrap() else {
            panic!("Expected editor reply");
        };
        value
    }

    fn reject(b: &mut Book, name: &str, args: Value) {
        let before = b.data.clone();
        let cursor = (b.project().id, b.page().id, b.selection.clone(), b.serial);
        assert!(apply(b, &[], name, args).is_err());
        assert_eq!(b.data, before);
        assert_eq!(
            (b.project().id, b.page().id, b.selection.clone(), b.serial),
            cursor
        );
    }

    fn pair() -> Book {
        let mut b = book();
        call(
            &mut b,
            "add_node",
            json!({"kind":"Server","label":"API","x":50,"y":80,"stack":"Rust"}),
        );
        call(
            &mut b,
            "add_node",
            json!({"kind":"Database","label":"DB","y":80}),
        );
        call(
            &mut b,
            "connect",
            json!({"from":"API","to":"DB","label":"SQL"}),
        );
        b
    }

    #[test]
    fn diagram_edit_preserves_fields_and_is_one_undo_step() {
        let mut b = pair();
        let a = &b.page().nodes[0];
        let db = &b.page().nodes[1];
        assert!(db.x - a.x > (a.w + db.w) / 2.);
        assert_eq!(db.y, 80.);
        let id = a.id;
        call(
            &mut b,
            "update",
            json!({"target":id,"kind":"Worker","x":100,"note":"Dispatch"}),
        );
        call(&mut b, "update", json!({"target":"SQL","note":"Read only"}));
        let graph = call(&mut b, "inspect", json!({"view":"diagram"}));
        assert_eq!(graph["nodes"][0]["stack"], "Rust");
        assert_eq!(graph["nodes"][0]["kind"], "Worker");
        assert_eq!(graph["links"][0]["note"], "Read only");
        assert_eq!(graph["links"][0]["from"], json!(id));
        call(&mut b, "edit", json!({"action":"undo"}));
        assert!(b.page().links[0].note.is_empty());
        assert_eq!(b.page().node(id).unwrap().note, "Dispatch");
        call(&mut b, "edit", json!({"action":"redo"}));
        assert_eq!(b.page().links[0].note, "Read only");
    }

    #[test]
    fn locked_endpoints_and_ambiguous_names_fail_atomically() {
        let mut b = pair();
        call(&mut b, "edit", json!({"action":"lock"}));
        call(&mut b, "add_node", json!({"kind":"Note","label":"Todo"}));
        call(&mut b, "select", json!({"items":["API","Todo","API"]}));
        let before = b.data.clone();
        assert!(apply(&mut b, &[], "edit", json!({"action":"delete"})).is_err());
        assert_eq!(b.data, before);
        assert_eq!(b.selection.len(), 2);
        assert!(apply(&mut b, &[], "update", json!({"target":"SQL","note":"no"})).is_err());
        call(&mut b, "edit", json!({"action":"duplicate"}));
        let ids = b.selection.clone();
        assert!(apply(&mut b, &[], "select", json!({"items":["DB","API"]})).is_err());
        assert_eq!(b.selection, ids);
        assert!(apply(&mut b, &[], "update", json!({"target":"API","x":1})).is_err());
        call(&mut b, "update", json!({"target":ids[0],"label":"Copy"}));
        call(&mut b, "select", json!({"items":[]}));
        assert!(b.selection.is_empty());
    }

    #[test]
    fn inventory_and_navigation_stay_in_scope() {
        let mut b = pair();
        let original = b.project().id;
        let page = call(&mut b, "create", json!({"kind":"diagram","name":"Backend"}));
        call(&mut b, "create", json!({"kind":"project","name":"Beta"}));
        let inventory = call(&mut b, "inspect", json!({"view":"projects"}));
        assert_eq!(inventory["project_count"], 2);
        assert_eq!(inventory["diagrams"].as_array().unwrap().len(), 3);
        assert!(
            apply(
                &mut b,
                &[],
                "navigate",
                json!({"target":"diagram","name":"Backend"})
            )
            .is_err()
        );
        call(
            &mut b,
            "navigate",
            json!({"target":"project","name":original}),
        );
        assert_eq!(b.page().nodes.len(), 2);
        call(
            &mut b,
            "navigate",
            json!({"target":"diagram","name":page["diagram_id"]}),
        );
        assert_eq!(b.page().name, "Backend");
        let fit = apply(&mut b, &[], "navigate", json!({"target":"fit"})).unwrap();
        assert!(matches!(fit, Effect::Navigate(t) if t == "fit"));
    }

    #[test]
    fn partial_plan_requires_a_selection_and_cannot_approve_or_release_it() {
        let mut b = pair();
        let args = json!({"scope":"selection","provider":"OpenCode","instruction":"Implement the handler"});
        call(&mut b, "select", json!({"items":[]}));
        assert!(apply(&mut b, &[], "plan", args.clone()).is_err());
        call(&mut b, "select", json!({"items":["API","DB"]}));
        assert!(matches!(
            apply(&mut b, &[], "plan", args.clone()).unwrap(),
            Effect::Plan {
                all: false,
                provider: Provider::OpenCode,
                ..
            }
        ));
        let mut invalid = args;
        invalid["approve"] = json!(true);
        assert!(apply(&mut b, &[], "plan", invalid).is_err());
        call(&mut b, "edit", json!({"action":"lock"}));
        assert!(b.page().links[0].locked);
        let mut run = release(&b, &b.page().scope(&b.selection));
        run.phase = Phase::Review;
        let id = run.id;
        let runs = [run];
        b.set_active(&runs);
        assert!(apply(&mut b, &runs, "agent", json!({"action":"approve","run":id})).is_err());
        assert!(apply(&mut b, &runs, "edit", json!({"action":"unlock"})).is_err());
        assert!(apply(&mut b, &runs, "edit", json!({"action":"undo"})).is_err());
        let cancel = apply(&mut b, &runs, "agent", json!({"action":"cancel","run":id})).unwrap();
        assert!(matches!(cancel, Effect::Cancel(i) if i == id));
        call(
            &mut b,
            "add_node",
            json!({"kind":"Cloud","label":"Other work"}),
        );
        assert_eq!(b.page().nodes.len(), 3);
    }

    fn release(b: &Book, ids: &[Id]) -> Run {
        Run {
            id: Id::now_v7(),
            provider: Provider::Codex,
            phase: Phase::Complete,
            brief: Brief::capture(&b.data, b.page().id, ids).unwrap(),
            instruction: "Ship it".into(),
            documents: Some(Documents {
                scope: "Scope".into(),
                specification: "Spec".into(),
                plan: "Plan".into(),
                directives: "Directives".into(),
                checks: "Test browser".into(),
            }),
            progress: "Ready".into(),
            files: vec!["index.html".into()],
            baseline: None,
            approved_at: Some("approved".into()),
            created_at: "created".into(),
            directory: Some("internal".into()),
            preview: Some("internal".into()),
        }
    }

    #[test]
    fn assigned_connector_blocks_overlapping_plans_but_keeps_other_items_available() {
        let mut b = pair();
        b.lock(false, true).unwrap();
        let mut run = release(&b, &b.selection);
        run.phase = Phase::Planning;
        let runs = [run];
        let Effect::Reply(report) = apply(
            &mut b,
            &runs,
            "agent",
            json!({"action":"report","run":runs[0].id}),
        )
        .unwrap() else {
            panic!()
        };
        assert_eq!(report["item_count"], 1);
        assert_eq!(report["items"][0]["label"], "SQL");
        assert_eq!(report["items"][0]["id"], json!(b.selection[0]));
        let mut plan = json!({"scope":"diagram","provider":"Codex","instruction":"Draft a spec"});
        assert!(apply(&mut b, &runs, "plan", plan.clone()).is_err());
        plan["scope"] = json!("selection");
        call(&mut b, "select", json!({"items":["API","DB"]}));
        assert!(apply(&mut b, &runs, "plan", plan.clone()).is_err());
        call(&mut b, "select", json!({"items":["DB"]}));
        assert!(matches!(
            apply(&mut b, &runs, "plan", plan),
            Ok(Effect::Plan { all: false, .. })
        ));
        assert!(!b.page().locked);
        assert!(!b.page().nodes[0].locked);
    }

    #[test]
    fn reports_and_release_tools_do_not_cross_project_boundaries() {
        let mut b = pair();
        call(&mut b, "edit", json!({"action":"lock_page"}));
        let mut runs = [release(&b, &[])];
        let id = runs[0].id;
        let report = json!({"action":"report","run":id});
        let Effect::Reply(output) = apply(&mut b, &runs, "agent", report.clone()).unwrap() else {
            panic!()
        };
        assert_eq!(output["documents"]["checks"], "Test browser");
        assert!(!output.to_string().contains("internal"));
        assert_eq!(output["changed_files"][0], "index.html");
        assert!(matches!(
            apply(&mut b, &runs, "list_files", json!({"run":id})).unwrap(),
            Effect::Tool {
                path: "/api/manifest",
                ..
            }
        ));
        // A ZIP export is an operator action.
        assert!(apply(&mut b, &runs, "snapshot", json!({"run":id})).is_err());
        let source = json!({"run":id,"path":"src/lib.rs"});
        let browser = json!({"run":id,"action":"fill","target":"@e2","text":"Hello"});
        assert!(matches!(
            apply(&mut b, &runs, "read_code", source.clone()).unwrap(),
            Effect::Tool {
                path: "/api/file",
                ..
            }
        ));
        assert!(matches!(
            apply(&mut b, &runs, "browser", browser.clone()).unwrap(),
            Effect::Tool {
                path: "/api/browser",
                ..
            }
        ));
        assert!(
            apply(
                &mut b,
                &runs,
                "read_code",
                json!({"run":id,"path":"../other/release"})
            )
            .is_err()
        );
        runs[0].phase = Phase::Building;
        assert!(apply(&mut b, &runs, "list_files", json!({"run":id})).is_err());
        assert!(apply(&mut b, &runs, "browser", browser.clone()).is_err());
        assert!(apply(&mut b, &runs, "read_code", source.clone()).is_err());
        runs[0].phase = Phase::Complete;
        call(&mut b, "create", json!({"kind":"project","name":"Beta"}));
        assert!(apply(&mut b, &runs, "agent", report).is_err());
        assert!(apply(&mut b, &runs, "list_files", json!({"run":id})).is_err());
        assert!(apply(&mut b, &runs, "browser", browser).is_err());
        assert!(apply(&mut b, &runs, "read_code", source).is_err());
        let Effect::Reply(fleet) =
            apply(&mut b, &runs, "inspect", json!({"view":"fleet"})).unwrap()
        else {
            panic!()
        };
        assert_eq!(fleet["run_count"], 0);
    }

    #[test]
    fn preview_targets_only_a_release_or_a_control_from_its_snapshot() {
        let mut b = pair();
        b.lock(true, true).unwrap();
        let runs = [release(&b, &[])];
        let id = runs[0].id;
        for args in [
            json!({"run":id,"action":"open","target":"other"}),
            json!({"run":id,"action":"click","target":"@@e1"}),
            json!({"run":id,"action":"fill","target":"@e2","text":"--flag"}),
            json!({"run":id,"action":"fill","target":"@e2","text":"x".repeat(1025)}),
            json!({"run":id,"action":"snapshot","text":"unused"}),
        ] {
            assert!(apply(&mut b, &runs, "browser", args).is_err());
        }
        let open = json!({"run":id,"action":"open"});
        assert!(apply(&mut b, &runs, "browser", open).is_ok());
    }

    #[test]
    fn selected_notes_survive_the_realtime_budget() {
        let mut b = book();
        for i in 0..180 {
            let mut n = Node::new(Kind::Note, i as f32 * 200., 0.);
            n.note = "船".repeat(2048);
            b.page_mut().nodes.push(n);
        }
        let last = b.page().nodes.last().unwrap().id;
        b.select(last, false);
        let v = call(&mut b, "inspect", json!({"view":"diagram"}));
        assert_eq!(v["nodes"][0]["id"], json!(last));
        assert!(v["nodes"][0]["note"].as_str().unwrap().ends_with('…'));
        assert!(v.to_string().len() < 24000);
        assert_eq!(v["node_count"], 180);

        for _ in 0..90 {
            let mut link = Link::new(b.page().nodes[0].id, last);
            link.set_kind(LinkKind::Relationship);
            link.trace.start = Some([0.95, 0.123]);
            link.trace.end = Some([0., 0.62]);
            b.selection.push(link.id);
            b.page_mut().links.push(link);
        }
        let v = call(&mut b, "inspect", json!({"view":"diagram"}));
        assert!(v.to_string().len() < 24000);
        assert!(v["links"].as_array().unwrap().len() >= 16);
        assert_eq!(v["link_count"], 90);
    }
}
