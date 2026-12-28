//! Architecture sheets use four running header cells and HTML titles.
//! Recognize the complete convention so a regular drawing with a similar
//! colour or an isolated cell called "section" keeps its normal semantics.
use super::{Cell, Diagram, HashMap, HashSet, Id, Kind, Node, plain};

const HEADER: [&str; 4] = ["section", "page-title", "page-type", "rule"];

pub(super) fn matches(cells: &HashMap<&str, Cell>) -> bool {
    HEADER
        .iter()
        .all(|key| cells.get(key).is_some_and(|c| c.flag("vertex")))
        && cells["page-type"].style("text").is_some()
}

pub(super) fn header(key: &str) -> bool {
    HEADER.contains(&key)
}

pub(super) fn component(c: Cell, n: &mut Node) {
    let raw = c.attr("value");
    if c.style("overflow") == Some("fill") && raw.contains("background-color:#163b57") {
        let fields = plain(&raw.replace("</b>", "</b>  "));
        let mut lines = fields.lines();
        n.kind = Kind::Table;
        n.label = lines.next().unwrap_or("").trim().to_owned();
        n.stack = lines
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("\n");
        n.color = 1;
        return;
    }
    if let Some((heading, body)) = raw.split_once("</b>") {
        n.label = plain(heading);
        n.stack = plain(body);
    } else if n.kind == Kind::Note {
        n.stack = std::mem::take(&mut n.label);
        n.label = "Note".to_owned();
    }
    let title = n.label.to_ascii_lowercase();
    let fill = c.style("fillColor").unwrap_or("");
    (n.kind, n.color) = match fill {
        "#f6f9fc" => (Kind::Frame, 6),
        "#eaf0f7" => (Kind::Phase, 0),
        "#fff8df" => (Kind::Note, 3),
        "#fff2d7" => (Kind::Decision, 3),
        "#fff0eb" => (Kind::Failure, 4),
        "#e6f6eb" => (Kind::Success, 2),
        "#ffffff" => (Kind::Process, 6),
        "#eaf3ff"
            if matches!(
                title.as_str(),
                "creator" | "user" | "guest" | "customer" | "agent" | "ai agent"
            ) =>
        {
            (Kind::User, 0)
        }
        "#eaf3ff" => (Kind::App, 0),
        _ if title.split_whitespace().any(|s| s == "s3" || s == "bucket") => (Kind::Bucket, 3),
        "#e3f6f3" if c.style("shape") == Some("process") => (Kind::Queue, 1),
        "#e3f6f3" if title.contains("redis") => (Kind::Cache, 1),
        "#e3f6f3" => (Kind::Database, 1),
        _ if title.contains("cloudfront") || title.contains("gateway") => (Kind::Gateway, 0),
        _ if title.contains("wallet") || title.contains("billing") => (Kind::Wallet, 3),
        _ if title.contains("model") || title.contains("llm") || title.contains("ai provider") => {
            (Kind::Model, 5)
        }
        "#f0efff" if title.contains("worker") => (Kind::Worker, 5),
        "#f0efff" => (Kind::Server, 5),
        "#f9ecfa" => (Kind::External, 5),
        _ => (n.kind, n.color),
    };
    if n.kind == Kind::Note {
        n.note = std::mem::take(&mut n.stack);
    }
}

// A sequence sheet contains one dashed vertical stroke per participant.
// Fold it into the header and attach each message by position on that stem.
pub(super) fn lifelines<'a>(
    ordered: &[Cell<'a>],
    page: &mut Diagram,
) -> Result<HashSet<&'a str>, String> {
    let mut consumed = HashSet::new();
    for c in ordered.iter().filter(|c| {
        c.flag("edge")
            && c.style("dashed") == Some("1")
            && c.style("endArrow") == Some("none")
            && c.label().is_empty()
    }) {
        let (Some([x, y]), Some([tx, ty])) = (c.point("sourcePoint")?, c.point("targetPoint")?)
        else {
            continue;
        };
        if (x - tx).abs() > 0.1 || ty <= y {
            continue;
        }
        if let Some(n) = page.nodes.iter_mut().find(|n| {
            !n.kind.backdrop() && (n.x - x).abs() < 0.1 && (n.y + n.h * 0.5 - y).abs() < 0.1
        }) {
            let top = n.y - n.h * 0.5;
            n.kind = Kind::Lifeline;
            n.h = ty - top;
            n.y = top + n.h * 0.5;
            consumed.insert(c.key);
        }
    }
    Ok(consumed)
}

pub(super) fn participant(page: &Diagram, [x, y]: [f32; 2]) -> Option<(Id, [f32; 2])> {
    page.nodes.iter().find_map(|n| {
        let t = (y - n.y) / n.h + 0.5;
        (n.kind == Kind::Lifeline && (x - n.x).abs() < 0.1 && (0. ..=1.).contains(&t))
            .then_some((n.id, [0.5, t]))
    })
}
