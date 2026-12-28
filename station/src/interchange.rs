//! Portable system diagrams. Presentation metadata never replaces native
//! geometry, labels, page links or connector endpoints in the editable file.
//! File format reference: https://www.drawio.com/docs/reference/file-format/
mod docs;
mod vector;
pub use vector::svg;
mod read;
#[cfg(test)]
mod read_tests;
pub use docs::markdown;
pub use read::{fresh_ids, from_drawio};

use crate::{Arrows, Cardinality, Kind, Link, Port, Project, Route};
use std::fmt::Write;

// Dark ink and related light fills keep printouts legible on white paper.
const PALETTE: [(&str, &str); 7] = [
    ("#30567C", "#EDF5FF"),
    ("#067686", "#D9F8FC"),
    ("#16683D", "#DAF9E9"),
    ("#8A5500", "#FFF1D3"),
    ("#A52C44", "#FFE7ED"),
    ("#6544A3", "#F0E9FF"),
    ("#455364", "#E8ECF2"),
];

fn colors(color: u8) -> (&'static str, &'static str) {
    PALETTE.get(color as usize).copied().unwrap_or(PALETTE[0])
}

fn xml(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        // Character references prevent XML attribute whitespace normalization.
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\n' => out.push_str("&#10;"),
            '\r' => out.push_str("&#13;"),
            '\t' => out.push_str("&#9;"),
            '\0'..='\x1f' | '\u{fffe}' | '\u{ffff}' => out.push('\u{fffd}'),
            _ => out.push(ch),
        }
    }
    out
}

fn shape(kind: Kind) -> &'static str {
    match kind {
        Kind::User => "shape=umlActor;verticalLabelPosition=bottom;verticalAlign=top;",
        Kind::App | Kind::Ellipse => "ellipse;",
        Kind::Server | Kind::Rectangle => "rounded=0;",
        Kind::Database => "shape=cylinder3;boundedLbl=1;backgroundOutline=1;size=12;",
        Kind::Cloud => "ellipse;shape=cloud;perimeter=ellipsePerimeter;",
        Kind::External => "shape=hexagon;perimeter=hexagonPerimeter;",
        Kind::Queue => "shape=parallelogram;perimeter=parallelogramPerimeter;",
        Kind::Cache => "shape=cylinder;size=12;",
        Kind::Worker | Kind::Process => "shape=process;",
        Kind::Model | Kind::Gateway => "shape=hexagon;perimeter=hexagonPerimeter;",
        Kind::Wallet | Kind::Bucket => "shape=cylinder3;size=12;",
        Kind::Success | Kind::Failure => "rounded=1;arcSize=72;",
        Kind::Table => "align=left;verticalAlign=top;spacing=8;",
        Kind::Frame => "align=left;verticalAlign=top;spacing=10;dashed=1;fillOpacity=10;",
        Kind::Phase => "align=left;spacingLeft=12;rounded=1;",
        Kind::Lifeline => "shape=umlLifeline;size=66;perimeter=lifelinePerimeter;",
        Kind::Decision => "rhombus;",
        Kind::Text => "text;strokeColor=none;fillColor=none;",
        Kind::Note => "shape=note;size=16;verticalAlign=top;align=left;spacing=8;",
    }
}

fn lock(locked: bool) -> &'static str {
    if locked { "locked=1;" } else { "" }
}

fn port_style(prefix: &str, port: Option<Port>, anchor: Option<[f32; 2]>) -> String {
    if let Some([x, y]) = anchor {
        return format!("{prefix}X={x};{prefix}Y={y};{prefix}Perimeter=0;");
    }
    let Some([x, y]) = port.map(Port::fraction) else {
        return String::new();
    };
    format!("{prefix}X={x};{prefix}Y={y};")
}

fn marker(arity: Cardinality) -> &'static str {
    match arity {
        Cardinality::One => "ERmandOne",
        Cardinality::Optional => "ERzeroToOne",
        Cardinality::Many => "ERzeroToMany",
        Cardinality::OneOrMore => "ERoneToMany",
    }
}

fn edge_style(e: &Link) -> String {
    let mut style = match e.route {
        Route::Direct => "edgeStyle=none;",
        Route::Curve => "curved=1;",
        Route::Orthogonal => "edgeStyle=orthogonalEdgeStyle;",
    }
    .to_owned();
    if let Some([a, b]) = e.cardinality {
        write!(
            style,
            "startArrow={};endArrow={};startFill=0;endFill=0;",
            marker(a),
            marker(b)
        )
        .unwrap();
    } else {
        let arrow = if e.kind.dashed() { "open" } else { "classic" };
        if e.arrows == Arrows::Both {
            write!(style, "startArrow={arrow};").unwrap();
        }
        write!(
            style,
            "endArrow={};",
            if e.arrows == Arrows::None {
                "none"
            } else {
                arrow
            }
        )
        .unwrap();
    }
    if e.kind.dashed() {
        style.push_str("dashed=1;");
    }
    if !e.trace.via.is_empty() {
        style.push_str("noEdgeStyle=1;");
    }
    style.push_str(&port_style("exit", e.from_port, e.trace.start));
    style.push_str(&port_style("entry", e.to_port, e.trace.end));
    style
}

fn edge_points(e: &Link) -> String {
    let mut geometry = String::new();
    if let Some([x, y]) = e.trace.label {
        write!(geometry, r#"<mxPoint x="{x}" y="{y}" as="offset"/>"#).unwrap();
    }
    if e.bend.is_some() || !e.trace.via.is_empty() {
        geometry.push_str(r#"<Array as="points">"#);
        for [x, y] in e.bend.iter().chain(&e.trace.via) {
            write!(geometry, r#"<mxPoint x="{x}" y="{y}"/>"#).unwrap();
        }
        geometry.push_str("</Array>");
    }
    geometry
}

/// Uncompressed, editable, multipage .drawio XML. Metadata belongs on a
/// UserObject so that a normal edit in draw.io retains software-specific data.
pub fn drawio(project: &Project) -> String {
    let mut out = String::from("<mxfile host=\"app.diagrams.net\" compressed=\"false\">\n");
    for page in &project.diagrams {
        writeln!(
            out,
            r#"  <diagram id="{}" name="{}">
    <mxGraphModel grid="1" gridSize="10" page="0">
      <root>
        <UserObject id="0" label="" tsProjectId="{}" tsProject="{}"><mxCell/></UserObject>
        <mxCell id="1" parent="0" style="{}"/>"#,
            page.id,
            xml(&page.name),
            project.id,
            xml(&project.name),
            lock(page.locked)
        )
        .unwrap();
        for n in &page.nodes {
            let (ink, fill) = colors(n.color);
            let x = f64::from(n.x) - f64::from(n.w) / 2.;
            let y = f64::from(n.y) - f64::from(n.h) / 2.;
            let detail = n
                .detail
                .map(|id| format!(r#" link="data:page/id,{id}""#))
                .unwrap_or_default();
            // Keep rows and captions visible in ordinary draw.io. The split
            // marker lets an edited label return to separate Terran fields.
            let body = if n.kind == Kind::Note {
                &n.note
            } else {
                &n.stack
            };
            let mut label = xml(&n.label);
            let mut split = String::new();
            if !body.is_empty() && (n.kind == Kind::Table || n.kind == Kind::Note || n.kind.ship())
            {
                let lines = n.label.matches('\n').count() + 1;
                split = format!(r#" tsTitleLines="{lines}""#);
                label.push_str("&#10;");
                label.push_str(&xml(body));
            }
            let tint = if n.kind == Kind::Text {
                String::new()
            } else {
                format!("strokeColor={ink};fillColor={fill};")
            };
            writeln!(
                out,
                r#"        <UserObject id="{}" label="{label}"{split} tsKind="{}" tsStack="{}" tsColor="{}" note="{}"{detail}>
          <mxCell vertex="1" parent="1" style="{}{}html=0;whiteSpace=wrap;{tint}fontColor=#172F48;">
            <mxGeometry x="{x}" y="{y}" width="{}" height="{}" as="geometry"/>
          </mxCell>
        </UserObject>"#,
                n.id, n.kind.name(), xml(&n.stack), n.color,
                xml(&n.note), shape(n.kind), lock(n.locked), n.w, n.h
            ).unwrap();
        }
        for e in &page.links {
            let style = edge_style(e);
            let points = edge_points(e);
            let kind = e.kind.name();
            writeln!(
                out,
                r#"        <UserObject id="{}" label="{}" tsLinkKind="{kind}" tsColor="{}" note="{}">
          <mxCell edge="1" parent="1" source="{}" target="{}" style="{style}{}html=0;strokeColor={};">
            <mxGeometry relative="1" as="geometry">{points}</mxGeometry>
          </mxCell>
        </UserObject>"#,
                e.id, xml(&e.label), e.color, xml(&e.note), e.from, e.to,
                lock(e.locked), colors(e.color).0
            ).unwrap();
        }
        out.push_str("      </root>\n    </mxGraphModel>\n  </diagram>\n");
    }
    out.push_str("</mxfile>\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Diagram, Link, Node};

    #[test]
    fn editable_pages_include_geometry_links_and_escaped_software_metadata() {
        let mut p = Project::new("Q&A");
        let detail = Diagram::new("API");
        let mut user = Node::new(Kind::User, -20., 75.);
        user.label = "Joe <\"A\">".into();
        let mut db = Node::new(Kind::Database, 125., 105.);
        db.note = "read\nonly".into();
        db.detail = Some(detail.id);
        let mut e = Link::new(user.id, db.id);
        e.bend = Some([0., 100.]);
        p.diagrams[0].nodes = vec![user, db];
        p.diagrams[0].links.push(e);
        p.diagrams.push(detail);
        let text = drawio(&p);
        assert_eq!(text.matches("<diagram ").count(), 2);
        assert!(text.contains("shape=cylinder3;"));
        assert!(text.contains(r#"label="Joe &lt;&quot;A&quot;&gt;""#));
        assert!(text.contains(r#"note="read&#10;only""#));
        assert!(text.contains(r#"x="-84" y="28""#));
        assert!(text.contains(&format!("link=\"data:page/id,{}\"", p.diagrams[1].id)));
        assert!(text.contains(r#"<mxPoint x="0" y="100"/>"#));
    }
}
