//! A plain, reviewable brief for sharing without an editor or a running agent.
use crate::{Arrows, Kind, LinkKind, Project};
use std::{collections::HashMap, fmt::Write};

// Preserve free text as text even in renderers that allow raw HTML.
fn inline(text: &str) -> String {
    let mut s = String::new();
    for ch in text.chars() {
        match ch {
            '&' => s.push_str("&amp;"),
            '<' => s.push_str("&lt;"),
            '>' => s.push_str("&gt;"),
            '\n' | '\r' | '\t' => s.push(' '),
            '\\' | '[' | ']' | '*' | '_' | '`' | '|' | '#' | '~' => {
                s.push('\\');
                s.push(ch);
            }
            _ => s.push(ch),
        }
    }
    s
}

fn notes(out: &mut String, text: &str) {
    if !text.trim().is_empty() {
        out.push('\n');
        for line in text.lines() {
            writeln!(out, "> {}", inline(line)).unwrap();
        }
        out.push('\n');
    }
}

fn lock(locked: bool) -> &'static str {
    if locked { " · Locked" } else { "" }
}

/// Export the complete design in page order. Repeated names remain
/// distinguishable in the connection list by their local node number.
pub fn markdown(p: &Project) -> String {
    let mut out = format!("# {}\n", inline(&p.name));
    let pages: HashMap<_, _> = p
        .diagrams
        .iter()
        .enumerate()
        .map(|(i, d)| (d.id, format!("{}. {}", i + 1, inline(&d.name))))
        .collect();
    for (index, d) in p.diagrams.iter().enumerate() {
        let role = if index == 0 { "Master" } else { "Detail" };
        writeln!(
            out,
            "\n## {}\n\n{role} diagram{}",
            pages[&d.id],
            lock(d.locked)
        )
        .unwrap();
        let mut names = HashMap::new();
        for (i, n) in d.nodes.iter().enumerate() {
            let name = format!("{}. {}", i + 1, inline(&n.label));
            writeln!(out, "\n### {name}\n\n{}{}", n.kind.name(), lock(n.locked)).unwrap();
            names.insert(n.id, name);
            if n.kind == Kind::Table {
                for field in n.stack.lines() {
                    writeln!(out, "- {}", inline(field)).unwrap();
                }
            } else if !n.stack.trim().is_empty() {
                writeln!(out, "\n**Technology** {}", inline(&n.stack)).unwrap();
            }
            if let Some(detail) = n.detail.and_then(|id| pages.get(&id)) {
                writeln!(out, "\n**Detail diagram** {detail}").unwrap();
            }
            notes(&mut out, &n.note);
        }
        if !d.links.is_empty() {
            out.push_str("\n### Connections\n");
        }
        for link in &d.links {
            let (Some(from), Some(to)) = (names.get(&link.from), names.get(&link.to)) else {
                continue;
            };
            let arrow = match link.arrows {
                Arrows::Both => "↔",
                Arrows::None => "—",
                Arrows::Forward => "→",
            };
            let label = if link.label.is_empty() {
                String::new()
            } else {
                format!(" · {}", inline(&link.label))
            };
            let meaning = if let Some([left, right]) = link.cardinality {
                format!(
                    " · Relationship `{}` to `{}`",
                    left.symbol(),
                    right.symbol()
                )
            } else if link.kind != LinkKind::Bridge {
                format!(" · {}", link.kind.name())
            } else {
                String::new()
            };
            writeln!(
                out,
                "\n- **{from} {arrow} {to}**{}{meaning}{label}",
                lock(link.locked),
            )
            .unwrap();
            notes(&mut out, &link.note);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Diagram, Kind, Link, Node};

    #[test]
    fn table_fields_and_endpoint_counts_appear_in_the_brief() {
        let mut p = Project::new("Inventory");
        let mut table = Node::new(Kind::Table, 0., 0.);
        table.stack = "PK  id\nFK  parent_id".into();
        let mut edge = Link::new(table.id, table.id);
        edge.set_kind(LinkKind::Relationship);
        p.diagrams[0].nodes.push(table);
        p.diagrams[0].links.push(edge);
        let doc = markdown(&p);
        assert!(doc.contains("- PK  id\n- FK  parent\\_id"));
        assert!(doc.contains("Relationship `1` to `0..*`"));
    }

    #[test]
    fn includes_notes_scope_and_direction_without_embedding_active_content() {
        let mut p = Project::new("[Open](javascript:alert(1))");
        let detail = Diagram::new("Checkout");
        let mut web = Node::new(Kind::App, 0., 0.);
        web.label = "Shop".into();
        web.note = "First\n<script>alert(1)</script>".into();
        web.detail = Some(detail.id);
        let mut db = Node::new(Kind::Database, 300., 0.);
        db.stack = "PostgreSQL".into();
        let mut link = Link::new(web.id, db.id);
        link.note = "Token only".into();
        link.locked = true;
        link.arrows = Arrows::Both;
        p.diagrams[0].nodes = vec![web, db];
        p.diagrams[0].links.push(link);
        p.diagrams.push(detail);
        let doc = markdown(&p);
        assert!(!doc.contains("<script>"));
        assert!(doc.contains(r"\[Open\]("));
        assert!(doc.contains("> First\n> &lt;script&gt;"));
        assert!(doc.contains("**Detail diagram** 2. Checkout"));
        assert!(doc.contains("1. Shop ↔ 2. Database** · Locked"));
        assert!(doc.contains("**Technology** PostgreSQL"));
        assert!(doc.contains("> Token only"));
    }
}
