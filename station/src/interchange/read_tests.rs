use super::drawio;
use super::read::*;
use crate::{Arrows, Diagram, Kind, Library, Link, Node, Port, Project, Route};
use base64::{Engine, engine::general_purpose::STANDARD};

#[test]
fn table_rows_in_drawio_are_editable_and_independent_of_the_title() {
    let mut p = Project::new("Ledger");
    let mut table = Node::new(Kind::Table, 0., 0.);
    table.label = "account\nledger".into();
    table.stack = "PK  id\namount".into();
    p.diagrams[0].nodes.push(table);
    let xml = drawio(&p);
    let label = r#"label="account&#10;ledger&#10;PK  id&#10;amount""#;
    assert!(xml.contains(label));
    let changed = from_drawio(&xml.replace(label, &label.replace("amount", "balance"))).unwrap();
    let table = &changed.diagrams[0].nodes[0];
    assert_eq!(table.label, "account\nledger");
    assert_eq!(table.stack, "PK  id\nbalance");
}

#[test]
fn all_kinds_notes_and_cross_page_links_survive_editable_round_trip() {
    let mut project = Project::new("Labs <A> & \"B\"");
    let other = Diagram::new("Storage");
    let page = &mut project.diagrams[0];
    page.locked = true;
    for (i, kind) in Kind::ALL.into_iter().enumerate() {
        let mut n = Node::new(kind, i as f32 * 159.21, -0.2);
        n.label = format!("{}\t<alpha> & ☼", kind.name());
        n.note = "line 1\r\nline 2".into();
        n.stack = "C++ & Rust".into();
        n.detail = Some(other.id);
        n.w = 131.735;
        n.color = (i % 7) as u8;
        n.locked = i % 2 == 0;
        if let Some(from) = page.nodes.last() {
            let mut edge = Link::new(from.id, n.id);
            edge.from_port = Port::ALL.get(i % 5).copied();
            edge.to_port = Port::ALL.get((i + 1) % 5).copied();
            edge.label = "SELECT <all>".into();
            edge.note = "Items\nOnly".into();
            edge.arrows = [Arrows::Forward, Arrows::Both, Arrows::None][i % 3];
            edge.route = [Route::Direct, Route::Orthogonal, Route::Curve][i % 3];
            edge.bend = Some([100., -25.]);
            edge.locked = i % 2 == 1;
            edge.color = n.color;
            page.links.push(edge);
        }
        page.nodes.push(n);
    }
    project.diagrams.push(other);
    let mut copy = from_drawio(&drawio(&project)).unwrap();
    assert_eq!(copy, project);
    fresh_ids(&mut copy);
    Library {
        revision: 0,
        projects: vec![project, copy],
    }
    .validate()
    .unwrap();
}

#[test]
fn only_side_midpoints_pin_connections() {
    let model = r#"<mxGraphModel><root>
        <mxCell id="a" vertex="1"/><mxCell id="b" vertex="1"/>
        <mxCell id="e" edge="1" source="a" target="b" style="exitX=0.0;exitY=.50;entryX=0.5;entryY=1;"/>
        <mxCell id="f" edge="1" source="a" target="b" style="exitX=1;exitY=0;entryX=0;entryY=.25;"/>
        <mxCell id="g" edge="1" source="a" target="b" style="exitY=0.5;entryX;entryY=0.5;"/>
        <mxCell id="h" edge="1" source="a" target="b" style="exitX=NaN;exitY=0.5;entryX=.5;entryY=invalid;"/>
    </root></mxGraphModel>"#;
    let p = from_drawio(model).unwrap();
    let edges = &p.diagrams[0].links;
    assert_eq!(edges[0].from_port, Some(Port::Left));
    assert_eq!(edges[0].to_port, Some(Port::Bottom));
    for edge in &edges[1..] {
        assert_eq!((edge.from_port, edge.to_port), (None, None));
    }
    assert_eq!(edges[1].trace.start, Some([1., 0.]));
    assert_eq!(edges[1].trace.end, Some([0., 0.25]));
    assert!(edges[2].trace.is_empty() && edges[3].trace.is_empty());
    let xml = drawio(&p);
    assert!(xml.contains("exitX=0;exitY=0.5;entryX=0.5;entryY=1;"));
    for key in ["exitX=", "exitY=", "entryX=", "entryY="] {
        assert_eq!(xml.matches(key).count(), 2);
    }
}

#[test]
fn reads_compressed_rich_text_groups_child_labels_and_points() {
    let model = r#"<mxGraphModel><root>
      <mxCell id="0"/><mxCell id="1" parent="0"/>
      <mxCell id="edge" edge="1" source="a" target="b" parent="group"
              style="startArrow=classic;endArrow=none;edgeStyle=elbowEdgeStyle;exitX=1;exitY=.5;entryX=.5;entryY=0;">
        <mxGeometry relative="1"><Array as="points"><mxPoint x="35" y="19"/></Array></mxGeometry>
      </mxCell>
      <mxCell id="label" parent="edge" vertex="1" value="read"/>
      <mxCell id="group" style="group;" parent="1" vertex="1"><mxGeometry x="70" y="30" width="400" height="100"/></mxCell>
      <object id="a" tooltip="Its note" label="&lt;b&gt;A &amp;amp; B&lt;/b&gt;&lt;br&gt;語" link="data:page/id,p2">
         <mxCell vertex="1" parent="group" style="ellipse;html=1;"><mxGeometry x="0.5" y="0.25" width="60" height="40" relative="1"><mxPoint x="5" y="4" as="offset"/></mxGeometry></mxCell>
      </object>
      <mxCell id="b" vertex="1" parent="group" style="shape=cylinder3;"/>
    </root></mxGraphModel>"#;
    let encoded = percent_encoding::utf8_percent_encode(model, percent_encoding::NON_ALPHANUMERIC)
        .to_string();
    let compressed = STANDARD.encode(miniz_oxide::deflate::compress_to_vec(encoded.as_bytes(), 5));
    let s = format!(
        r#"<mxfile><diagram id="p1" name="Master">{compressed}</diagram>
    <diagram id="p2"><mxGraphModel><root><mxCell id="0"/></root></mxGraphModel></diagram></mxfile>"#
    );
    let p = from_drawio(&s).unwrap();
    let d = &p.diagrams[0];
    assert_eq!(d.nodes.len(), 3);
    let a = &d.nodes[1];
    assert_eq!((a.kind, a.x, a.y), (Kind::App, 305., 79.));
    assert_eq!(a.label, "A & B\n語");
    assert_eq!(a.note, "Its note");
    assert_eq!(a.detail, Some(p.diagrams[1].id));
    let edge = &d.links[0];
    assert_eq!(edge.label, "read");
    assert_eq!(edge.route, Route::Orthogonal);
    assert_eq!(edge.bend, Some([105., 49.]));
    assert_eq!(edge.to, a.id);
    assert_eq!(d.node(edge.from).unwrap().kind, Kind::Database);
    assert_eq!(edge.from_port, Some(Port::Top));
    assert_eq!(edge.to_port, Some(Port::Right));
}

#[test]
fn bare_models_can_preserve_both_free_endpoints() {
    let doc = r#"<mxGraphModel><root><mxCell id="line" edge="1" style="exitX=0;exitY=0.5;entryX=1;entryY=0.5;">
      <mxGeometry relative="1"><mxPoint x="1" y="2" as="sourcePoint"/><mxPoint x="6" y="8" as="targetPoint"/></mxGeometry>
    </mxCell></root></mxGraphModel>"#;
    let d = from_drawio(doc).unwrap().diagrams.remove(0);
    assert_eq!((d.nodes.len(), d.links.len()), (2, 1));
    assert_eq!((d.nodes[0].x, d.nodes[1].y), (1., 8.));
    assert_eq!((d.links[0].from_port, d.links[0].to_port), (None, None));
}

#[test]
fn long_foreign_annotations_keep_the_original_text_and_the_note() {
    let full = "語".repeat(190);
    let input = format!(
        r#"<mxGraphModel><root>
       <object id="x" label="{full}" note="original"><mxCell vertex="1"/></object>
    </root></mxGraphModel>"#
    );
    let design = from_drawio(&input).unwrap();
    let n = &design.diagrams[0].nodes[0];
    assert!(n.label.len() <= 512 && n.label.ends_with('…'));
    assert_eq!(n.note, format!("{full}\n\noriginal"));
    assert_eq!(design, from_drawio(&drawio(&design)).unwrap());
}

#[test]
fn maps_shape_libraries_and_drawio_swatches() {
    let source = r#"<mxGraphModel><root>
        <mxCell id="db" vertex="1" style="shape=mxgraph.aws4.resourceIcon;resIcon=mxgraph.aws4.rds;fillColor=#D5E8D4;"/>
        <mxCell id="gate" vertex="1" style="shape=mxgraph.flowchart.decision;fillColor=#fff2cc;"/>
        <mxCell id="web" vertex="1" style="whiteSpace=wrap;ellipse;html=1;"/>
        <mxCell id="edge" edge="1" source="db" target="gate" style="strokeColor=#b85450;"/>
    </root></mxGraphModel>"#;
    let d = from_drawio(source).unwrap().diagrams.remove(0);
    assert_eq!((d.nodes[0].kind, d.nodes[0].color), (Kind::Database, 2));
    assert_eq!((d.nodes[1].kind, d.nodes[1].color), (Kind::Decision, 3));
    assert_eq!(d.nodes[2].kind, Kind::App);
    assert_eq!(d.links[0].color, 4);
}

#[test]
fn copied_pages_reuse_local_ids_but_never_cross_wire_edges() {
    let mut project = crate::examples::checklist();
    let mut copy = project.diagrams[0].clone();
    copy.id = crate::Id::now_v7();
    project.diagrams.push(copy);
    let imported = from_drawio(&drawio(&project)).unwrap();
    assert_eq!(imported.diagrams[0], project.diagrams[0]);
    let second = &imported.diagrams[1];
    assert_ne!(second.nodes[0].id, project.diagrams[0].nodes[0].id);
    assert_ne!(second.links[0].id, project.diagrams[0].links[0].id);
    assert_eq!(second.links[0].from, second.nodes[0].id);
    assert_eq!(second.links[0].to, second.nodes[1].id);
}

#[test]
fn self_link_stays_a_single_editable_connection() {
    let input = r#"<mxGraphModel><root>
       <mxCell id="x" vertex="1"/>
       <mxCell id="loop" edge="1" source="x" target="x" value="retry" style="exitX=.5;exitY=0;entryX=.5;entryY=1;"/>
    </root></mxGraphModel>"#;
    let p = from_drawio(input).unwrap();
    let d = &p.diagrams[0];
    assert_eq!((d.nodes.len(), d.links.len()), (1, 1));
    let e = &d.links[0];
    assert_eq!(e.from, e.to);
    assert_eq!(e.from_port, Some(Port::Top));
    assert_eq!(e.to_port, Some(Port::Bottom));
    assert_eq!(e.label, "retry");
    assert_eq!(e.arrows, Arrows::Forward);
    assert!(crate::geometry::path(d, e).len() >= 4);
    assert_eq!(p, from_drawio(&drawio(&p)).unwrap());
}

#[test]
fn reads_only_editable_model_from_an_svg_wrapper() {
    let project = Project::new("Diagram & details");
    let xml = super::xml(&drawio(&project));
    let input = format!(
        r#"<!DOCTYPE svg PUBLIC "-//W3C//DTD SVG 1.1//EN" "http://www.w3.org/Graphics/SVG/1.1/DTD/svg11.dtd">
        <svg xmlns="http://www.w3.org/2000/svg" content="{xml}"><text>Ignored</text></svg>"#
    );
    assert_eq!(from_drawio(&input).unwrap(), project);
    assert!(from_drawio("<svg/>").is_err());
    assert!(from_drawio(r#"<svg content="&lt;svg/&gt;"/>"#).is_err());
}

#[test]
fn rejects_external_entities_broken_graphs_and_cycles() {
    for input in [
        r#"<!DOCTYPE mxGraphModel [<!ENTITY x SYSTEM "bad">]><mxGraphModel><root>&x;</root></mxGraphModel>"#,
        r#"<mxGraphModel><root><mxCell id="a" vertex="1" parent="a"/></root></mxGraphModel>"#,
        r#"<mxGraphModel><root><mxCell id="x" vertex="1"><mxGeometry y="NaN"/></mxCell></root></mxGraphModel>"#,
        r#"<mxGraphModel><root><mxCell id="x" edge="1"/></root></mxGraphModel>"#,
        r#"<mxGraphModel><root><mxCell id="x"/><mxCell id="x"/></root></mxGraphModel>"#,
        "<mxfile><diagram>bad!</diagram></mxfile>",
    ] {
        assert!(from_drawio(input).is_err(), "{input}")
    }
}

#[test]
fn reads_and_reexports_crow_feet_signals_waypoints_and_label_offsets() {
    use crate::{Cardinality, LinkKind};
    let xml = r#"<mxGraphModel><root>
        <mxCell id="a" vertex="1"/><mxCell id="b" vertex="1"/>
        <mxCell id="e" edge="1" source="a" target="b"
          style="startArrow=ERzeroToOne;endArrow=ERoneToMany;exitX=1;exitY=.5;exitPerimeter=0;entryX=0;entryY=.3;">
          <mxGeometry relative="1"><mxPoint x="4" y="-12" as="offset"/>
          <Array as="points"><mxPoint x="170" y="42"/><mxPoint x="170" y="88"/></Array></mxGeometry>
        </mxCell>
        <mxCell id="f" edge="1" source="a" target="b" style="dashed=1;endArrow=open;"/>
        <mxCell id="g" edge="1" source="a" target="b" style="dashed=1;endArrow=none;"/>
    </root></mxGraphModel>"#;
    let p = from_drawio(xml).unwrap();
    let edges = &p.diagrams[0].links;
    let e = &edges[0];
    assert_eq!(e.kind, LinkKind::Relationship);
    assert_eq!(
        e.cardinality,
        Some([Cardinality::Optional, Cardinality::OneOrMore])
    );
    assert_eq!(e.arrows, Arrows::None);
    assert_eq!(e.trace.start, Some([1., 0.5]));
    assert_eq!(e.trace.end, Some([0., 0.3]));
    assert_eq!(e.trace.via, [[170., 42.], [170., 88.]]);
    assert_eq!(e.trace.label, Some([4., -12.]));
    assert_eq!(edges[1].kind, LinkKind::Signal);
    assert_eq!(edges[2].kind, LinkKind::Reference);
    assert_eq!(p, from_drawio(&drawio(&p)).unwrap());
}

const HEADER: &str = r#"<mxCell id="section" vertex="1"/><mxCell id="rule" vertex="1"/>
    <mxCell id="page-title" vertex="1"/><mxCell id="page-type" vertex="1" style="text;" value="Sequence"/>"#;

#[test]
fn participant_stems_hold_messages_replies_and_local_calls() {
    use crate::{LinkKind, geometry::path};
    let input = format!(
        r##"<mxGraphModel><root>{HEADER}
        <mxCell id="stem" edge="1" style="dashed=1;endArrow=none;"><mxGeometry>
          <mxPoint x="50" y="68" as="sourcePoint"/><mxPoint x="50" y="400" as="targetPoint"/>
        </mxGeometry></mxCell>
        <mxCell id="actor" vertex="1" value="UI"><mxGeometry width="100" height="68"/></mxCell>
        <mxCell id="phase" vertex="1" style="fillColor=#eaf0f7;" value="Commit"/>
        <mxCell id="m" edge="1" value="save"><mxGeometry>
          <mxPoint x="50" y="100" as="sourcePoint"/><mxPoint x="50" y="125" as="targetPoint"/>
          <Array as="points"><mxPoint x="100" y="100"/><mxPoint x="100" y="125"/></Array>
        </mxGeometry></mxCell>
        <mxCell id="r" edge="1" value="ok" style="dashed=1;"><mxGeometry>
          <mxPoint x="50" y="200" as="sourcePoint"/><mxPoint x="50" y="220" as="targetPoint"/>
        </mxGeometry></mxCell>
    </root></mxGraphModel>"##
    );
    let p = from_drawio(&input).unwrap();
    let d = &p.diagrams[0];
    assert_eq!(d.nodes.len(), 2);
    assert_eq!(d.nodes[0].kind, Kind::Lifeline);
    assert_eq!(d.nodes[1].kind, Kind::Phase);
    assert_eq!(d.links.len(), 2);
    assert_eq!(d.links[0].kind, LinkKind::Message);
    assert_eq!(d.links[1].kind, LinkKind::Reply);
    assert_eq!(
        path(d, &d.links[0]),
        [[50., 100.], [100., 100.], [100., 125.], [50., 125.]]
    );
    assert_eq!(from_drawio(&drawio(&p)).unwrap(), p);
}

#[test]
fn html_columns_notes_and_subtitles_are_separately_editable() {
    let input = format!(
        r##"<mxGraphModel><root>{HEADER}
        <mxCell id="a" vertex="1" style="html=1;overflow=fill;" value="&lt;div style=&quot;background-color:#163b57&quot;&gt;books&lt;/div&gt;&lt;div&gt;&lt;b&gt;PK&lt;/b&gt;id&lt;/div&gt;&lt;div&gt;&lt;b&gt;&lt;/b&gt;title&lt;/div&gt;"/>
        <mxCell id="b" vertex="1" style="html=1;fillColor=#eaf3ff;" value="&lt;b&gt;App&lt;/b&gt;&lt;div&gt;Mobile&lt;/div&gt;"/>
        <mxCell id="c" vertex="1" style="html=1;shape=note;fillColor=#fff8df;" value="&lt;div&gt;Follow up&lt;/div&gt;"/>
    </root></mxGraphModel>"##
    );
    let p = from_drawio(&input).unwrap();
    let nodes = &p.diagrams[0].nodes;
    assert_eq!(nodes.len(), 3);
    assert_eq!(nodes[0].kind, Kind::Table);
    assert_eq!(nodes[0].label, "books");
    assert_eq!(nodes[0].stack, "PK  id\ntitle");
    assert_eq!(nodes[1].label, "App");
    assert_eq!(nodes[1].stack, "Mobile");
    assert_eq!(nodes[2].note, "Follow up");
}
