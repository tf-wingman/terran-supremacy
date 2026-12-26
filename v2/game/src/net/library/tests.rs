use super::*;
use station::examples;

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
}
