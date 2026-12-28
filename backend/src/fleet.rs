//! The database serializes approval, cancellation and release publication.
//! Model turns never hold the editor lock. Each run owns its own cancellation
//! receiver so the rest of the workspace remains usable while a worker runs.
use crate::{assignment, preview, release, run_store as db, store};
use anyhow::{Context, Result, ensure};
use sqlx::{PgPool, Postgres, Transaction};
use station::{
    Id, Library,
    fleet::{Approval, Brief, Phase, RequestPlan, Run},
};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, Mutex},
};
use tokio::sync::{broadcast, mpsc, watch};

#[derive(Clone)]
pub struct Fleet {
    pub pool: PgPool,
    pub root: PathBuf,
    pub port: u16,
    pub changes: broadcast::Sender<&'static str>,
    running: Arc<Mutex<HashMap<Id, watch::Sender<bool>>>>,
}

impl Fleet {
    pub fn new(pool: PgPool, root: PathBuf, port: u16) -> Self {
        Self {
            pool,
            root,
            port,
            changes: broadcast::channel(32).0,
            running: Default::default(),
        }
    }
    async fn locked(&self) -> Result<Transaction<'_, Postgres>> {
        let mut tx = self.pool.begin().await?;
        store::lock(&mut tx).await?;
        Ok(tx)
    }
    pub async fn save(&self, library: &Library) -> Result<i64> {
        let mut tx = self.locked().await?;
        for run in db::active(&mut tx).await? {
            ensure!(
                run.brief.protected(library),
                "This edit changes an active assignment. Cancel it in Fleet before unlocking."
            );
        }
        let version = store::save(&mut tx, library).await?;
        tx.commit().await?;
        let _ = self.changes.send("library");
        Ok(version)
    }
    pub async fn request(&self, request: RequestPlan) -> Result<Run> {
        self.schedule(request, None).await
    }

    pub async fn replan(&self, id: Id, request: RequestPlan) -> Result<Run> {
        self.schedule(request, Some(id)).await
    }

    async fn schedule(&self, request: RequestPlan, replace: Option<Id>) -> Result<Run> {
        ensure!(
            request.instruction.len() <= 8192 && !request.instruction.contains('\0'),
            "Direction is too long or invalid"
        );
        let mut tx = self.locked().await?;
        let library = store::load(&mut tx).await?;
        ensure!(
            library.revision == request.revision,
            "Save your latest changes before planning."
        );
        let brief = Brief::capture(&library, request.diagram, &request.selection)
            .map_err(anyhow::Error::msg)?;
        let mut active = db::active(&mut tx).await?;
        let previous = if let Some(id) = replace {
            let index = active
                .iter()
                .position(|run| {
                    run.id == id && run.phase == Phase::Review && run.approved_at.is_none()
                })
                .context("Only a pending review can be replanned.")?;
            let old = active.swap_remove(index);
            ensure!(
                old.brief.diagram.id == brief.diagram.id
                    && old.brief.selection == brief.selection
                    && old.brief.protected(&library),
                "Replan the same locked diagram or selection."
            );
            Some(old)
        } else {
            None
        };
        ensure!(
            !active.iter().any(|r| r.brief.overlaps(&brief)),
            "This scope already has a pending assignment. Open Fleet to review it."
        );
        ensure!(
            active.iter().filter(|r| r.phase != Phase::Review).count() < 6,
            "Six agents are busy. Wait for a free session."
        );
        let baseline = db::latest(&mut tx, brief.project_id).await?;
        let run = db::create(
            &mut tx,
            &brief,
            request.provider,
            request.instruction.trim(),
            baseline,
        )
        .await?;
        // Approval takes the same library lock. Keep the review intact unless
        // its replacement and cancellation can commit together.
        if let Some(mut old) = previous {
            old.phase = Phase::Cancelled;
            old.progress = format!("Replaced by assignment {}", run.id);
            db::update(&mut tx, &old, Phase::Review).await?;
        }
        tx.commit().await?;
        self.launch(run.clone());
        Ok(run)
    }

    pub async fn approve(&self, approval: Approval) -> Result<Run> {
        let mut tx = self.locked().await?;
        let mut run = db::get(&mut tx, approval.id).await?;
        validate_approval(&run, &approval, &store::load(&mut tx).await?)?;
        let project = run.brief.project_id;
        ensure!(
            db::latest(&mut tx, project).await? == run.baseline,
            "A newer release is available. Replan against the latest code."
        );
        let active = db::active(&mut tx).await?;
        ensure!(
            !active
                .iter()
                .any(|r| r.brief.project_id == project && r.phase == Phase::Building),
            "A build is already in progress for this project."
        );
        run.phase = Phase::Building;
        run.progress = "Starting the approved implementation".into();
        let run = db::update(&mut tx, &run, Phase::Review).await?;
        tx.commit().await?;
        self.launch(run.clone());
        Ok(run)
    }
    pub async fn cancel(&self, id: Id) -> Result<Run> {
        let mut tx = self.locked().await?;
        let mut run = db::get(&mut tx, id).await?;
        let expected = run.phase;
        ensure!(expected.active(), "This assignment has already ended.");
        run.phase = Phase::Cancelled;
        run.progress = "Cancelled by the operator".into();
        let run = db::update(&mut tx, &run, expected).await?;
        tx.commit().await?;
        if let Some(cancel) = self.running.lock().unwrap().remove(&id) {
            let _ = cancel.send(true);
        }
        let _ = self.changes.send("fleet");
        Ok(run)
    }
    fn launch(&self, run: Run) {
        let (stop, mut stopped) = watch::channel(false);
        self.running.lock().unwrap().insert(run.id, stop.clone());
        let _ = self.changes.send("fleet");
        let fleet = self.clone();
        tokio::spawn(async move {
            let (progress, mut updates) = mpsc::unbounded_channel::<String>();
            // A late progress write can wait for publication's row lock. Keep
            // polling the worker while it waits, or neither can make progress.
            let report = async {
                let mut current = run.clone();
                while let Some(message) = updates.recv().await {
                    current.progress = message.chars().take(512).collect();
                    let _ = fleet.transition(&current, run.phase).await;
                }
                std::future::pending::<()>().await;
            };
            tokio::select! {
                _ = stopped.changed() => {},
                _ = report => unreachable!(),
                result = fleet.work(&run,progress) => {
                    if let Err(error) = result {
                        let mut failed = run.clone();
                        failed.phase = Phase::Failed;
                        failed.progress = error.to_string().chars().take(640).collect();
                        let _ = fleet.transition(&failed,run.phase).await;
                    }
                }
            }
            // A fast review may already have replaced this planning turn.
            let mut running = fleet.running.lock().unwrap();
            if running.get(&run.id).is_some_and(|s| s.same_channel(&stop)) {
                running.remove(&run.id);
            }
            let _ = fleet.changes.send("fleet");
        });
    }
    async fn transition(&self, run: &Run, expected: Phase) -> Result<()> {
        db::update(&mut *self.pool.acquire().await?, run, expected).await?;
        let _ = self.changes.send("fleet");
        Ok(())
    }
    async fn work(&self, initial: &Run, progress: mpsc::UnboundedSender<String>) -> Result<()> {
        let mut run = initial.clone();
        let project = run.brief.project_id;
        let id = run.id;
        let root = self.root.clone();
        let baseline = run.baseline;
        ensure!(
            db::get(&mut *self.pool.acquire().await?, id).await?.phase == run.phase,
            "Run cancelled"
        );
        let code = if let Some(previous) = baseline {
            let root = root.clone();
            tokio::task::spawn_blocking(move || release::source(&root, project, previous)).await??
        } else {
            vec![]
        };
        if run.phase == Phase::Planning {
            run.documents = Some(assignment::plan(&run, &code, progress).await?);
            run.phase = Phase::Review;
            run.progress = "Plan ready for your review".into();
            return self.transition(&run, Phase::Planning).await;
        }
        ensure!(
            run.phase == Phase::Building && run.approved_at.is_some() && run.documents.is_some(),
            "Implementation requires an approved proposal."
        );
        let output = assignment::implement(&run, &code, progress).await?;
        let mut tx = self.locked().await?;
        ensure!(
            db::get(&mut tx, id).await?.phase == Phase::Building,
            "Run cancelled"
        );
        ensure!(
            db::latest(&mut tx, project).await? == baseline,
            "The code baseline changed"
        );
        let docs = run
            .documents
            .clone()
            .context("Missing approval documents")?;
        run.progress = output["summary"]
            .as_str()
            .context("Missing change summary")?
            .chars()
            .take(4096)
            .collect();
        let dir = root.join(project.to_string()).join(id.to_string());
        run.files = tokio::task::spawn_blocking(move || {
            release::publish(&root, project, id, baseline, &output, &docs.sections())
        })
        .await??;
        run.directory = Some(dir.display().to_string());
        if dir.join("index.html").is_file() {
            run.preview = Some(preview::url(self.port, project, id));
        }
        run.phase = Phase::Complete;
        db::update(&mut tx, &run, Phase::Building).await?;
        tx.commit().await?;
        Ok(())
    }
}

fn validate_approval(run: &Run, approval: &Approval, library: &Library) -> Result<()> {
    ensure!(
        run.id == approval.id && run.phase == Phase::Review && run.approved_at.is_none(),
        "Only a pending proposal can be approved."
    );
    ensure!(
        run.documents.as_ref() == Some(&approval.documents) && approval.documents.valid(),
        "The proposal differs from the displayed documents. Reopen the review."
    );
    ensure!(
        run.brief.protected(library),
        "The locked design has changed. Request a new plan."
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use station::{Provider, examples, fleet::Documents};
    #[test]
    fn approval_is_bound_to_the_exact_document_set_and_graph() {
        let mut l = examples::library();
        let page = &mut l.projects[0].diagrams[0];
        page.locked = true;
        let id = page.id;
        let d = Documents {
            scope: "site".into(),
            specification: "feature".into(),
            plan: "step".into(),
            directives: "rules".into(),
            checks: "check".into(),
        };
        let mut r = Run {
            id: Id::now_v7(),
            provider: Provider::Codex,
            phase: Phase::Review,
            brief: Brief::capture(&l, id, &[]).unwrap(),
            instruction: String::new(),
            documents: Some(d.clone()),
            progress: String::new(),
            files: vec![],
            baseline: None,
            approved_at: None,
            created_at: String::new(),
            directory: None,
            preview: None,
        };
        let a = Approval {
            id: r.id,
            documents: d,
        };
        validate_approval(&r, &a, &l).unwrap();
        let mut wrong = a.clone();
        wrong.documents.checks.push('?');
        assert!(validate_approval(&r, &wrong, &l).is_err());
        r.phase = Phase::Building;
        assert!(validate_approval(&r, &a, &l).is_err());
        r.phase = Phase::Review;
        l.projects[0].diagrams[0].links.pop();
        assert!(validate_approval(&r, &a, &l).is_err());
    }
}
