//! Use DATABASE_URL pointing at a disposable PostgreSQL 18 cluster with CREATEDB.
//! cargo test -p terran-server --test fleet_workflow -- --ignored
//! No model calls. Compile the actual router and worker with a gated provider.
#[path = "../src/api.rs"]
mod api;
#[path = "support/turns.rs"]
mod assignment;
#[path = "../src/fleet.rs"]
mod fleet;
mod support;
use terran_server::{config, emma, preview, realtime, release, run_store, store};

use anyhow::{Context, Result};
use reqwest::StatusCode;
use serde_json::json;
use sqlx::PgPool;
use station::{
    Library, Provider,
    fleet::{Approval, Documents, Phase, Run},
};
use std::time::Duration;
use support::Editor;
use tokio::time::timeout;

const LIMIT: Duration = Duration::from_secs(10);

fn documents() -> Documents {
    Documents {
        scope: "One counter".into(),
        specification: "Add one per click.".into(),
        plan: "1. Add a button.\n2. Update the count.".into(),
        directives: "Use in-memory state.".into(),
        checks: "Two clicks produce two.".into(),
    }
}

#[sqlx::test]
#[ignore = "requires PostgreSQL 18 DATABASE_URL with CREATEDB, no models"]
async fn workflow(pool: PgPool) -> Result<()> {
    let mut turns = assignment::subscribe();
    let (editor, mut library, request) = Editor::start(pool, Provider::Codex).await?;
    let mut invalid = request.clone();
    invalid.revision -= 1;
    assert_eq!(
        editor.send("plan", &invalid).await?.status(),
        StatusCode::CONFLICT
    );
    invalid = request.clone();
    invalid.selection = vec![library.projects[0].diagrams[0].nodes[2].id];
    assert_eq!(
        editor.send("plan", &invalid).await?.status(),
        StatusCode::CONFLICT
    );

    let run: Run = editor.post("plan", &request).await?;
    let planning = timeout(LIMIT, turns.recv())
        .await?
        .context("Missing planning worker")?;
    assert_eq!(planning.run.id, run.id);
    assert_eq!(planning.run.phase, Phase::Planning);
    assert!(planning.code.is_empty());
    assert_eq!(run.brief.diagram.nodes.len(), 2);
    assert_eq!(run.brief.diagram.links.len(), 1);
    assert_eq!(
        editor.send("plan", &request).await?.status(),
        StatusCode::CONFLICT
    );

    // The worker is still running. It must not block unrelated drawing.
    let mut changed = library.clone();
    changed.projects[0].diagrams[0].links[0].note.clear();
    assert_eq!(
        editor.send("library", &changed).await?.status(),
        StatusCode::CONFLICT
    );
    library.projects[0].diagrams[0].nodes[2].note = "New work".into();
    library.revision = editor.post("library", &library).await?;
    planning.reply.send(json!(documents())).unwrap();
    let review = editor.wait(run.id, Phase::Review, LIMIT).await?;
    assert_eq!(review.documents, Some(documents()));
    assert_eq!(review.approved_at, None);
    let approval = Approval {
        id: run.id,
        documents: documents(),
    };
    for field in ["scope", "specification", "plan", "directives", "checks"] {
        let mut tampered = json!(approval);
        tampered["documents"][field] = json!("Edited after review");
        assert_eq!(
            editor.send("approve", &tampered).await?.status(),
            StatusCode::CONFLICT
        );
    }
    assert_eq!(
        editor
            .send("file", &json!({"run":run.id,"path":"index.html"}))
            .await?
            .status(),
        StatusCode::CONFLICT
    );
    assert!(turns.try_recv().is_err());

    // Two competing clients can start exactly one implementation.
    let (a, b) = tokio::try_join!(
        editor.send("approve", &approval),
        editor.send("approve", &approval)
    )?;
    let mut statuses = [a.status(), b.status()];
    statuses.sort();
    assert_eq!(statuses, [StatusCode::OK, StatusCode::CONFLICT]);
    let build = timeout(LIMIT, turns.recv())
        .await?
        .context("Missing build worker")?;
    assert_eq!(build.run.id, run.id);
    assert_eq!(build.run.phase, Phase::Building);
    assert!(build.run.approved_at.is_some());
    assert_eq!(build.run.documents, review.documents);
    assert_eq!(build.run.brief, review.brief);
    let mut unlocked = library.clone();
    unlocked.projects[0].diagrams[0].nodes[0].locked = false;
    assert_eq!(
        editor.send("library", &unlocked).await?.status(),
        StatusCode::CONFLICT
    );
    library.projects[0]
        .diagrams
        .push(station::Diagram::new("Unrelated detail"));
    library.revision = editor.post("library", &library).await?;
    let html = "<p>Orbit 1</p>";
    build
        .reply
        .send(json!({"summary":"Added a counter","files":[{"path":"index.html","content":html}]}))
        .unwrap();
    let complete = editor.wait(run.id, Phase::Complete, LIMIT).await?;
    assert_eq!(complete.approved_at, build.run.approved_at);
    assert_eq!(editor.verify_page(&complete).await?, html);
    for (name, text) in documents().sections() {
        assert_eq!(
            editor
                .file(run.id, &format!("DIRECTIVES/{}/{name}.md", run.id))
                .await?,
            text
        );
    }
    assert_eq!(editor.get::<Library>("library").await?, library);
    assert!(turns.try_recv().is_err());
    Ok(())
}
