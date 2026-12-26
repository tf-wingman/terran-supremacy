use super::*;
use station::{Provider, examples, fleet::Brief};

fn waiting(book: &mut Book) -> Run {
    book.lock(true, true).unwrap();
    let brief = Brief::capture(&book.data, book.page().id, &[]).unwrap();
    Run {
        id: Id::now_v7(),
        provider: Provider::Codex,
        phase: Phase::Planning,
        brief,
        instruction: "Plan".into(),
        documents: None,
        progress: "Planning".into(),
        files: vec![],
        baseline: None,
        approved_at: None,
        created_at: String::new(),
        directory: None,
        preview: None,
    }
}

#[test]
fn stale_refresh_cannot_overwrite_an_action_and_finished_runs_release_scopes() {
    let mut net = Net::default();
    let mut b = Book::new(examples::library());
    let mut run = waiting(&mut b);
    let mut events = vec![];
    net.fleet.read = Some(Pending::ready(Ok(vec![])));
    net.fleet.submit(Pending::ready(Ok(run.clone())));
    assert!(net.fleet.read.is_none());
    net.fleet.next_read = 2.;
    net.poll_fleet(&mut b, false, &mut events);
    assert_eq!(events, [Event::Run(run.id)]);
    assert_eq!(b.protected, std::slice::from_ref(&run.brief));
    assert!(b.lock(true, false).is_err());

    run.phase = Phase::Cancelled;
    net.fleet.read = Some(Pending::ready(Ok(vec![run])));
    net.poll_fleet(&mut b, false, &mut events);
    assert!(matches!(events.last(), Some(Event::Notice(_))));
    assert!(b.protected.is_empty());
    b.lock(true, false).unwrap();
}

#[test]
fn late_approval_response_does_not_relock_a_cancelled_assignment() {
    let mut net = Net::default();
    let mut b = Book::new(examples::library());
    let mut run = waiting(&mut b);
    run.phase = Phase::Cancelled;
    net.fleet.submit(Pending::ready(Ok(run.clone())));
    run.phase = Phase::Building;
    net.fleet.submit(Pending::ready(Ok(run.clone())));
    net.fleet.next_read = 2.;
    let mut events = vec![];
    net.poll_fleet(&mut b, false, &mut events);
    assert_eq!(events, [Event::Run(run.id)]);
    assert_eq!(net.runs[0].phase, Phase::Cancelled);
    assert!(b.protected.is_empty());
}

#[test]
fn queue_waits_for_a_saved_revision_and_drops_on_reload_or_remote_replacement() {
    let mut net = Net::default();
    let mut b = Book::new(examples::library());
    let request = RequestPlan {
        revision: 0,
        diagram: b.page().id,
        selection: vec![],
        instruction: "Draft plan".into(),
        provider: Provider::OpenCode,
    };
    net.plan(request.clone());
    net.poll_fleet(&mut b, false, &mut vec![]);
    assert_eq!(net.fleet.plans.len(), 1);
    assert!(net.fleet.writes.is_empty());
    net.reload();
    assert!(net.fleet.plans.is_empty());

    net.plan(request);
    let mut events = vec![Event::Loaded];
    net.poll_fleet(&mut b, false, &mut events);
    assert!(matches!(events.last(), Some(Event::Error(_))));
    assert!(net.fleet.plans.is_empty() && net.fleet.writes.is_empty());
}

#[test]
fn model_requests_cannot_dispatch_approval_or_mutate_library() {
    let mut net = Net::default();
    for path in [
        "/api/approve",
        "/api/library",
        "/api/search/../approve",
        "https://example.invalid",
    ] {
        net.tool("call".into(), path, serde_json::Value::Null);
        assert!(matches!(net.events.pop(),Some(Event::Tool(id,Err(_))) if id=="call"));
    }
    assert!(net.tools.is_empty());
    assert!(net.fleet.writes.is_empty());
}
