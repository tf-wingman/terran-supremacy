use super::*;
use station::{
    Arrows, Id, Kind, Library, Link, Node, Project, Provider,
    fleet::{Brief, Phase, Run},
};

fn sample() -> Run {
    let mut project = Project::new("Dispatch");
    let d = &mut project.diagrams[0];
    d.name = "Outbound".into();
    let diagram = d.id;
    let mut app = Node::new(Kind::Server, 4831., 3926.);
    app.label = "Courier".into();
    app.note = "Retry once.\nUse an idempotency key.".into();
    app.stack = "Rust".into();
    let mut external = Node::new(Kind::External, 5310., 3926.);
    external.label = "Billing".into();
    external.note = "Outside the approved scope".into();
    let mut link = Link::new(app.id, external.id);
    link.label = "POST /invoices".into();
    link.note = "Send the order ID".into();
    link.arrows = Arrows::Both;
    let selection = [app.id, link.id];
    d.nodes = vec![app, external];
    d.links.push(link);
    d.set_lock(&selection, true);
    let library = Library {
        projects: vec![project],
        revision: 9,
    };
    Run {
        id: Id::now_v7(),
        provider: Provider::Codex,
        phase: Phase::Planning,
        brief: Brief::capture(&library, diagram, &selection).unwrap(),
        instruction: "Use \"invoice\" as the name.\nKeep it small.".into(),
        documents: None,
        progress: String::new(),
        files: vec![],
        baseline: Some(Id::now_v7()),
        approved_at: None,
        created_at: "2026-12-26T20:00:00Z".into(),
        directory: None,
        preview: None,
    }
}

#[test]
fn snapshot_preserves_semantics_without_leaking_unlocked_notes_or_artwork() {
    let run = sample();
    let code = vec![("src/main.rs".to_owned(), "fn main() {}".to_owned())];
    let data = context::payload(&run, &code).unwrap();
    assert_eq!(data["project"], "Dispatch");
    assert_eq!(data["diagram"], "Outbound");
    assert_eq!(data["scope"], "locked selection");
    assert_eq!(data["operator_direction"], run.instruction);
    assert_eq!(data["nodes"][0]["label"], "Courier");
    assert_eq!(data["nodes"][0]["stack"], "Rust");
    assert_eq!(
        data["nodes"][0]["note"],
        "Retry once.\nUse an idempotency key."
    );
    let link = &data["connections"][0];
    assert_eq!(link["label"], "POST /invoices");
    assert_eq!(link["note"], "Send the order ID");
    assert_eq!(link["direction"], "bidirectional");
    assert_eq!(link["from"]["outside_scope"], false);
    assert_eq!(link["to"]["label"], "Billing");
    assert_eq!(link["to"]["outside_scope"], true);
    assert_eq!(data["baseline"]["files"][0]["content"], code[0].1);
    assert!(!data.to_string().contains("Outside the approved scope"));
    for key in ["x", "y", "w", "h", "locked", "color"] {
        assert!(data["nodes"][0].get(key).is_none())
    }
    for key in ["route", "bend", "color"] {
        assert!(link.get(key).is_none())
    }
}

#[test]
fn reject_inconsistent_snapshots_before_sending_work() {
    let mut run = sample();
    run.brief.diagram.nodes[0].locked = false;
    assert!(context::payload(&run, &[]).is_err());
    run = sample();
    run.brief.selection.clear();
    assert!(context::payload(&run, &[]).is_err());
    run = sample();
    run.brief.selection.pop();
    assert!(context::payload(&run, &[]).is_err());
    run = sample();
    run.brief.context.clear();
    assert!(context::payload(&run, &[]).is_err());
}
