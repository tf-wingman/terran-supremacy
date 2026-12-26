use super::*;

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
