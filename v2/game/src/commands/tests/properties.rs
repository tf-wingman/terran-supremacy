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

#[test]
fn style_a_connection_by_exact_id_then_unpin_one_end() {
    let mut b = pair();
    let args = json!({
        "from":"API","to":"DB","label":"SQL","route":"Orthogonal","arrows":"Both",
        "from_port":"Bottom","to_port":"Top","color":1,"note":"Return results",
    });
    let created = call(&mut b, "connect", args.clone());
    let original = b.data.clone();
    let graph = call(&mut b, "inspect", json!({"view":"diagram"}));
    let first = &graph["links"][0];
    assert_eq!(first["id"], created["id"]);
    for key in ["route", "arrows", "from_port", "to_port", "color", "note"] {
        assert_eq!(first[key], args[key]);
    }
    assert_eq!(graph["links"][1]["from_port"], "Auto");
    reject(&mut b, "update", json!({"target":"SQL","arrows":"None"}));
    call(
        &mut b,
        "update",
        json!({
            "target":created["id"],"from_port":"Auto","route":"Curve","arrows":"None","note":"",
        }),
    );
    let link = &b.page().links[1];
    assert_eq!(link.from_port, None);
    assert_eq!(link.to_port, Some(Port::Top));
    assert_eq!(link.route, Route::Curve);
    assert_eq!(link.arrows, Arrows::None);
    assert_eq!(link.note, "");
    assert_eq!(b.page().links[0].route, Route::Direct);
    call(&mut b, "edit", json!({"action":"undo"}));
    assert_eq!(b.data, original);
}

#[test]
fn omitted_ports_are_preserved_and_invalid_link_changes_are_atomic() {
    let mut b = pair();
    for port in Port::ALL {
        call(&mut b, "update", json!({"target":"SQL","to_port":port}));
        call(&mut b, "update", json!({"target":"SQL","from_port":"Left"}));
        assert_eq!(b.page().links[0].from_port, Some(Port::Left));
        assert_eq!(b.page().links[0].to_port, Some(port));
    }
    for change in [
        json!({"target":"DB","label":"bad","route":"Curve"}),
        json!({"target":"API","to_port":"Auto"}),
        json!({"target":"SQL","from_port":"Center"}),
        json!({"target":"SQL","to_port":null}),
        json!({"target":"SQL","arrows":"Reverse"}),
        json!({"target":"SQL","from":"DB"}),
        json!({"target":"SQL"}),
    ] {
        reject(&mut b, "update", change);
    }
    reject(
        &mut b,
        "connect",
        json!({"from":"DB","to":"API","route":"Invalid"}),
    );
    call(&mut b, "edit", json!({"action":"lock"}));
    reject(
        &mut b,
        "update",
        json!({"target":"SQL","from_port":"Auto","arrows":"Both"}),
    );
}
