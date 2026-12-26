//! Use a scratch PostgreSQL 18 DATABASE_URL and
//! cargo test -p terran-server run_store::tests:: -- --ignored
use super::*;
use sqlx::{Connection, PgPool};
use station::{Diagram, Kind, Node, fleet::Documents};

fn brief() -> Brief {
    let mut diagram = Diagram::new("Checkout");
    diagram.locked = true;
    diagram.nodes.push(Node::new(Kind::App, -30.125, 12.5));
    Brief {
        project_id: Id::now_v7(),
        project: "Orbital market".into(),
        revision: 9,
        selection: vec![],
        diagram,
        context: vec![],
    }
}

async fn review(c: &mut PgConnection, brief: &Brief) -> Result<Run> {
    let mut run = create(c, brief, Provider::Codex, "Plan", None).await?;
    run.phase = Phase::Review;
    run.documents = Some(Documents {
        scope: "Cart only".into(),
        specification: "Show every line item".into(),
        plan: "Implement the list".into(),
        directives: "Use local data".into(),
        checks: "Verify total".into(),
    });
    update(c, &run, Phase::Planning).await
}

#[sqlx::test]
#[ignore = "requires PostgreSQL 18 DATABASE_URL with CREATEDB"]
async fn approval_freezes_brief_documents_and_timestamp(pool: PgPool) -> Result<()> {
    let mut a = pool.acquire().await?;
    let mut b = pool.acquire().await?;
    let design = brief();
    let pending = review(&mut a, &design).await?;
    assert_eq!(pending.brief, design);
    assert_eq!(pending.approved_at, None);
    let mut changed = pending.clone();
    changed.phase = Phase::Complete;
    assert!(update(&mut a, &changed, Phase::Review).await.is_err());
    changed.phase = Phase::Building;
    changed.documents.as_mut().unwrap().scope = "Whole app".into();
    assert!(update(&mut a, &changed, Phase::Review).await.is_err());
    changed.documents = pending.documents.clone();
    changed.brief.diagram.name = "Other page".into();
    assert!(update(&mut a, &changed, Phase::Review).await.is_err());
    assert_eq!(get(&mut a, pending.id).await?, pending);

    let mut request = pending;
    request.phase = Phase::Building;
    request.approved_at = Some("Forged".into());
    let (left, right) = tokio::join!(
        update(&mut a, &request, Phase::Review),
        update(&mut b, &request, Phase::Review)
    );
    assert_ne!(left.is_ok(), right.is_ok());
    let mut run = left.or(right)?;
    let stamp = run.approved_at.clone().unwrap();
    assert_ne!(stamp, "Forged");
    run.approved_at = None;
    run.progress = "Writing files".into();
    run = update(&mut a, &run, Phase::Building).await?;
    assert_eq!(run.approved_at, Some(stamp));
    run.files = vec!["index.html".into(), "sample,one.css".into()];
    run.directory = Some("release".into());
    run.preview = Some("http://127.0.0.1:8888/".into());
    run.phase = Phase::Complete;
    assert_eq!(update(&mut a, &run, Phase::Building).await?, run);
    assert!(update(&mut a, &run, Phase::Complete).await.is_err());
    let phases: Vec<String> =
        sqlx::query_scalar("SELECT phase::text FROM fleet.transition WHERE run_id=$1 ORDER BY id")
            .bind(run.id)
            .fetch_all(&mut *a)
            .await?;
    assert_eq!(phases, ["Planning", "Review", "Building", "Complete"]);
    Ok(())
}

#[sqlx::test]
#[ignore = "requires PostgreSQL 18 DATABASE_URL with CREATEDB"]
async fn only_completed_releases_in_the_same_project_are_baselines(pool: PgPool) -> Result<()> {
    let mut c = pool.acquire().await?;
    let project = brief();
    let mut first = review(&mut c, &project).await?;
    let mut second = review(&mut c, &project).await?;
    assert!(
        create(&mut c, &project, Provider::OpenCode, "", Some(first.id))
            .await
            .is_err()
    );
    assert_eq!(latest(&mut c, project.project_id).await?, None);
    for plan in [&mut second, &mut first] {
        plan.phase = Phase::Building;
        let mut build = update(&mut c, plan, Phase::Review).await?;
        build.phase = Phase::Complete;
        update(&mut c, &build, Phase::Building).await?;
        assert_eq!(latest(&mut c, project.project_id).await?, Some(plan.id));
    }
    assert!(
        create(&mut c, &brief(), Provider::OpenCode, "", Some(first.id))
            .await
            .is_err()
    );
    let mut next = create(&mut c, &project, Provider::OpenCode, "Next", Some(first.id)).await?;
    assert_eq!(next.provider, Provider::OpenCode);
    next.baseline = Some(second.id);
    assert!(update(&mut c, &next, Phase::Planning).await.is_err());
    assert_eq!(get(&mut c, next.id).await?.baseline, Some(first.id));
    Ok(())
}

#[sqlx::test(migrations = false)]
#[ignore = "requires PostgreSQL 18 DATABASE_URL with CREATEDB"]
async fn canonical_schema_preserves_pending_reviews_and_caps_history(pool: PgPool) -> Result<()> {
    let mut c = pool.acquire().await?;
    sqlx::raw_sql(include_str!("../../db/terran_supremacy.sql"))
        .execute(&mut *c)
        .await?;
    let project = brief();
    let waiting = review(&mut c, &project).await?;
    let mut plan = create(&mut c, &project, Provider::OpenCode, "Plan", None).await?;
    plan.progress = "Planning".into();
    update(&mut c, &plan, Phase::Planning).await?;
    let mut approved = review(&mut c, &project).await?;
    approved.phase = Phase::Building;
    let build = update(&mut c, &approved, Phase::Review).await?;
    assert_eq!(active(&mut c).await?.len(), 3);
    recover(&mut c).await?;
    recover(&mut c).await?;
    assert_eq!(active(&mut c).await?, std::slice::from_ref(&waiting));
    assert_eq!(get(&mut c, plan.id).await?.phase, Phase::Failed);
    let interrupted = get(&mut c, build.id).await?;
    assert_eq!(interrupted.phase, Phase::Failed);
    assert_eq!(interrupted.approved_at, build.approved_at);

    // The published release will fall off the visible history. Both the
    // original proposal and one using this release must remain actionable.
    let mut tx = c.begin().await?;
    let mut published = review(&mut tx, &project).await?;
    published.phase = Phase::Building;
    published = update(&mut tx, &published, Phase::Review).await?;
    published.phase = Phase::Complete;
    update(&mut tx, &published, Phase::Building).await?;
    let mut fresh = create(&mut tx, &project, Provider::Codex, "", Some(published.id)).await?;
    fresh.phase = Phase::Review;
    fresh.documents = waiting.documents.clone();
    update(&mut tx, &fresh, Phase::Planning).await?;
    let mut last = None;
    for _ in 0..81 {
        let mut run = create(&mut tx, &project, Provider::OpenCode, "", None).await?;
        run.phase = Phase::Cancelled;
        last = Some(update(&mut tx, &run, Phase::Planning).await?);
        assert!(update(&mut tx, &run, Phase::Planning).await.is_err());
    }
    let history = list(&mut tx).await?;
    assert_eq!(history.len(), 82);
    assert_eq!(history.first(), last.as_ref());
    assert_eq!(history.last(), Some(&waiting));
    assert!(!history.iter().any(|r| r.id == build.id));
    assert!(!history.iter().any(|r| r.id == published.id));
    let stale: Vec<_> = listing(&mut tx)
        .await?
        .into_iter()
        .filter(|entry| entry.stale)
        .map(|entry| entry.run.id)
        .collect();
    assert_eq!(stale, [waiting.id]);
    tx.commit().await?;
    Ok(())
}
