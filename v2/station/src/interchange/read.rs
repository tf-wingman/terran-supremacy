//! Import native draw.io XML, including raw-DEFLATE pages. No embedded HTML,
//! remote resources, links to scripts or other actions are executed.
mod sheets;
use crate::{
    Arrows, Cardinality, Diagram, Id, Kind, Library, Link, LinkKind, Node, Port, Project, Route,
};
use base64::{Engine, engine::general_purpose as b64};
use roxmltree::{Document, ParsingOptions};
use std::collections::{HashMap, HashSet};

type Xml<'a> = roxmltree::Node<'a, 'a>;
const MAX_FILE: usize = 8 * 1024 * 1024;
const MAX_INFLATED: usize = 24 * 1024 * 1024;
const MAX_CELLS: usize = 8192;
// The official draw.io SVG writer emits this declaration. Discard only
// this literal. All other document type declarations stay forbidden.
const SVG_HEADER: &str = r#"<!DOCTYPE svg PUBLIC "-//W3C//DTD SVG 1.1//EN" "http://www.w3.org/Graphics/SVG/1.1/DTD/svg11.dtd">"#;

fn parse(source: &str) -> Result<Document<'_>, String> {
    let options = ParsingOptions {
        nodes_limit: 120_000,
        ..Default::default()
    };
    Document::parse_with_options(source, options)
        .map_err(|error| format!("Invalid diagram XML at {}", error.pos()))
}

fn expand(text: &str, remaining: &mut usize) -> Result<String, String> {
    let input: String = text.split_ascii_whitespace().collect();
    let compressed = b64::STANDARD
        .decode(&input)
        .or_else(|_| b64::STANDARD_NO_PAD.decode(&input))
        .map_err(|_| "Expected draw.io XML or a compressed diagram")?;
    if compressed.is_empty() || *remaining == 0 {
        return Err("Missing or oversized diagram data".into());
    }
    let raw = miniz_oxide::inflate::decompress_to_vec_with_limit(&compressed, *remaining)
        .map_err(|_| "The diagram is damaged or exceeds the 24 MiB expansion limit")?;
    *remaining -= raw.len();
    percent_encoding::percent_decode(&raw)
        .decode_utf8()
        .map(|s| s.into_owned())
        .map_err(|_| "The compressed page is not UTF-8".into())
}

fn child<'a>(node: Xml<'a>, name: &str) -> Option<Xml<'a>> {
    node.children().find(|el| el.has_tag_name(name))
}

// draw.io IDs are unique within a page. A copied page may reuse all of
// the original UUIDs, while the station requires project-wide identities.
fn id(value: &str, used: &mut HashSet<Id>) -> Id {
    let id = Id::parse_str(value)
        .ok()
        .filter(|id| !id.is_nil() && !used.contains(id))
        .unwrap_or_else(Id::now_v7);
    used.insert(id);
    id
}

/// Preserve identities on round trips. Call fresh_ids before inserting a copy
/// into a library that may already contain the same pages.
pub fn from_drawio(s: &str) -> Result<Project, String> {
    if s.len() > MAX_FILE {
        return Err("Choose a draw.io file up to 8 MiB".into());
    }
    let source = s.replacen(SVG_HEADER, "", 1);
    let doc = parse(&source)?;
    let embedded;
    let root = if doc.root_element().tag_name().name() == "svg" {
        // Read only the model. Never render, resolve or execute SVG content.
        embedded = parse(
            doc.root_element()
                .attribute("content")
                .ok_or("SVG has no editable draw.io copy")?,
        )?;
        embedded.root_element()
    } else {
        doc.root_element()
    };
    let sources: Vec<_> = match root.tag_name().name() {
        "mxfile" => root
            .children()
            .filter(|n| n.has_tag_name("diagram"))
            .collect(),
        "mxGraphModel" | "diagram" => vec![root],
        _ => return Err("Open a .drawio file or paste an mxGraphModel".into()),
    };
    if sources.is_empty() || sources.len() > 256 {
        return Err("Expected between 1 and 256 diagram pages".into());
    }
    // Resolve forward references even when the destination page is compressed.
    let mut page_ids = HashMap::new();
    let mut used = HashSet::new();
    let mut project = Project {
        id: Id::now_v7(),
        name: "Imported project".into(),
        diagrams: vec![],
    };
    for (i, source) in sources.iter().enumerate() {
        let name = source
            .attribute("name")
            .filter(|s| !s.trim().is_empty())
            .map(String::from)
            .unwrap_or_else(|| format!("Page {}", i + 1));
        let mut page = Diagram::new(name);
        if let Some(key) = source.attribute("id") {
            page.id = id(key, &mut used);
            if page_ids.insert(key, page.id).is_some() {
                return Err("Duplicate draw.io page ID".into());
            }
        }
        project.diagrams.push(page);
    }
    let mut remaining = MAX_INFLATED;
    let mut cells = MAX_CELLS;
    for (index, source) in sources.into_iter().enumerate() {
        let expanded;
        let decoded;
        let model = if source.has_tag_name("mxGraphModel") {
            source
        } else if let Some(model) = child(source, "mxGraphModel") {
            model
        } else {
            let text = source.text().unwrap_or("").trim();
            expanded = if text.starts_with('<') {
                text.into()
            } else {
                expand(text, &mut remaining)?
            };
            decoded = parse(&expanded)?;
            decoded.root_element()
        };
        if !model.has_tag_name("mxGraphModel") {
            return Err("Missing mxGraphModel".into());
        }
        let root = child(model, "root").ok_or("Missing graph root")?;
        if index == 0
            && let Some(data) = root.children().find(|n| n.attribute("id") == Some("0"))
        {
            if let Some(raw) = data.attribute("tsProjectId") {
                project.id = id(raw, &mut used)
            }
            if let Some(name) = data.attribute("tsProject") {
                project.name = name.into()
            }
        }
        read_page(
            root,
            &mut project.diagrams[index],
            &page_ids,
            &mut cells,
            &mut used,
        )
        .map_err(|cause| format!("Page {} · {cause}", index + 1))?;
    }
    let mut library = Library {
        revision: 0,
        projects: vec![project],
    };
    library.validate()?;
    Ok(library.projects.remove(0))
}

/// Remap every relationship before adding a copy of a design to the inventory.
pub fn fresh_ids(p: &mut Project) {
    p.id = Id::now_v7();
    let mut ids = HashMap::new();
    for d in &mut p.diagrams {
        let old = d.id;
        d.id = Id::now_v7();
        ids.insert(old, d.id);
        for n in &mut d.nodes {
            let old = n.id;
            n.id = Id::now_v7();
            ids.insert(old, n.id);
        }
    }
    for d in &mut p.diagrams {
        for n in &mut d.nodes {
            n.detail = n.detail.and_then(|id| ids.get(&id).copied())
        }
        for e in &mut d.links {
            e.id = Id::now_v7();
            e.from = ids.get(&e.from).copied().unwrap_or(e.from);
            e.to = ids.get(&e.to).copied().unwrap_or(e.to);
        }
    }
}

fn plain(html: &str) -> String {
    let mut text = String::new();
    let mut rest = html;
    while let Some((part, after)) = rest.split_once('<') {
        let Some((tag, next)) = after.split_once('>') else {
            break;
        };
        text.push_str(part);
        let tag = tag
            .split_ascii_whitespace()
            .next()
            .unwrap_or("")
            .trim_end_matches('/');
        if tag.eq_ignore_ascii_case("br")
            || (["div", "p", "li"]
                .iter()
                .any(|s| tag.eq_ignore_ascii_case(s))
                && !text.is_empty()
                && !text.ends_with('\n'))
        {
            text.push('\n')
        }
        rest = next;
    }
    text.push_str(rest);
    html_escape::decode_html_entities(&text).replace('\u{a0}', " ")
}

#[derive(Clone, Copy)]
struct Cell<'a> {
    data: Xml<'a>,
    cell: Xml<'a>,
    geo: Option<Xml<'a>>,
    key: &'a str,
}
impl<'a> Cell<'a> {
    fn new(data: Xml<'a>) -> Option<Self> {
        let cell = if data.has_tag_name("mxCell") {
            data
        } else {
            child(data, "mxCell")?
        };
        let key = data
            .attribute("id")
            .or_else(|| cell.attribute("id"))
            .unwrap_or("");
        Some(Self {
            data,
            cell,
            geo: child(cell, "mxGeometry"),
            key,
        })
    }
    fn attr(self, key: &str) -> &'a str {
        self.data
            .attribute(key)
            .or_else(|| self.cell.attribute(key))
            .unwrap_or("")
    }
    fn flag(self, key: &str) -> bool {
        matches!(self.cell.attribute(key), Some("1" | "true"))
    }
    fn style(self, key: &str) -> Option<&'a str> {
        self.style_value(key, "1")
    }
    fn style_value(self, key: &str, bare: &'a str) -> Option<&'a str> {
        self.cell.attribute("style")?.rsplit(';').find_map(|pair| {
            let (name, value) = pair.split_once('=').unwrap_or((pair, bare));
            (name.trim() == key).then_some(value.trim())
        })
    }
    fn attachment(self, prefix: &str) -> (Option<Port>, Option<[f32; 2]>) {
        let coord = |key: &str| {
            self.style_value(key, "")?
                .parse::<f32>()
                .ok()
                .filter(|n| (0. ..=1.).contains(n))
        };
        if let (Some(x), Some(y)) = (coord(&format!("{prefix}X")), coord(&format!("{prefix}Y"))) {
            if self.style(&format!("{prefix}Perimeter")) != Some("0")
                && let Some(side) = Port::ALL.into_iter().find(|p| p.fraction() == [x, y])
            {
                return (Some(side), None);
            }
            return (None, Some([x, y]));
        }
        (None, None)
    }

    fn point(self, key: &str) -> Result<Option<[f32; 2]>, String> {
        self.geo
            .and_then(|g| {
                g.children()
                    .find(|n| n.has_tag_name("mxPoint") && n.attribute("as") == Some(key))
            })
            .map(|p| point(Some(p)).map(|v| v.map(|x| x as f32)))
            .transpose()
    }

    fn notation(self, e: &mut Link, [dx, dy]: [f64; 2], sequence: bool) -> Result<(), String> {
        let start = self.style("startArrow");
        let end = self.style("endArrow");
        let arity = |value| match value {
            Some("ERone") => Some(Cardinality::One),
            Some("ERmany") => Some(Cardinality::Many),
            _ => Cardinality::ALL
                .into_iter()
                .find(|k| Some(super::marker(*k)) == value),
        };
        let dashed = self.style("dashed") == Some("1");
        e.trace.label = self.point("offset")?;
        if let Some(array) = self.geo.and_then(|g| child(g, "Array")) {
            for pt in array.children().filter(|p| p.has_tag_name("mxPoint")) {
                let [x, y] = point(Some(pt))?;
                e.trace.via.push([(x + dx) as f32, (y + dy) as f32]);
            }
            if e.trace.via.len() == 1 && self.style("noEdgeStyle") != Some("1") {
                e.bend = e.trace.via.pop();
            }
        }
        if let (Some(a), Some(b)) = (arity(start), arity(end)) {
            e.set_kind(LinkKind::Relationship);
            e.cardinality = Some([a, b]);
        } else {
            let first = start.is_some_and(|v| v != "none");
            let last = end != Some("none");
            e.kind = LinkKind::ALL
                .into_iter()
                .find(|k| k.name() == self.attr("tsLinkKind"))
                .unwrap_or(match (sequence, dashed, first || last) {
                    (true, true, _) => LinkKind::Reply,
                    (true, false, _) => LinkKind::Message,
                    (_, true, false) => LinkKind::Reference,
                    (_, true, true) => LinkKind::Signal,
                    _ => LinkKind::Bridge,
                });
            e.arrows = match (first, last) {
                (true, true) => Arrows::Both,
                (false, false) => Arrows::None,
                (true, false) => {
                    e.reverse();
                    Arrows::Forward
                }
                _ => Arrows::Forward,
            };
        }
        Ok(())
    }
    fn label(self) -> String {
        let value = self
            .data
            .attribute("label")
            .or_else(|| self.cell.attribute("value"))
            .unwrap_or("");
        if self.style("html") == Some("1") {
            plain(value)
        } else {
            value.into()
        }
    }
    fn note(self) -> String {
        self.data
            .attribute("note")
            .or_else(|| self.data.attribute("tooltip"))
            .unwrap_or("")
            .into()
    }
    fn locked(self) -> bool {
        self.style("locked") == Some("1") || self.flag("locked")
    }
    fn kind(self) -> Kind {
        if let Some(kind) = Kind::ALL
            .into_iter()
            .find(|k| k.name() == self.attr("tsKind"))
        {
            return kind;
        }
        let style = self.cell.attribute("style").unwrap_or("");
        // A stencil can be a qualified shape name or the icon inside an
        // infrastructure library's resourceIcon wrapper.
        let shape = self
            .style("shape")
            .or_else(|| {
                style
                    .rsplit(';')
                    .find(|part| !part.is_empty() && !part.contains('='))
            })
            .unwrap_or("");
        let shape = if shape.ends_with("resourceIcon") {
            self.style("resIcon").unwrap_or(shape)
        } else {
            shape
        };
        let name = shape.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
        match name.as_str() {
            "ellipse" | "circle" | "doubleellipse" | "application" | "mobile" => Kind::App,
            "umlactor" | "actor" | "user" | "users" | "person" => Kind::User,
            "cylinder" | "cylinder3" | "database" | "datastore" | "rds" | "dynamodb" | "aurora" => {
                Kind::Database
            }
            "cloud" | "internet" | "cloudfront" => Kind::Cloud,
            "rhombus" | "diamond" | "decision" => Kind::Decision,
            "text" | "label" => Kind::Text,
            "note" | "stickynote" => Kind::Note,
            "hexagon" => Kind::External,
            "parallelogram" | "queue" | "sqs" => Kind::Queue,
            "cache" | "redis" | "elasticache" => Kind::Cache,
            "process" => Kind::Process,
            "table" | "entity" => Kind::Table,
            "umllifeline" | "lifeline" => Kind::Lifeline,
            "gateway" | "api_gateway" => Kind::Gateway,
            "s3" | "bucket" | "s3_bucket" => Kind::Bucket,
            "group" | "swimlane" => Kind::Rectangle,
            _ => Kind::Server,
        }
    }
    fn color(self) -> u8 {
        if let Ok(index) = self.attr("tsColor").parse() {
            return index;
        }
        // Preserve common draw.io swatches even without Terran metadata.
        for key in ["fillColor", "strokeColor"] {
            let Some(value) = self.style(key) else {
                continue;
            };
            match value.to_ascii_lowercase().as_str() {
                "#dae8fc" | "#6c8ebf" => return 0,
                "#b0e3e6" | "#0e8088" => return 1,
                "#d5e8d4" | "#82b366" => return 2,
                "#fff2cc" | "#d6b656" | "#ffe6cc" | "#d79b00" => return 3,
                "#f8cecc" | "#b85450" => return 4,
                "#e1d5e7" | "#9673a6" => return 5,
                "#f5f5f5" | "#666666" => return 6,
                _ => {}
            }
        }
        0
    }
}

fn number(el: Option<Xml<'_>>, key: &str, fallback: f64) -> Result<f64, String> {
    let Some(value) = el.and_then(|e| e.attribute(key)) else {
        return Ok(fallback);
    };
    value
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
        .ok_or_else(|| format!("Invalid coordinate {key}"))
}

fn point(el: Option<Xml<'_>>) -> Result<[f64; 2], String> {
    Ok([number(el, "x", 0.)?, number(el, "y", 0.)?])
}

// Rich-text annotations can be much longer than a Terran label, especially
// when a short visible string contains multi-byte characters.
fn split_label(label: &mut String, note: &mut String) -> Result<(), String> {
    if label.len() <= 512 {
        return Ok(());
    }
    let full = if note.is_empty() {
        label.clone()
    } else {
        format!("{label}\n\n{note}")
    };
    if full.len() > 65536 {
        return Err("A label and its note exceed 64 KiB".into());
    }
    *note = full;
    label.truncate(label.floor_char_boundary(509));
    label.push('…');
    Ok(())
}

fn anchor(x: f32, y: f32) -> Node {
    let mut n = Node::new(Kind::Text, x, y);
    n.w = 32.;
    n.h = 24.;
    n.label.clear();
    n
}

// Vertex positions belong to their parent. Flatten nested groups into the
// shared world plane. A depth limit also rejects cyclic parent references.
fn origin<'a>(mut c: Cell<'a>, cells: &HashMap<&str, Cell<'a>>) -> Result<[f64; 2], String> {
    let mut sum = [0., 0.];
    for _ in 0..32 {
        let parent = cells.get(c.attr("parent"));
        let [mut x, mut y] = point(c.geo)?;
        if let Some(geo) = c.geo
            && geo.attribute("relative") == Some("1")
        {
            let container = parent.and_then(|p| p.geo);
            let [dx, dy] =
                point(child(geo, "mxPoint").filter(|pt| pt.attribute("as") == Some("offset")))?;
            x = x * number(container, "width", 1.)? + dx;
            y = y * number(container, "height", 1.)? + dy;
        }
        sum[0] += x;
        sum[1] += y;
        if let Some(p) = parent
            && p.flag("vertex")
        {
            c = *p
        } else {
            return Ok(sum);
        }
    }
    Err("Circular or deeply nested group".into())
}

fn read_page(
    root: Xml<'_>,
    page: &mut Diagram,
    pages: &HashMap<&str, Id>,
    remaining: &mut usize,
    used: &mut HashSet<Id>,
) -> Result<(), String> {
    let ordered: Vec<_> = root
        .children()
        .filter(|e| e.is_element())
        .filter_map(Cell::new)
        .collect();
    *remaining = remaining
        .checked_sub(ordered.len())
        .ok_or("More than 8192 cells")?;
    let mut cells = HashMap::new();
    for c in &ordered {
        if c.key.is_empty() || cells.insert(c.key, *c).is_some() {
            return Err("Missing or duplicate cell ID".into());
        }
    }
    let layers: Vec<_> = ordered.iter().filter(|c| c.attr("parent") == "0").collect();
    page.locked = !layers.is_empty() && layers.iter().all(|l| l.locked());
    let page_locked = page.locked;
    let is_locked = |c: Cell| {
        c.locked() || (!page_locked && cells.get(c.attr("parent")).is_some_and(|p| p.locked()))
    };
    let sheet = sheets::matches(&cells);
    let sequence = sheet && cells["page-type"].label() == "Sequence";
    let mut ids = HashMap::new();
    let mut labels: HashMap<&str, Vec<String>> = HashMap::new();
    for c in ordered.iter().filter(|c| c.flag("vertex")) {
        if sheet && sheets::header(c.key) {
            continue;
        }
        if cells.get(c.attr("parent")).is_some_and(|p| p.flag("edge")) {
            labels.entry(c.attr("parent")).or_default().push(c.label());
            continue;
        }
        let [x, y] = origin(*c, &cells)?;
        let mut n = Node::new(c.kind(), 0., 0.);
        n.id = id(c.key, used);
        ids.insert(c.key, n.id);
        let w = number(c.geo, "width", n.w.into())?;
        let h = number(c.geo, "height", n.h.into())?;
        // Widths originated as f32. Round them before restoring the center
        // so decimal serialization never shifts a node close to zero.
        n.x = (x + f64::from(w as f32) * 0.5) as f32;
        n.y = (y + f64::from(h as f32) * 0.5) as f32;
        n.w = w.max(32.) as f32;
        n.h = h.max(24.) as f32;
        n.label = c.label();
        n.note = c.note();
        n.stack = c
            .data
            .attribute("tsStack")
            .or_else(|| c.data.attribute("stack"))
            .unwrap_or("")
            .into();
        if let Ok(lines) = c.attr("tsTitleLines").parse::<usize>()
            && lines > 0
            && !c.attr("tsKind").is_empty()
        {
            let mut body = String::new();
            if let Some((at, _)) = n.label.match_indices('\n').nth(lines - 1) {
                body = n.label.split_off(at + 1);
                n.label.pop();
            }
            if n.kind == Kind::Note {
                n.note = body;
            } else {
                n.stack = body;
            }
        }
        n.color = c.color();
        if sheet {
            sheets::component(*c, &mut n);
        }
        split_label(&mut n.label, &mut n.note)?;
        n.locked = is_locked(*c);
        n.detail = c
            .attr("link")
            .strip_prefix("data:page/id,")
            .and_then(|key| pages.get(key))
            .copied();
        page.nodes.push(n);
    }
    let stems = if sequence {
        sheets::lifelines(&ordered, page)?
    } else {
        HashSet::new()
    };
    for c in ordered
        .iter()
        .filter(|c| c.flag("edge") && !stems.contains(c.key))
    {
        let [dx, dy] = cells
            .get(c.attr("parent"))
            .filter(|p| p.flag("vertex"))
            .map(|p| origin(*p, &cells))
            .transpose()?
            .unwrap_or_default();
        let mut endpoint =
            |key: &str, point_type: &str| -> Result<(Id, Option<[f32; 2]>), String> {
                if let Some(&id) = ids.get(c.attr(key)) {
                    return Ok((id, None));
                }
                // A dangling line with an explicit endpoint gets an editable,
                // visually empty text anchor instead of losing the connection.
                if let Some(p) = c
                    .geo
                    .and_then(|g| g.children().find(|n| n.attribute("as") == Some(point_type)))
                {
                    let [x, y] = point(Some(p))?;
                    let pos = [(x + dx) as f32, (y + dy) as f32];
                    if sequence && let Some((id, anchor)) = sheets::participant(page, pos) {
                        return Ok((id, Some(anchor)));
                    }
                    let anchor = anchor(pos[0], pos[1]);
                    let id = anchor.id;
                    page.nodes.push(anchor);
                    return Ok((id, None));
                }
                Err(format!("Connector has no {key} shape or point"))
            };
        let (a, start) = endpoint("source", "sourcePoint")?;
        let (b, end) = endpoint("target", "targetPoint")?;
        let mut e = Link::new(a, b);
        e.trace.start = start;
        e.trace.end = end;
        if ids.contains_key(c.attr("source")) {
            (e.from_port, e.trace.start) = c.attachment("exit");
        }
        if ids.contains_key(c.attr("target")) {
            (e.to_port, e.trace.end) = c.attachment("entry");
        }
        e.id = id(c.key, used);
        e.label = c.label();
        if let Some(parts) = labels.remove(c.key) {
            for part in parts {
                if !e.label.is_empty() {
                    e.label.push('\n')
                }
                e.label.push_str(&part);
            }
        }
        e.note = c.note();
        split_label(&mut e.label, &mut e.note)?;
        e.color = c.color();
        e.locked = is_locked(*c);
        e.route = if c.style("curved") == Some("1") {
            Route::Curve
        } else if matches!(
            c.style("edgeStyle"),
            Some("orthogonalEdgeStyle" | "elbowEdgeStyle" | "segmentEdgeStyle")
        ) {
            Route::Orthogonal
        } else {
            Route::Direct
        };
        c.notation(&mut e, [dx, dy], sequence)?;
        page.links.push(e);
    }
    Ok(())
}

#[test]
fn expansion_budget_is_shared_between_compressed_pages() {
    let mut remaining = 1500;
    let data = b64::STANDARD.encode(miniz_oxide::deflate::compress_to_vec(&[b'x'; 1024], 1));
    assert_eq!(expand(&data, &mut remaining).unwrap().len(), 1024);
    assert!(expand(&data, &mut remaining).is_err());
}
