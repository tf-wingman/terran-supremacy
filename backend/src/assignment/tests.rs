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
fn plans_receive_table_fields_and_multiplicity_at_the_correct_end() {
    let mut run = sample();
    let d = &mut run.brief.diagram;
    d.nodes[0].kind = Kind::Table;
    d.nodes[0].stack = "PK  id\nFK  owner_id".into();
    d.links[0].set_kind(station::LinkKind::Relationship);
    let data = context::payload(&run, &[]).unwrap();
    assert_eq!(data["nodes"][0]["fields"][1], "FK  owner_id");
    assert!(data["nodes"][0].get("stack").is_none());
    let link = &data["connections"][0];
    assert_eq!(link["kind"], "Relationship");
    assert_eq!(link["from"]["cardinality"], "1");
    assert_eq!(link["to"]["cardinality"], "0..*");
    assert_eq!(link["to"]["outside_scope"], true);
}

#[test]
fn planned_messages_follow_row_order_and_their_in_scope_phases() {
    let mut run = sample();
    run.brief.selection.clear();
    let d = &mut run.brief.diagram;
    d.locked = true;
    let mut actor = Node::new(Kind::Lifeline, 0., 0.);
    actor.h = 500.;
    let mut caption = Node::new(Kind::Phase, 0., 0.);
    caption.label = "Recovery".into();
    let mut reply = Link::new(actor.id, actor.id);
    reply.set_kind(station::LinkKind::Reply);
    reply.trace.start = Some([0.5, 0.8]);
    let mut call = Link::new(actor.id, actor.id);
    call.set_kind(station::LinkKind::Message);
    call.trace.start = Some([0.5, 0.3]);
    d.nodes = vec![actor, caption];
    d.links = vec![reply, call];
    let data = context::payload(&run, &[]).unwrap();
    let links = &data["connections"];
    assert_eq!(links[0]["step"], 2);
    assert_eq!(links[0]["phase"], "Recovery");
    assert_eq!(links[1]["step"], 1);
    assert!(links[1].get("phase").is_none());
    assert!(links[0].get("trace").is_none());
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
    run.brief.diagram.links[0].id = run.brief.diagram.nodes[0].id;
    assert!(context::payload(&run, &[]).is_err());
    run = sample();
    run.brief.context.clear();
    assert!(context::payload(&run, &[]).is_err());
}

#[test]
fn whole_page_lock_covers_free_notes_and_nodes_without_individual_locks() {
    let mut run = sample();
    run.brief.selection.clear();
    run.brief.context.clear();
    let d = &mut run.brief.diagram;
    d.locked = true;
    d.links.clear();
    d.nodes[0].locked = false;
    let mut note = Node::new(Kind::Note, 50., 50.);
    note.note = "Retry on timeout".into();
    d.nodes.push(note);
    let data = context::payload(&run, &[]).unwrap();
    assert_eq!(data["scope"], "whole diagram");
    assert_eq!(data["nodes"][1]["note"], "Retry on timeout");
}

fn documents() -> Documents {
    Documents {
        scope: "Invoice dispatch only".into(),
        specification: "Send a single invoice per order.".into(),
        plan: "1. Update the sender.\n2. Add a retry test.".into(),
        directives: "Reuse the order ID on each attempt.".into(),
        checks: "Retry the same order twice. Expect one invoice.".into(),
    }
}

#[test]
fn proposal_requires_five_reviewable_sections() {
    let mut value = serde_json::to_value(documents()).unwrap();
    let schema = plan_schema();
    let required = schema["required"].as_array().unwrap();
    assert_eq!(schema["additionalProperties"], false);
    assert_eq!(required.len(), 5);
    for key in required {
        let field = key.as_str().unwrap();
        assert_eq!(schema["properties"][field]["type"], "string");
        assert!(value[field].is_string());
    }
    assert_eq!(proposal(value.clone()).unwrap(), documents());
    value["specification"] = json!(" ");
    assert!(proposal(value.clone()).is_err());
    value["specification"] = json!("a".repeat(32769));
    assert!(proposal(value).is_err());
    let mut value = serde_json::to_value(documents()).unwrap();
    value["files"] = json!([]);
    assert!(proposal(value).is_err());
}

#[tokio::test]
async fn never_replace_a_reviewed_or_approved_plan() {
    let mut run = sample();
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    run.phase = Phase::Review;
    assert!(plan(&run, &[], tx.clone()).await.is_err());
    run.phase = Phase::Planning;
    run.documents = Some(documents());
    assert!(plan(&run, &[], tx.clone()).await.is_err());
    run.documents = None;
    run.approved_at = Some("2026-12-26T20:00:00Z".into());
    assert!(plan(&run, &[], tx).await.is_err());
    assert_eq!(rx.recv().await, None);
}

#[tokio::test]
async fn implementation_requires_current_approval_documents_and_locks() {
    let mut run = sample();
    run.approved_at = Some("2026-12-26T20:00:00Z".into());
    run.documents = Some(documents());
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    for phase in [
        Phase::Planning,
        Phase::Review,
        Phase::Complete,
        Phase::Failed,
        Phase::Cancelled,
    ] {
        run.phase = phase;
        assert!(implement(&run, &[], tx.clone()).await.is_err());
    }
    run.phase = Phase::Building;
    for approval in [None, Some("  ".into())] {
        run.approved_at = approval;
        assert!(implement(&run, &[], tx.clone()).await.is_err());
    }
    run.approved_at = Some("2026-12-26T20:00:00Z".into());
    run.documents = None;
    assert!(implement(&run, &[], tx.clone()).await.is_err());
    let mut invalid = documents();
    invalid.checks.clear();
    run.documents = Some(invalid);
    assert!(implement(&run, &[], tx.clone()).await.is_err());
    run.documents = Some(documents());
    run.brief.diagram.links[0].locked = false;
    assert!(implement(&run, &[], tx).await.is_err());
    assert_eq!(rx.recv().await, None);
}

#[test]
fn approved_turn_contains_exact_documents_and_baseline() {
    let mut run = sample();
    run.phase = Phase::Building;
    run.approved_at = Some("2026-12-26T20:00:00Z".into());
    run.documents = Some(documents());
    let code = vec![(
        "main.rs".into(),
        "fn main() { println!(\"ready\"); }".into(),
    )];
    let prompt = build_prompt(&run, &code).unwrap();
    let data = prompt.split_once("\nAssignment data\n").unwrap().1;
    let payload: Value = serde_json::from_str(data).unwrap();
    assert_eq!(payload["approved_documents"], json!(documents()));
    assert_eq!(payload["operator_direction"], run.instruction);
    assert_eq!(payload["baseline"]["release"], json!(run.baseline));
    assert_eq!(payload["baseline"]["files"][0]["content"], code[0].1);
}
