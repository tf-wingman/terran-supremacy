use super::*;

#[test]
fn sizes_affect_auto_placement_and_survive_partial_updates() {
    let mut b = pair();
    let added = call(
        &mut b,
        "add_node",
        json!({
            "kind":"Server","label":"API","width":300,"height":225,"color":3,
        }),
    );
    let n = &b.page().nodes[2];
    let id = n.id;
    assert_eq!(added["id"], json!(id));
    assert_eq!((n.w, n.h, n.color), (300., 225., 3));
    for old in &b.page().nodes[..2] {
        assert!(
            (n.x - old.x).abs() >= (n.w + old.w) / 2. || (n.y - old.y).abs() >= (n.h + old.h) / 2.
        );
    }
    reject(&mut b, "update", json!({"target":"API","width":500}));
    let before = b.data.clone();
    call(&mut b, "update", json!({"target":id,"width":400,"color":5}));
    let graph = call(&mut b, "inspect", json!({"view":"diagram"}));
    let n = &graph["nodes"][0];
    assert_eq!(n["id"], json!(id));
    assert_eq!(n["width"], 400.);
    assert_eq!(n["height"], 225.);
    assert_eq!(n["color"], 5);
    call(&mut b, "edit", json!({"action":"undo"}));
    assert_eq!(b.data, before);
}

#[test]
fn color_is_shared_by_nodes_and_connections() {
    let mut b = pair();
    let added = call(&mut b, "connect", json!({"from":"API","to":"DB","color":6}));
    let link = &b.page().links[1];
    assert_eq!(link.color, 6);
    call(&mut b, "update", json!({"target":added["id"],"color":0}));
    call(&mut b, "update", json!({"target":"API","color":4}));
    let graph = call(&mut b, "inspect", json!({"view":"diagram"}));
    assert_eq!(graph["nodes"][0]["color"], 4);
    assert_eq!(graph["links"][0]["id"], added["id"]);
    assert_eq!(graph["links"][0]["color"], 0);
}

#[test]
fn invalid_dimensions_colors_and_locked_geometry_fail_atomically() {
    let mut b = pair();
    for args in [
        json!({"target":"DB","width":31,"label":"bad"}),
        json!({"target":"DB","height":4097,"color":2}),
        json!({"target":"DB","width":null}),
        json!({"target":"SQL","width":100,"color":0}),
        json!({"target":"SQL","color":7}),
        json!({"target":"DB","color":-1}),
    ] {
        reject(&mut b, "update", args);
    }
    reject(
        &mut b,
        "add_node",
        json!({"kind":"User","label":"Visitor","height":23}),
    );
    reject(&mut b, "connect", json!({"from":"API","to":"DB","color":7}));
    call(&mut b, "select", json!({"items":["API","SQL"]}));
    call(&mut b, "edit", json!({"action":"lock"}));
    reject(&mut b, "update", json!({"target":"SQL","color":5}));
    reject(&mut b, "update", json!({"target":"API","height":85}));
}
