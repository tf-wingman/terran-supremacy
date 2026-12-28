//! Run with a scratch PostgreSQL 18 DATABASE_URL and
//! cargo test -p terran-server store::tests:: -- --ignored
use super::*;
use station::{Arrows, Diagram, Kind, Link, Node, Port, Project, Route};

fn example() -> Library {
    let mut project = Project::new("Orbital cargo");
    let detail = Diagram::new("Data flow");
    let d = &mut project.diagrams[0];
    for (i, kind) in Kind::ALL.into_iter().enumerate() {
        let mut node = Node::new(kind, i as f32 * 0.01, -310.125);
        node.stack = "Rust + SQLx".into();
        node.note = "Expected response\n{ \"ok\": true } — orbital".into();
        node.color = (i % 7) as u8;
        node.locked = i == 5;
        d.nodes.push(node);
    }
    d.nodes[1].detail = Some(detail.id);
    for (i, route) in [Route::Direct, Route::Curve, Route::Orthogonal]
        .into_iter()
        .enumerate()
    {
        let mut link = Link::new(d.nodes[i].id, d.nodes[i + 1].id);
        link.route = route;
        link.arrows = [Arrows::None, Arrows::Both, Arrows::Forward][i];
        link.color = 6;
        link.locked = i == 0;
        link.bend = (i > 0).then_some([-2.25, 725.125]);
        link.label = "HTTPS".into();
        link.note = "Client → Service".into();
        d.links.push(link);
    }
    project.diagrams.push(detail);
    Library {
        revision: 27,
        projects: vec![project, Project::new("Blank")],
    }
}

#[sqlx::test]
#[ignore = "requires PostgreSQL 18 DATABASE_URL with CREATEDB"]
async fn round_trip_reorder_move_rewire_and_delete(pool: PgPool) -> Result<()> {
    let mut library = example();
    seed(&pool, &library).await?;
    seed(&pool, &example()).await?;
    let mut db = pool.acquire().await?;
    assert_eq!(load(&mut db).await?, library);

    let project = &mut library.projects[0];
    let d = &mut project.diagrams[0];
    d.links[0].from = d.nodes[4].id;
    d.links[1].bend = None;
    d.nodes[2].note.push_str(" + retry");
    d.nodes.remove(0);
    d.nodes.reverse();
    d.links.reverse();
    project.diagrams.reverse();
    project.diagrams[0].locked = true;
    library.projects.reverse();
    library.revision = save(&mut db, &library).await?;
    assert_eq!(library.revision, 28);
    assert_eq!(load(&mut db).await?, library);

    // The destination of a move can outlive the original project. Its nodes
    // and links retain their IDs, even when their first parent disappears.
    let mut moved = library.projects.pop().unwrap().diagrams.pop().unwrap();
    moved.nodes.iter_mut().for_each(|n| n.detail = None);
    library.projects[0].diagrams.push(moved);
    library.revision = save(&mut db, &library).await?;
    assert_eq!(load(&mut db).await?, library);
    library.projects[0].diagrams.truncate(1);
    library.revision = save(&mut db, &library).await?;
    assert_eq!(load(&mut db).await?, library);
    Ok(())
}

#[sqlx::test]
#[ignore = "requires PostgreSQL 18 DATABASE_URL with CREATEDB"]
async fn link_endpoints_can_be_fixed_and_released_independently(pool: PgPool) -> Result<()> {
    let mut library = example();
    let link = &mut library.projects[0].diagrams[0].links[1];
    link.from_port = Some(Port::Top);
    link.to_port = Some(Port::Right);
    let id = link.id;
    seed(&pool, &library).await?;
    let mut db = pool.acquire().await?;
    let sides: (String, String) =
        sqlx::query_as("SELECT from_port, to_port FROM design.link WHERE id = $1")
            .bind(id)
            .fetch_one(&mut *db)
            .await?;
    assert_eq!(sides, ("Top".into(), "Right".into()));
    assert_eq!(load(&mut db).await?, library);

    // A single endpoint change must trigger MERGE even when the route stays put.
    for port in Port::ALL {
        for sides in [
            (Some(port), None),
            (Some(port), Some(port)),
            (None, Some(port)),
            (None, None),
        ] {
            let link = &mut library.projects[0].diagrams[0].links[1];
            (link.from_port, link.to_port) = sides;
            library.revision = save(&mut db, &library).await?;
            assert_eq!(load(&mut db).await?, library);
        }
    }
    for sql in [
        "UPDATE design.link SET from_port = 'Center' WHERE id = $1",
        "UPDATE design.link SET to_port = 'Center' WHERE id = $1",
    ] {
        let error = sqlx::query(sql)
            .bind(id)
            .execute(&mut *db)
            .await
            .unwrap_err();
        assert!(
            error
                .as_database_error()
                .is_some_and(|e| e.is_check_violation())
        );
    }
    Ok(())
}

#[sqlx::test]
#[ignore = "requires PostgreSQL 18 DATABASE_URL with CREATEDB"]
async fn concurrent_snapshots_and_nested_rollback(pool: PgPool) -> Result<()> {
    let initial = example();
    let other = example();
    tokio::try_join!(seed(&pool, &initial), seed(&pool, &other))?;
    let mut a = pool.acquire().await?;
    let mut b = pool.acquire().await?;
    let mut left = load(&mut a).await?;
    assert!(left == initial || left == other);
    let mut right = left.clone();
    left.projects[0].name = "First".into();
    right.projects[0].name = "Second".into();
    let (x, y) = tokio::join!(save(&mut a, &left), save(&mut b, &right));
    assert_ne!(x.is_ok(), y.is_ok());
    // Inspect the losing session from the winner before any subsequent use
    // of the losing connection could implicitly flush a pending rollback.
    let (mut winner, mut check) = if x.is_ok() {
        (left, a.begin().await?)
    } else {
        (right, b.begin().await?)
    };
    sqlx::query("LOCK TABLE design.library IN SHARE MODE NOWAIT")
        .execute(&mut *check)
        .await?;
    check.rollback().await?;
    winner.revision += 1;
    assert_eq!(load(&mut a).await?, winner);

    let mut tx = a.begin().await?;
    lock(&mut tx).await?;
    let mut changed = winner.clone();
    changed.projects[0].name = "Discard me".into();
    changed.revision = save(&mut tx, &changed).await?;
    assert_eq!(load(&mut tx).await?, changed);
    assert_eq!(load(&mut b).await?, winner);
    tx.rollback().await?;
    assert_eq!(load(&mut b).await?, winner);
    Ok(())
}

#[sqlx::test]
#[ignore = "requires PostgreSQL 18 DATABASE_URL with CREATEDB"]
async fn database_rejects_invalid_references(pool: PgPool) -> Result<()> {
    let library = example();
    seed(&pool, &library).await?;
    let mut db = pool.acquire().await?;
    let project = &library.projects[0];
    let elsewhere = library.projects[1].diagrams[0].id;
    let node = project.diagrams[0].nodes[0].id;
    let link = project.diagrams[0].links[0].id;
    for (sql, id) in [
        (
            "UPDATE design.node SET detail_diagram_id = $1 WHERE id = $2",
            node,
        ),
        ("UPDATE design.link SET diagram_id = $1 WHERE id = $2", link),
    ] {
        let error = sqlx::query(sql)
            .bind(elsewhere)
            .bind(id)
            .execute(&mut *db)
            .await
            .unwrap_err();
        assert!(
            error
                .as_database_error()
                .is_some_and(|e| e.is_foreign_key_violation())
        );
    }
    assert_eq!(load(&mut db).await?, library);
    Ok(())
}

#[sqlx::test]
#[ignore = "requires PostgreSQL 18 DATABASE_URL with CREATEDB"]
async fn loop_geometry_and_relationships_survive_updates(pool: PgPool) -> Result<()> {
    use station::{Cardinality, LinkKind};
    let mut library = example();
    let d = &mut library.projects[0].diagrams[0];
    let mut link = Link::new(d.nodes[0].id, d.nodes[0].id);
    link.set_kind(LinkKind::Relationship);
    link.trace.start = Some([0.2, 0.]);
    link.trace.end = Some([0.8, 0.]);
    link.trace.via = vec![[18., -440.], [38., -440.]];
    link.trace.label = Some([3., -5.]);
    d.links.push(link);
    seed(&pool, &library).await?;
    let mut db = pool.acquire().await?;
    assert_eq!(load(&mut db).await?, library);
    for kind in LinkKind::ALL.into_iter().rev() {
        let link = library.projects[0].diagrams[0].links.last_mut().unwrap();
        link.set_kind(kind);
        if kind == LinkKind::Relationship {
            link.cardinality = Some([Cardinality::Optional, Cardinality::OneOrMore]);
        }
        link.trace.via[0][0] += 1.;
        library.revision = save(&mut db, &library).await?;
        assert_eq!(load(&mut db).await?, library);
    }
    Ok(())
}
