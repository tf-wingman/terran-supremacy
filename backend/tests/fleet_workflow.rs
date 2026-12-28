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
    Diagram, Id, Kind, Library, Node, Provider,
    fleet::{Approval, Documents, Phase, RequestPlan, Run},
};
use std::time::Duration;
use support::Editor;
use tokio::time::timeout;

const LIMIT: Duration = Duration::from_secs(10);
type Turns = tokio::sync::mpsc::UnboundedReceiver<assignment::Turn>;

async fn turn(turns: &mut Turns, id: Id, phase: Phase) -> Result<assignment::Turn> {
    let work = timeout(LIMIT, turns.recv())
        .await?
        .context("Missing worker")?;
    assert_eq!((work.run.id, work.run.phase), (id, phase));
    Ok(work)
}

impl Editor {
    async fn stale(&self, id: Id) -> Result<bool> {
        let runs: Vec<serde_json::Value> = self.get("runs").await?;
        runs.iter()
            .find(|run| run["id"] == json!(id))
            .and_then(|run| run["stale"].as_bool())
            .context("Missing baseline status")
    }

    async fn conflict(&self, route: &str, data: &impl serde::Serialize) -> Result<()> {
        assert_eq!(
            self.send(route, data).await?.status(),
            StatusCode::CONFLICT,
            "{route}"
        );
        Ok(())
    }
}

fn documents() -> Documents {
    Documents {
        scope: "One counter".into(),
        specification: "Add one per click.".into(),
        plan: "1. Add a button.\n2. Update the count.".into(),
        directives: "Use in-memory state.".into(),
        checks: "Two clicks produce two.".into(),
    }
}

async fn cancel_in_flight(editor: &Editor, request: &RequestPlan, turns: &mut Turns) -> Result<()> {
    for phase in [Phase::Planning, Phase::Building] {
        let run: Run = editor.post("plan", request).await?;
        let approval = Approval {
            id: run.id,
            documents: documents(),
        };
        let mut work = turn(turns, run.id, Phase::Planning).await?;
        if phase == Phase::Building {
            work.reply.send(json!(documents())).unwrap();
            editor.wait(run.id, Phase::Review, LIMIT).await?;
            assert_eq!(
                editor.get::<serde_json::Value>("health").await?["workers_active"],
                false
            );
            editor.post::<Run>("approve", &approval).await?;
            work = turn(turns, run.id, phase).await?;
        }
        assert_eq!(
            editor.get::<serde_json::Value>("health").await?["workers_active"],
            true
        );
        let route = format!("cancel/{}", run.id);
        let cancelled: Run = editor.post(&route, &()).await?;
        // Cancellation must drop the active provider future.
        timeout(LIMIT, work.reply.closed()).await?;
        assert_eq!(cancelled.phase, Phase::Cancelled);
        assert_eq!(
            editor.get::<serde_json::Value>("health").await?["workers_active"],
            false
        );
        assert_eq!(cancelled.approved_at.is_some(), phase == Phase::Building);
        assert!(cancelled.directory.is_none());
        editor.conflict(&route, &()).await?;
        editor.conflict("approve", &approval).await?;
        assert_eq!(
            editor.wait(run.id, Phase::Cancelled, LIMIT).await?,
            cancelled
        );
    }
    Ok(())
}

// A second scope may plan concurrently against the old release. Approval
// must wait for the active build and then reject the obsolete baseline.
async fn concurrent_plan(
    editor: &Editor,
    library: &mut Library,
    turns: &mut Turns,
) -> Result<Approval> {
    let mut detail = Diagram::new("Unrelated detail");
    detail.nodes.push(Node::new(Kind::App, 0., 0.));
    detail.locked = true;
    let diagram = detail.id;
    library.projects[0].diagrams.push(detail);
    library.revision = editor.post("library", library).await?;
    let request = RequestPlan {
        revision: library.revision,
        diagram,
        selection: vec![],
        instruction: "Describe the second page".into(),
        provider: Provider::OpenCode,
    };
    let job: Run = editor.post("plan", &request).await?;
    assert_eq!(job.baseline, None);
    let planning = turn(turns, job.id, Phase::Planning).await?;
    assert_eq!(planning.run.provider, Provider::OpenCode);
    planning.reply.send(json!(documents())).unwrap();
    editor.wait(job.id, Phase::Review, LIMIT).await?;
    assert!(!editor.stale(job.id).await?);
    let approval = Approval {
        id: job.id,
        documents: documents(),
    };
    editor.conflict("approve", &approval).await?;
    Ok(approval)
}

async fn replan(
    editor: &Editor,
    turns: &mut Turns,
    revision: i64,
    obsolete: Approval,
    release: &Run,
) -> Result<()> {
    let old = editor.wait(obsolete.id, Phase::Review, LIMIT).await?;
    assert!(editor.stale(old.id).await?);
    editor.conflict("approve", &obsolete).await?;
    let route = format!("replan/{}", old.id);
    let request = RequestPlan {
        revision,
        diagram: old.brief.diagram.id,
        selection: old.brief.selection.clone(),
        instruction: "Revisit the counter using the published code".into(),
        provider: Provider::Codex,
    };
    // Each invalid request must leave the original proposal available.
    let mut invalid = request.clone();
    invalid.revision -= 1;
    editor.conflict(&route, &invalid).await?;
    invalid = request.clone();
    invalid.selection = vec![old.brief.diagram.nodes[0].id];
    editor.conflict(&route, &invalid).await?;
    invalid.diagram = release.brief.diagram.id;
    invalid.selection = release.brief.selection.clone();
    editor.conflict(&route, &invalid).await?;
    assert_eq!(editor.wait(old.id, Phase::Review, LIMIT).await?, old);
    assert!(turns.try_recv().is_err());

    let next: Run = editor.post(&route, &request).await?;
    assert_eq!(next.phase, Phase::Planning);
    assert_eq!(next.provider, request.provider);
    assert_eq!(next.instruction, request.instruction);
    assert_eq!(next.baseline, Some(release.id));
    assert!(next.approved_at.is_none() && next.documents.is_none());
    let archived = editor.wait(old.id, Phase::Cancelled, LIMIT).await?;
    assert_eq!(archived.documents, old.documents);
    assert!(archived.approved_at.is_none() && archived.progress.contains(&next.id.to_string()));
    assert!(!editor.stale(old.id).await?);
    editor.conflict(&route, &request).await?;
    editor.conflict("approve", &obsolete).await?;
    let route = format!("replan/{}", next.id);
    editor.conflict(&route, &request).await?;
    let planning = turn(turns, next.id, Phase::Planning).await?;
    assert!(
        planning
            .code
            .iter()
            .any(|(path, text)| path == "index.html" && text.contains("Orbit 1"))
    );
    let mut revised = documents();
    revised.plan = "Use the latest published counter".into();
    planning.reply.send(json!(revised)).unwrap();
    let review = editor.wait(next.id, Phase::Review, LIMIT).await?;
    assert!(!editor.stale(next.id).await?);
    assert_eq!(review.approved_at, None);
    let mut approval = Approval {
        id: next.id,
        documents: documents(),
    };
    editor.conflict("approve", &approval).await?;
    assert!(turns.try_recv().is_err());

    // Only one competing client may leave this review. The winning command
    // determines whether a new planning turn or an approved build may run.
    approval.documents = revised;
    let (approve, replace) = tokio::try_join!(
        editor.send("approve", &approval),
        editor.send(&route, &request)
    )?;
    let (winner, expected) = match (approve.status(), replace.status()) {
        (StatusCode::OK, StatusCode::CONFLICT) => (approve, Phase::Building),
        (StatusCode::CONFLICT, StatusCode::OK) => (replace, Phase::Planning),
        statuses => anyhow::bail!("Unexpected approval and replan results {statuses:?}"),
    };
    let run = winner.json::<Run>().await?;
    assert_eq!(run.approved_at.is_some(), expected == Phase::Building);
    assert_eq!(run.id == next.id, expected == Phase::Building);
    let mut work = turn(turns, run.id, expected).await?;
    editor
        .post::<Run>(&format!("cancel/{}", run.id), &())
        .await?;
    timeout(LIMIT, work.reply.closed()).await?;
    assert!(turns.try_recv().is_err());
    Ok(())
}

async fn revise(
    editor: &Editor,
    request: &RequestPlan,
    turns: &mut Turns,
    first: &Run,
) -> Result<()> {
    let old = editor.verify_page(first).await?;
    let job: Run = editor.post("plan", request).await?;
    assert_eq!(job.baseline, Some(first.id));
    let planning = turn(turns, job.id, Phase::Planning).await?;
    // The worker gets the exact prior sources without archived directives.
    assert_eq!(
        planning.code,
        vec![
            ("index.html".into(), old.clone()),
            ("style.css".into(), "p{color:navy}".into())
        ]
    );
    planning.reply.send(json!(documents())).unwrap();
    editor.wait(job.id, Phase::Review, LIMIT).await?;
    let approval = Approval {
        id: job.id,
        documents: documents(),
    };
    editor.post::<Run>("approve", &approval).await?;
    let build = turn(turns, job.id, Phase::Building).await?;
    assert_eq!(build.code, planning.code);
    let new = "<p>Orbit 2</p>";
    build
        .reply
        .send(
            json!({"summary":"Changed the counter", "files":[{"path":"index.html","content":new}]}),
        )
        .unwrap();
    let released = editor.wait(job.id, Phase::Complete, LIMIT).await?;
    assert_eq!(released.files, ["index.html"]);
    let request = json!({"run": released.id});
    let manifest: String = editor.post("manifest", &request).await?;
    assert_eq!(
        serde_json::from_str::<Vec<String>>(&manifest)?,
        ["index.html", "style.css"]
    );
    let snapshot: String = editor.post("snapshot", &request).await?;
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&snapshot)?,
        json!({"index.html": new, "style.css": "p{color:navy}"})
    );
    assert_eq!(editor.file(job.id, "style.css").await?, "p{color:navy}");
    assert_eq!(editor.verify_page(&released).await?, new);
    assert_eq!(editor.verify_page(first).await?, old);
    Ok(())
}

#[sqlx::test]
#[ignore = "requires PostgreSQL 18 DATABASE_URL with CREATEDB, no models"]
async fn workflow(pool: PgPool) -> Result<()> {
    let mut turns = assignment::subscribe();
    let (editor, mut library, mut request) = Editor::start(pool, Provider::Codex).await?;
    let mut invalid = request.clone();
    invalid.revision -= 1;
    editor.conflict("plan", &invalid).await?;
    invalid = request.clone();
    invalid.selection = vec![library.projects[0].diagrams[0].nodes[2].id];
    editor.conflict("plan", &invalid).await?;
    cancel_in_flight(&editor, &request, &mut turns).await?;

    let run: Run = editor.post("plan", &request).await?;
    let planning = turn(&mut turns, run.id, Phase::Planning).await?;
    assert!(planning.code.is_empty());
    assert_eq!(run.brief.diagram.nodes.len(), 2);
    assert_eq!(run.brief.diagram.links.len(), 1);
    editor.conflict("plan", &request).await?;

    // The worker is still running. It must not block unrelated drawing.
    let mut changed = library.clone();
    changed.projects[0].diagrams[0].links[0].note.clear();
    editor.conflict("library", &changed).await?;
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
        editor.conflict("approve", &tampered).await?;
    }
    editor
        .conflict("file", &json!({"run":run.id,"path":"index.html"}))
        .await?;
    for route in ["manifest", "snapshot"] {
        let response = editor.send(route, &json!({"run": run.id})).await?;
        assert_eq!(response.status(), StatusCode::CONFLICT);
        assert_eq!(response.text().await?, "Wait for a completed release.");
    }
    assert!(turns.try_recv().is_err());

    // Two competing clients can start exactly one implementation.
    let (a, b) = tokio::try_join!(
        editor.send("approve", &approval),
        editor.send("approve", &approval)
    )?;
    let mut statuses = [a.status(), b.status()];
    statuses.sort();
    assert_eq!(statuses, [StatusCode::OK, StatusCode::CONFLICT]);
    let build = turn(&mut turns, run.id, Phase::Building).await?;
    assert!(build.run.approved_at.is_some());
    assert_eq!(build.run.documents, review.documents);
    assert_eq!(build.run.brief, review.brief);
    let mut unlocked = library.clone();
    unlocked.projects[0].diagrams[0].nodes[0].locked = false;
    editor.conflict("library", &unlocked).await?;
    let obsolete = concurrent_plan(&editor, &mut library, &mut turns).await?;
    let html = "<p>Orbit 1</p>";
    build
        .reply
        .send(json!({"summary":"Added a counter","files":[
            {"path":"index.html","content":html},
            {"path":"style.css","content":"p{color:navy}"}
        ]}))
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
    request.revision = library.revision;
    replan(&editor, &mut turns, library.revision, obsolete, &complete).await?;
    revise(&editor, &request, &mut turns, &complete).await?;
    assert!(turns.try_recv().is_err());
    Ok(())
}
