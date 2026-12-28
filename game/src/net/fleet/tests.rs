use super::*;
use station::{Provider, examples};

fn request(book: &Book, selection: Vec<Id>) -> RequestPlan {
    RequestPlan {
        revision: book.data.revision,
        diagram: book.page().id,
        selection,
        instruction: "Draft plan".into(),
        provider: Provider::OpenCode,
    }
}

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
    net.fleet.submit(
        Pending::ready(Ok(run.clone())),
        Command::Plan(run.brief.clone()),
    );
    assert!(net.submitting());
    assert!(
        net.plan(&b, request(&b, vec![b.page().nodes[0].id]))
            .is_err()
    );
    assert!(net.fleet.read.is_none());
    net.fleet.next_read = 2.;
    net.poll_fleet(&mut b, false, &mut events);
    assert_eq!(events, [Event::Run(run.id)]);
    assert!(!net.submitting());
    assert!(net.plan(&b, request(&b, vec![])).is_err());
    assert_eq!(b.protected, std::slice::from_ref(&run.brief));
    assert!(b.lock(true, false).is_err());

    run.phase = Phase::Cancelled;
    net.fleet.read = Some(Pending::ready(Ok(vec![ListedRun { run, stale: false }])));
    net.poll_fleet(&mut b, false, &mut events);
    assert!(matches!(events.last(), Some(Event::Notice(_))));
    assert!(b.protected.is_empty());
    net.plan(&b, request(&b, vec![])).unwrap();
    b.lock(true, false).unwrap();
}

#[test]
fn a_refresh_keeps_pinned_releases_and_reports_only_new_phase_changes() {
    let mut net = Net::default();
    let mut b = Book::new(examples::library());
    let mut job = waiting(&mut b);
    net.runs.push(job.clone());
    for _ in 0..128 {
        let mut release = job.clone();
        release.id = Id::now_v7();
        release.brief.project_id = Id::now_v7();
        release.phase = Phase::Complete;
        net.runs.push(release);
    }
    job.phase = Phase::Review;
    let mut rows: Vec<_> = net.runs[1..]
        .iter()
        .rev()
        .cloned()
        .map(|run| ListedRun { run, stale: false })
        .collect();
    rows.push(ListedRun {
        run: job.clone(),
        stale: true,
    });
    net.fleet.read = Some(Pending::ready(Ok(rows)));
    let mut events = vec![];
    net.poll_fleet(&mut b, false, &mut events);
    assert_eq!(net.runs.len(), 129);
    assert_eq!(net.runs.last(), Some(&job));
    assert!(net.stale(job.id));
    assert_eq!(b.protected, [job.brief]);
    assert!(matches!(&events[..], [Event::Notice(_)]));
}

#[test]
fn review_status_comes_from_the_host_even_without_release_history() {
    let mut net = Net::default();
    let mut b = Book::new(examples::library());
    let mut run = waiting(&mut b);
    run.phase = Phase::Review;
    run.baseline = Some(Id::now_v7());
    let mut row = serde_json::json!(run);
    for stale in [false, true] {
        row["stale"] = stale.into();
        let entry = serde_json::from_value(row.clone()).unwrap();
        net.fleet.read = Some(Pending::ready(Ok(vec![entry])));
        net.poll_fleet(&mut b, false, &mut vec![]);
        assert_eq!(net.stale(run.id), stale);
        assert_eq!(net.runs, std::slice::from_ref(&run));
    }
    run.phase = Phase::Cancelled;
    net.fleet
        .submit(Pending::ready(Ok(run.clone())), Command::Update);
    net.fleet.next_read = 2.;
    net.poll_fleet(&mut b, false, &mut vec![]);
    assert!(!net.stale(run.id));
}

#[test]
fn a_replan_retires_the_previous_review_only_on_success() {
    let mut net = Net::default();
    let mut b = Book::new(examples::library());
    let next = waiting(&mut b);
    let mut old = next.clone();
    old.id = Id::now_v7();
    old.phase = Phase::Review;
    net.fleet.read = Some(Pending::ready(Ok(vec![ListedRun {
        run: old.clone(),
        stale: true,
    }])));
    net.poll_fleet(&mut b, false, &mut vec![]);
    let denied = super::super::wire::Fault::Rejected("Save first".into());
    net.fleet
        .submit(Pending::ready(Err(denied)), Command::Replan(old.id));
    net.fleet.next_read = 2.;
    let mut events = vec![];
    net.poll_fleet(&mut b, false, &mut events);
    assert_eq!(events, [Event::Error("Save first".into())]);
    assert!(net.stale(old.id));
    assert_eq!(net.runs, std::slice::from_ref(&old));
    assert_eq!(b.protected, std::slice::from_ref(&old.brief));

    net.fleet
        .submit(Pending::ready(Ok(next.clone())), Command::Replan(old.id));
    assert!(net.submitting() && net.stale(old.id));
    net.fleet.next_read = 2.;
    events.clear();
    net.poll_fleet(&mut b, false, &mut events);
    assert_eq!(events, [Event::Run(next.id)]);
    assert!(!net.submitting() && !net.stale(old.id));
    assert_eq!(net.runs[0], next);
    assert_eq!(net.runs[1].id, old.id);
    assert_eq!(net.runs[1].phase, Phase::Cancelled);
    assert_eq!(b.protected, [next.brief]);
}

#[test]
fn late_approval_response_does_not_relock_a_cancelled_assignment() {
    let mut net = Net::default();
    let mut b = Book::new(examples::library());
    let mut run = waiting(&mut b);
    run.phase = Phase::Cancelled;
    net.fleet
        .submit(Pending::ready(Ok(run.clone())), Command::Update);
    run.phase = Phase::Building;
    net.fleet
        .submit(Pending::ready(Ok(run.clone())), Command::Update);
    assert!(net.submitting());
    net.fleet.next_read = 2.;
    let mut events = vec![];
    net.poll_fleet(&mut b, false, &mut events);
    assert_eq!(events, [Event::Run(run.id)]);
    assert_eq!(net.runs[0].phase, Phase::Cancelled);
    assert!(!net.submitting());
    assert!(b.protected.is_empty());
}

#[test]
fn queue_waits_for_a_saved_revision_and_drops_on_reload_or_remote_replacement() {
    let mut net = Net::default();
    let mut b = Book::new(examples::library());
    let request = request(&b, vec![]);
    assert!(net.plan(&b, request.clone()).is_err());
    b.lock(true, true).unwrap();
    net.plan(&b, request.clone()).unwrap();
    net.poll_fleet(&mut b, false, &mut vec![]);
    assert_eq!(net.fleet.plans.len(), 1);
    assert!(net.submitting());
    assert!(net.fleet.writes.is_empty());
    net.reload();
    assert!(!net.submitting());

    net.plan(&b, request).unwrap();
    b.replace(examples::library());
    let mut events = vec![Event::Loaded];
    assert!(net.ready_plans(&b, &mut events).is_empty());
    assert!(matches!(events.last(), Some(Event::Error(_))));
    assert!(net.fleet.plans.is_empty() && net.fleet.writes.is_empty());
}

#[test]
fn rechecking_each_scope_drops_relocked_edits_but_keeps_other_plans() {
    let mut net = Net::default();
    let mut b = Book::new(examples::library());
    let left = b.page().nodes[0].id;
    let right = b.page().nodes[2].id;
    b.select(left, false);
    assert!(net.plan(&b, request(&b, vec![left])).is_err());
    b.lock(false, true).unwrap();
    net.plan(&b, request(&b, vec![left])).unwrap();
    b.select(right, false);
    b.lock(false, true).unwrap();
    assert!(net.plan(&b, request(&b, vec![left, right])).is_err());
    net.plan(&b, request(&b, vec![right])).unwrap();

    b.select(left, false);
    b.lock(false, false).unwrap();
    b.edit(|b| b.page_mut().nodes[0].note.push_str("Changed"))
        .unwrap();
    b.lock(false, true).unwrap();
    b.data.revision += 1;
    let mut events = vec![];
    let plans = net.ready_plans(&b, &mut events);
    assert!(matches!(&events[..], [Event::Error(message)] if message.contains("scope changed")));
    assert_eq!(plans.len(), 1);
    assert_eq!(plans[0].request.selection, [right]);
    assert_eq!(plans[0].request.revision, b.data.revision);
}

#[test]
fn a_concurrent_assignment_can_claim_the_scope_during_save() {
    let mut net = Net::default();
    let mut b = Book::new(examples::library());
    let run = waiting(&mut b);
    net.plan(&b, request(&b, vec![])).unwrap();
    net.runs.push(run);
    let mut events = vec![];
    assert!(net.ready_plans(&b, &mut events).is_empty());
    assert!(matches!(&events[..], [Event::Error(_)]));
    assert!(!net.submitting());
}

#[test]
fn model_requests_cannot_dispatch_approval_or_mutate_library() {
    let mut net = Net::default();
    for path in [
        "/api/approve",
        "/api/snapshot",
        "/api/replan/00000000-0000-0000-0000-000000000000",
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

#[test]
fn only_a_completed_run_can_start_a_source_export() {
    let mut net = Net::default();
    let mut b = Book::new(examples::library());
    let run = waiting(&mut b);
    net.export_source(&run);
    assert!(!net.exporting());
}
