use super::*;

#[test]
fn stale_ids_never_resolve_to_a_matching_label_or_page_name() {
    let mut b = pair();
    let stale = Id::now_v7();
    let api = b.page().nodes[0].id;
    b.page_mut().nodes[1].label = stale.to_string();
    reject(&mut b, "update", json!({"target":stale,"note":"wrong"}));
    b.page_mut().nodes[1].label = api.to_string();
    call(&mut b, "update", json!({"target":api,"note":"right"}));
    assert_eq!(b.page().nodes[0].note, "right");
    assert!(b.page().nodes[1].note.is_empty());
    call(&mut b, "create", json!({"kind":"diagram","name":stale}));
    call(&mut b, "navigate", json!({"target":"master"}));
    reject(&mut b, "update", json!({"target":api,"detail":stale}));
    reject(&mut b, "navigate", json!({"target":"diagram","name":stale}));
}

#[test]
fn create_detail_links_and_opens_it_in_one_undo_step() {
    let mut b = pair();
    let master = b.page().id;
    let source = b.page().nodes[0].id;
    b.select(source, false);
    let before = b.data.clone();
    let result = call(
        &mut b,
        "create",
        json!({"kind":"detail", "name":"API modules"}),
    );
    let detail = b.page().id;
    assert_eq!(result["diagram_id"], json!(detail));
    assert_eq!(result["master_id"], json!(master));
    assert_eq!(
        b.project().diagrams[0].node(source).unwrap().detail,
        Some(detail)
    );
    call(&mut b, "edit", json!({"action":"undo"}));
    assert_eq!(b.data, before);
    assert_eq!(b.single(), Some(source));
    call(&mut b, "edit", json!({"action":"redo"}));
    assert_eq!(b.page().id, detail);
    call(&mut b, "navigate", json!({"target":"master"}));
    assert_eq!(b.page().id, master);
    let graph = call(&mut b, "inspect", json!({"view":"diagram"}));
    assert_eq!(graph["nodes"][0]["detail"], json!(detail));
    call(&mut b, "navigate", json!({"target":"detail","name":source}));
    assert_eq!(b.page().id, detail);
}

#[test]
fn detail_links_are_local_and_can_be_reattached_by_id() {
    let mut b = pair();
    let project = b.project().id;
    let master = b.page().id;
    let node = b.page().nodes[0].id;
    call(
        &mut b,
        "create",
        json!({"kind":"detail","node":node,"name":"Flow"}),
    );
    let detail = b.page().id;
    call(&mut b, "create", json!({"kind":"diagram","name":"Flow"}));
    call(&mut b, "create", json!({"kind":"project","name":"Beta"}));
    let other = b.page().id;
    call(
        &mut b,
        "navigate",
        json!({"target":"project","name":project}),
    );
    reject(
        &mut b,
        "create",
        json!({"kind":"detail","node":"API","name":"New"}),
    );
    for destination in [json!(master), json!(other), json!("Flow"), Value::Null] {
        reject(
            &mut b,
            "update",
            json!({"target":node,"label":"Wrong","detail":destination}),
        );
    }
    call(&mut b, "update", json!({"target":"API","detail":""}));
    assert_eq!(b.page().node(node).unwrap().detail, None);
    reject(&mut b, "navigate", json!({"target":"detail","name":"API"}));
    call(&mut b, "update", json!({"target":"API","detail":detail}));
    call(
        &mut b,
        "add_node",
        json!({"kind":"Note","label":"Read","detail":detail}),
    );
    call(&mut b, "navigate", json!({"target":"detail"}));
    assert_eq!(b.page().id, detail);
}

#[test]
fn detail_requires_one_unlocked_source_for_mutations() {
    let mut b = pair();
    let action = json!({"kind":"detail","name":"Flow"});
    reject(&mut b, "create", action.clone()); // selected connector
    reject(
        &mut b,
        "create",
        json!({"kind":"project","node":"API","name":"Other"}),
    );
    reject(&mut b, "update", json!({"target":"SQL","detail":""}));
    call(&mut b, "select", json!({"items":["API","DB"]}));
    reject(&mut b, "create", action.clone());
    call(&mut b, "select", json!({"items":["API"]}));
    call(&mut b, "edit", json!({"action":"lock"}));
    reject(&mut b, "create", action.clone());
    call(&mut b, "edit", json!({"action":"unlock"}));
    call(&mut b, "create", action);
    call(&mut b, "navigate", json!({"target":"master"}));
    call(&mut b, "edit", json!({"action":"lock_page"}));
    reject(&mut b, "update", json!({"target":"API","detail":""}));
    call(&mut b, "navigate", json!({"target":"detail","name":"API"}));
    assert_eq!(b.page().name, "Flow");
}

#[test]
fn rename_only_changes_active_names_and_undo_restores_links_and_selection() {
    let mut b = pair();
    let first = b.project().clone();
    call(&mut b, "create", json!({"kind":"project","name":"Beta"}));
    call(&mut b, "add_node", json!({"kind":"App","label":"Portal"}));
    let original = b.data.clone();
    let selected = b.single();
    let page = b.page().id;
    let project = b.project().id;
    let renamed = call(
        &mut b,
        "edit",
        json!({"action":"rename_project","name":"  Gamma  "}),
    );
    assert_eq!(renamed["project"], "Gamma");
    assert_eq!(renamed["project_id"], json!(project));
    let renamed = call(
        &mut b,
        "edit",
        json!({"action":"rename_diagram","name":"Modules"}),
    );
    assert_eq!(renamed["diagram"], "Modules");
    assert_eq!(renamed["diagram_id"], json!(page));
    assert_eq!(b.data.projects[0], first);
    assert_eq!(b.single(), selected);
    call(&mut b, "edit", json!({"action":"undo"}));
    assert_eq!(b.project().name, "Gamma");
    call(&mut b, "edit", json!({"action":"undo"}));
    assert_eq!(b.data, original);
}

#[test]
fn invalid_renames_and_destructive_inventory_actions_are_rejected() {
    let mut b = pair();
    for args in [
        json!({"action":"rename_diagram"}),
        json!({"action":"rename_project","name":"  "}),
        json!({"action":"rename_project","name":"船".repeat(86)}),
        json!({"action":"rename_project","name":"Other","target":"Alpha"}),
        json!({"action":"delete","name":"Alpha"}),
        json!({"action":"delete_project"}),
        json!({"action":"delete_diagram"}),
    ] {
        reject(&mut b, "edit", args);
    }
    call(&mut b, "edit", json!({"action":"lock_page"}));
    reject(
        &mut b,
        "edit",
        json!({"action":"rename_diagram","name":"Locked"}),
    );
}
