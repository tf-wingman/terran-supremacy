use super::*;
use crate::net::Net;
use station::{Project, examples};

fn load(remote: Library) -> (Sync, Book) {
    let mut state = Sync {
        download: Some(Pending::ready(Ok(remote))),
        ..Default::default()
    };
    let mut b = Book::new(examples::library());
    let mut events = vec![];
    state.poll(&mut b, 0., false, false, &mut events);
    assert_eq!(events, [Event::Loaded]);
    assert!(state.synced(&b));
    (state, b)
}

fn rename(book: &mut Book, name: &str) {
    book.edit(|b| b.page_mut().name = name.into()).unwrap();
}

#[test]
fn menu_reload_preserves_clean_edits_but_discard_still_requires_confirmation() {
    let (mut state, mut b) = load(examples::library());
    rename(&mut b, "Saved name");
    state.submitted = Some((b.serial, b.data.clone()));
    state.upload = Some(Pending::ready(Ok(1)));
    let mut events = vec![];
    state.poll(&mut b, 1., true, false, &mut events);
    assert_eq!(state.status(), "Saved");
    assert!(!state.synced(&b), "Menu should still block agent dispatch");
    assert!(state.refresh_saved(&b));
    assert!(state.refresh && state.reload.is_none());
    let remote = state.confirmed.clone().unwrap();
    state.refresh = false;
    state.download = Some(Pending::ready(Ok(remote)));
    state.poll(&mut b, 1.1, false, false, &mut events);
    assert!(state.synced(&b) && b.can_undo());
    assert!(events.is_empty());
    rename(&mut b, "Unsaved");
    assert!(!state.refresh_saved(&b));
    assert!(!state.refresh && state.reload.is_none());
}

#[test]
fn initial_focus_is_specific_to_the_example() {
    let (_, b) = load(examples::library());
    assert_eq!(b.single(), Some(b.page().nodes[2].id));
    let mut other = examples::library();
    other.projects.reverse();
    assert_eq!(load(other).1.single(), None);
}

#[test]
fn edits_during_a_write_survive_its_acknowledgement_and_own_echo() {
    let (mut state, mut b) = load(examples::library());
    let mut events = vec![];
    rename(&mut b, "Sent");
    state.poll(&mut b, 1., false, false, &mut events);
    state.poll(&mut b, 1.34, false, false, &mut events);
    assert!(state.upload.is_none());
    state.submitted = Some((b.serial, b.data.clone()));
    state.upload = Some(Pending::ready(Ok(1)));
    rename(&mut b, "Newer");
    state.poll(&mut b, 2., true, false, &mut events);
    let echo = state.confirmed.clone().unwrap();
    assert_eq!(echo.projects[0].diagrams[0].name, "Sent");
    state.download = Some(Pending::ready(Ok(echo)));
    state.poll(&mut b, 2.1, false, false, &mut events);
    assert_eq!(b.page().name, "Newer");
    assert_eq!(b.data.revision, 1);
    assert!(!state.synced(&b));
    assert!(events.is_empty());
    b.undo(false).unwrap();
    assert_eq!(b.page().name, "Sent");
}

#[test]
fn remote_replacement_waits_for_editing_and_requires_discard_if_dirty() {
    let (mut state, mut b) = load(examples::library());
    let mut remote = b.data.clone();
    remote.revision += 1;
    remote.projects[0].diagrams[0].name = "Server".into();
    state.download = Some(Pending::ready(Ok(remote.clone())));
    let mut events = vec![];
    state.poll(&mut b, 1., true, false, &mut events);
    assert_eq!(b.data.revision, 0);
    rename(&mut b, "Mine");
    state.poll(&mut b, 2., false, false, &mut events);
    assert_eq!(b.page().name, "Mine");
    assert_eq!(state.status(), "Conflict");
    state.poll(&mut b, 3., false, true, &mut events);
    assert!(state.upload.is_none() && state.download.is_none());
    state.reload();
    state.reconcile(&mut b, remote, &mut events);
    assert_eq!(b.page().name, "Server");
    assert!(!b.can_undo());
}

#[test]
fn releasing_a_scope_retries_only_the_edits_it_prevented() {
    let (mut state, mut b) = load(examples::library());
    b.lock(true, true).unwrap();
    let scope = station::fleet::Brief::capture(&b.data, b.page().id, &[]).unwrap();
    b.lock(true, false).unwrap();
    state.rejected = true;
    state.set_active(&mut b, &[]);
    assert!(state.rejected && !state.refresh);
    b.protected.push(scope);
    state.set_active(&mut b, &[]);
    assert!(!state.rejected && state.refresh);
    assert!(!state.synced(&b));
}

#[test]
fn failed_save_reconciles_exact_sent_body_before_retrying() {
    let (mut state, mut b) = load(examples::library());
    let mut events = vec![];
    rename(&mut b, "Accepted before timeout");
    state.submitted = Some((b.serial, b.data.clone()));
    state.upload = Some(Pending::ready(Err(Fault::Unavailable("Timeout".into()))));
    state.poll(&mut b, 1., false, false, &mut events);
    assert_eq!(state.status(), "Offline");
    let mut remote = b.data.clone();
    remote.revision += 1;
    rename(&mut b, "Keep this");
    state.poll(&mut b, 2., true, false, &mut events);
    state.reconcile(&mut b, remote, &mut events);
    assert_eq!(state.status(), "Unsaved");
    assert_eq!(b.page().name, "Keep this");
    assert_eq!(b.data.revision, 1);
}

#[test]
fn an_edit_before_first_connection_cannot_overwrite_a_real_project() {
    let mut b = Book::new(examples::library());
    rename(&mut b, "Offline");
    let mut state = Sync {
        download: Some(Pending::ready(Ok(examples::library()))),
        ..Default::default()
    };
    state.poll(&mut b, 0., false, false, &mut vec![]);
    assert_eq!(state.status(), "Conflict");
    state.reload();
    rename(&mut b, "After reload");
    state.poll(&mut b, 1., false, false, &mut vec![]);
    assert_eq!(b.page().name, "After reload");
    assert_eq!(state.status(), "Conflict");
    assert!(state.copy_candidates(&b).is_none());
}

#[test]
fn independent_creations_survive_undo_and_redo_in_host_order() {
    let (mut state, mut b) = load(examples::library());
    let mut host = b.data.clone();
    host.projects.push(Project::new("Desktop"));
    host.revision += 1;
    b.add_project(examples::checklist()).unwrap();
    let mine = b.project().id;
    let node = b.page().nodes[0].id;
    b.select(node, false);
    rename(&mut b, "Browser");
    b.undo(false).unwrap();
    let mut events = vec![];
    state.reconcile(&mut b, host.clone(), &mut events);
    assert_eq!(events, [Event::Loaded]);
    assert_eq!(state.confirmed.as_ref(), Some(&host));
    assert!(!state.synced(&b) && !state.blocked());
    assert_eq!(b.project().id, mine);
    assert_eq!(b.single(), Some(node));
    b.undo(false).unwrap();
    assert_eq!(b.data, host);
    assert_eq!(b.single(), Some(b.page().nodes[2].id));
    for _ in 0..2 {
        b.undo(true).unwrap();
        assert_eq!(b.project().id, mine);
        assert_eq!(b.single(), Some(node));
        assert_eq!(&b.data.projects[..3], &host.projects);
    }
    assert_eq!(b.page().name, "Browser");
}

#[test]
fn history_stops_before_an_older_edit_to_the_hosts_project() {
    let (mut state, mut b) = load(examples::library());
    b.edit(|b| b.data.projects[1].name = "Saved".into())
        .unwrap();
    state.submitted = Some((b.serial, b.data.clone()));
    state.accept(&mut b, 1);
    let mut host = b.data.clone();
    host.revision += 1;
    host.projects[1].name = "Remote".into();
    rename(&mut b, "Local");
    state.reconcile(&mut b, host.clone(), &mut vec![]);
    assert_eq!(b.page().name, "Local");
    b.undo(false).unwrap();
    assert_eq!(b.data, host);
    assert!(!b.can_undo());
}

#[test]
fn undo_does_not_resurrect_a_project_removed_on_the_host() {
    let (mut state, mut b) = load(examples::library());
    let mut host = b.data.clone();
    host.revision += 1;
    host.projects.remove(0);
    assert!(b.open(host.projects[0].diagrams[0].id));
    rename(&mut b, "Keep");
    state.reconcile(&mut b, host.clone(), &mut vec![]);
    assert_eq!(b.page().name, "Keep");
    b.undo(false).unwrap();
    assert_eq!(b.data, host);
    b.undo(true).unwrap();
    assert_eq!(b.data.projects.len(), 1);
    assert_eq!(b.page().name, "Keep");
}

fn assert_conflict(state: &mut Sync, b: &mut Book, host: Library) {
    let before = b.data.clone();
    let base = state.confirmed.clone();
    let mut events = vec![];
    state.reconcile(b, host, &mut events);
    assert_eq!(state.status(), "Conflict");
    assert!(matches!(&events[..], [Event::Error(s)] if s.contains("Export project JSON")));
    assert_eq!(b.data, before);
    assert_eq!(state.confirmed, base);
    assert!(b.can_undo());
}

#[test]
fn delete_against_edit_conflicts_in_both_directions() {
    for delete_here in [true, false] {
        let (mut state, mut b) = load(examples::library());
        let mut host = b.data.clone();
        host.revision += 1;
        if delete_here {
            b.remove_page(true).unwrap();
            host.projects[0].name = "Remote".into();
        } else {
            rename(&mut b, "Local");
            host.projects.remove(0);
        }
        assert_conflict(&mut state, &mut b, host);
        assert!(state.copy_candidates(&b).is_none());
    }
}

#[test]
fn concurrent_changes_cannot_empty_the_library_or_reuse_ids() {
    let (mut state, mut b) = load(examples::library());
    let mut host = b.data.clone();
    host.revision += 1;
    host.projects.pop();
    b.remove_page(true).unwrap();
    assert_conflict(&mut state, &mut b, host);

    let (mut state, mut b) = load(examples::library());
    let mut host = b.data.clone();
    host.revision += 1;
    b.add_project(Project::new("Local")).unwrap();
    let mut other = Project::new("Remote");
    other.diagrams[0].id = b.page().id;
    host.projects.push(other);
    host.validate().unwrap();
    assert_conflict(&mut state, &mut b, host);
}

#[test]
fn stale_revisions_and_active_scope_changes_are_never_rebased() {
    let mut lib = examples::library();
    lib.revision = 2;
    lib.projects[0].diagrams[0].locked = true;
    for revision in [1, 2, 3] {
        let (mut state, mut b) = load(lib.clone());
        let mut host = lib.clone();
        host.revision = revision;
        host.projects[0].diagrams[0].locked = false;
        if revision > lib.revision {
            b.protected
                .push(station::fleet::Brief::capture(&lib, b.page().id, &[]).unwrap());
        }
        b.add_project(Project::new("Local")).unwrap();
        assert_conflict(&mut state, &mut b, host);
        assert!(state.copy_candidates(&b).is_none());
    }
}

#[test]
fn different_diagrams_can_change_while_another_is_assigned() {
    let mut lib = examples::library();
    let assigned = &mut lib.projects[0].diagrams[2];
    assigned.locked = true;
    let id = assigned.id;
    let (mut state, mut b) = load(lib.clone());
    b.protected
        .push(station::fleet::Brief::capture(&lib, id, &[]).unwrap());
    let mut host = lib;
    host.revision += 1;
    host.projects[0].diagrams[1].locked = true;
    rename(&mut b, "Local");
    state.reconcile(&mut b, host.clone(), &mut vec![]);
    assert_eq!(b.page().name, "Local");
    assert!(b.project().diagrams[1].locked);
    assert!(b.protected[0].protected(&b.data));
    b.undo(false).unwrap();
    assert_eq!(b.data, host);
    b.undo(true).unwrap();
    assert!(b.project().diagrams[1].locked);
}

#[test]
fn project_renames_master_changes_and_same_diagram_edits_still_conflict() {
    let (mut state, mut b) = load(examples::library());
    rename(&mut b, "Local");
    let edits: [fn(&mut Project); 3] = [
        |p| p.name = "Remote".into(),
        |p| p.diagrams.swap(0, 1),
        |p| p.diagrams[0].nodes[0].note = "Remote".into(),
    ];
    for edit in edits {
        let mut host = state.confirmed.clone().unwrap();
        host.revision += 1;
        edit(&mut host.projects[0]);
        assert_conflict(&mut state, &mut b, host);
    }
}

#[test]
fn deletion_cannot_orphan_a_new_detail_reference() {
    let (mut state, mut b) = load(examples::library());
    let mut host = b.data.clone();
    host.revision += 1;
    let removed = host.projects[0].diagrams.pop().unwrap();
    host.projects[0].diagrams[0].nodes[4].detail = None;
    host.validate().unwrap();
    b.adjacent(1);
    b.edit(|b| b.page_mut().nodes[0].detail = Some(removed.id))
        .unwrap();
    assert_conflict(&mut state, &mut b, host);
}

#[test]
fn explicit_recovery_keeps_originals_and_rekeys_only_changed_projects() {
    let mut host = examples::library();
    host.projects[0].diagrams[2].locked = true;
    let assigned = host.projects[0].diagrams[2].id;
    let (sync, mut b) = load(host.clone());
    b.protected
        .push(station::fleet::Brief::capture(&host, assigned, &[]).unwrap());
    let mut net = Net {
        sync,
        ..Default::default()
    };
    rename(&mut b, "Local");
    assert!(!net.can_save_conflict_copies(&b));
    host.revision += 1;
    host.projects[0].diagrams[0].name = "Host".into();
    assert_conflict(&mut net.sync, &mut b, host.clone());
    assert!(net.can_save_conflict_copies(&b));

    // Include work done since the conflict, and keep the open detail page.
    b.add_project(Project::new("é".repeat(128))).unwrap();
    b.open(host.projects[0].diagrams[1].id);
    rename(&mut b, "Local detail");
    assert_eq!(net.save_conflict_copies(&mut b), Ok(2));
    assert_eq!(net.events, [Event::Loaded]);
    assert_eq!(net.status(), "Unsaved");
    assert!(net.sync.refresh && !net.synced(&b));
    assert_eq!(b.data.projects.len(), 4);
    assert_eq!(&b.data.projects[..2], &host.projects);
    assert_eq!(b.project().name, "Atlas Commerce (local copy)");
    assert_eq!(b.page().name, "Local detail");
    let master = &b.project().diagrams[0];
    assert_eq!(master.name, "Local");
    assert_eq!(master.nodes[2].detail, Some(b.page().id));
    assert!(b.protected[0].protected(&b.data));
    assert_ne!(assigned, b.project().diagrams[2].id);
    b.data.validate().unwrap(); // Unique graph IDs and valid link endpoints.
    assert!(!b.can_undo() && !b.can_redo());
    assert!(net.save_conflict_copies(&mut b).is_err());

    // A newer host edit while the operator decided must also survive.
    host.revision += 1;
    host.projects[0].diagrams[0].name = "Newer host".into();
    net.sync.reconcile(&mut b, host.clone(), &mut vec![]);
    assert_eq!(&b.data.projects[..2], &host.projects);
    assert_eq!(b.page().name, "Local detail");
}

#[test]
fn recovery_rechecks_changes_before_replacing_any_state() {
    let (sync, mut b) = load(examples::library());
    let mut net = Net {
        sync,
        ..Default::default()
    };
    let mut host = b.data.clone();
    host.revision += 1;
    host.projects[0].diagrams[0].name = "Host".into();
    rename(&mut b, "Local");
    assert_conflict(&mut net.sync, &mut b, host);
    assert!(net.can_save_conflict_copies(&b));
    b.remove_page(true).unwrap();
    let before = b.data.clone();
    assert!(net.save_conflict_copies(&mut b).is_err());
    assert_eq!(b.data, before);
    assert_eq!(net.status(), "Conflict");
    b.undo(false).unwrap();
    assert_eq!(b.page().name, "Local");
    assert!(net.can_save_conflict_copies(&b));
    net.reload();
    assert!(net.save_conflict_copies(&mut b).is_err());
}

fn rejected_upload(net: &mut Net, b: &mut Book, host: Library) -> Vec<Event> {
    net.sync.submitted = Some((b.serial, b.data.clone()));
    net.sync.upload = Some(Pending::ready(Err(Fault::Rejected(
        "Write rejected".into(),
    ))));
    let mut events = vec![];
    net.sync.poll(b, 1., true, false, &mut events);
    assert!(net.sync.refresh && !net.sync.blocked() && !net.synced(b));
    net.poll_fleet(b, false, &mut events);
    assert!(events.is_empty());
    net.sync.refresh = false;
    net.sync.download = Some(Pending::ready(Ok(host)));
    net.sync.poll(b, 1.1, false, false, &mut events);
    events
}

#[test]
fn a_stale_upload_can_rebase_without_failing_queued_plans() {
    let (sync, mut b) = load(examples::library());
    let mut net = Net {
        sync,
        ..Default::default()
    };
    let mut host = b.data.clone();
    host.projects.push(Project::new("Host"));
    host.revision += 1;
    b.lock(true, true).unwrap();
    net.plan(
        &b,
        station::fleet::RequestPlan {
            revision: b.data.revision,
            diagram: b.page().id,
            selection: vec![],
            instruction: "Plan".into(),
            provider: station::Provider::Codex,
        },
    )
    .unwrap();
    assert_eq!(rejected_upload(&mut net, &mut b, host), [Event::Loaded]);
    assert!(net.submitting() && !net.sync.blocked() && !net.synced(&b));
    assert_eq!(b.data.revision, 1);
    assert_eq!(b.data.projects[2].name, "Host");
    assert!(b.page().locked);
}

#[test]
fn a_rejected_write_at_the_confirmed_revision_still_reports_the_host_error() {
    let (sync, mut b) = load(examples::library());
    let mut net = Net {
        sync,
        ..Default::default()
    };
    let host = b.data.clone();
    rename(&mut b, "Local");
    assert_eq!(
        rejected_upload(&mut net, &mut b, host),
        [Event::Error("Write rejected".into())]
    );
    assert!(net.sync.blocked());
    assert_eq!(net.status(), "Save failed");
    assert_eq!(b.page().name, "Local");
}
