//! Opt in to two billable CLI turns on a synthetic counter diagram. This test
//! approves its own synthetic proposal and never executes generated code.
//! Set DATABASE_URL to a scratch PostgreSQL 18 cluster with CREATEDB, then run
//! TERRAN_LIVE_PROVIDER=codex cargo test -p terran-server --test fleet_live -- --ignored
//! Use opencode instead of codex to exercise OpenCode and the OpenAI API key.
mod support;

use anyhow::{Context, Result, bail};
use sqlx::PgPool;
use station::{
    Provider,
    fleet::{Approval, Phase, Run},
};
use std::time::Duration;
use support::Editor;
use terran_server::{api, fleet};

#[sqlx::test]
#[ignore = "requires explicit TERRAN_LIVE_PROVIDER and scratch PostgreSQL 18. Uses paid model turns"]
async fn live_counter(pool: PgPool) -> Result<()> {
    let provider = match std::env::var("TERRAN_LIVE_PROVIDER").as_deref() {
        Ok("codex") => Provider::Codex,
        Ok("opencode") => Provider::OpenCode,
        _ => bail!("Choose codex or opencode with TERRAN_LIVE_PROVIDER to allow two live turns"),
    };
    let limit = Duration::from_secs(16 * 60);
    let (editor, _, request) = Editor::start(pool, provider).await?;
    let planning: Run = editor.post("plan", &request).await?;
    let review = editor.wait(planning.id, Phase::Review, limit).await?;
    assert_eq!(review.provider, provider);
    assert!(review.files.is_empty() && review.approved_at.is_none());
    let documents = review.documents.context("Missing proposal")?;
    assert!(documents.valid());
    let approval = Approval {
        id: review.id,
        documents,
    };
    let build: Run = editor.post("approve", &approval).await?;
    assert_eq!(build.phase, Phase::Building);
    assert!(build.approved_at.is_some());
    let release = editor.wait(build.id, Phase::Complete, limit).await?;
    assert_eq!(release.approved_at, build.approved_at);
    assert_eq!(release.documents, Some(approval.documents));
    assert!(release.files.iter().any(|path| path == "index.html"));
    let html = editor.verify_page(&release).await?.to_ascii_lowercase();
    assert!(html.contains("orbit") && html.contains("button"));
    Ok(())
}
