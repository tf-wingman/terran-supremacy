mod observations;
use crate::worktree::{Change, Tree};
use anyhow::{Context, Result, ensure};
use sqlx::{PgPool, Postgres, pool::PoolConnection, types::Json};
use station::work::{Job, Phase, Report, Run, Status, Trial};
use std::path::{Path, PathBuf};

pub struct Store {
    db: PgPool,
    pub id: String,
    pub root: PathBuf,
    _lease: PoolConnection<Postgres>,
}

const SUMMARY: &str = "jsonb_build_object('id', id, 'scope',scope, 'job',request,
    'elapsed', greatest(0, floor(extract(epoch from coalesce(finished_at,now()) - created_at)))::bigint,
    'status',status, 'trial',request->'trial', 'files',paths, 'activity',activity, 'source',request->>'source')";
const RECORDS: &str = "FROM engineering.run WHERE workspace_id=$1::text::uuid";

// Old records may have arbitrary output, paths or shell commands in their
// activity field. Only pass facts from a closed vocabulary to the game.
#[derive(serde::Deserialize)]
struct StoredRun {
    #[serde(flatten)]
    run: Run,
    files: Vec<String>,
    activity: String,
}

impl StoredRun {
    fn public(self) -> Run {
        use station::project::Role;
        let mut r = self.run;
        if r.status == Status::Running {
            r.phase = phase(&self.activity);
        }
        let impact = &mut r.impact;
        for path in self.files {
            if let Some(role) = Role::ALL.into_iter().find(|role| role.owns(&path)) {
                if !impact.services.contains(&role) {
                    impact.services.push(role);
                }
            } else {
                impact.shared = true;
            }
            let leaf = path.rsplit('/').next().unwrap_or_default();
            impact.tests |= path
                .split('/')
                .any(|s| matches!(s, "checks" | "tests" | "test"))
                || leaf.contains(".test.")
                || leaf.starts_with("test_")
                || matches!(leaf, "unit.py" | "check.py");
            impact.upgrade |=
                path.starts_with("backend/db/migrations/") || path == "backend/db/upgrade.psql";
            impact.dependencies |= matches!(
                leaf,
                "package.json"
                    | "package-lock.json"
                    | "requirements.txt"
                    | "pyproject.toml"
                    | "Cargo.toml"
                    | "Cargo.lock"
            );
            impact.deployment |= leaf == "Dockerfile";
        }
        impact.services.sort_unstable();
        r
    }
}

fn phase(activity: &str) -> Option<Phase> {
    use Phase::*;
    Some(
        match activity.strip_prefix("Docker  /  ").unwrap_or(activity) {
            "List files" | "Search source" => Inspect,
            "Run isolated API tests" => CheckApi,
            "Run isolated worker tests" => CheckWorker,
            "Test public workflows through Web" => Public,
            "Test browser workflows" => Browser,
            "Compare schemas and run SQL tests" => CheckData,
            "Back up, rehearse and upgrade Postgres" => Upgrade,
            "Initialize PostgreSQL" | "Start Redis for local checks" => PrepareData,
            "Build and start the services" | "Check services" => Start,
            "Remove temporary test data and images" | "Reset test data" => Cleanup,
            "Read container logs" => Diagnostics,
            s if s.starts_with("Read ") || s.starts_with("No existing file") => Inspect,
            s if s.starts_with("Edit ") || s.starts_with("Write ") || s.starts_with("Remove ") => {
                Develop
            }
            s if s.starts_with("Build ") || s == "Check service images" || s.contains("  /  ") => {
                Package
            }
            _ => return None,
        },
    )
}

impl Store {
    pub async fn open(db: PgPool, slug: &str, root: &Path) -> Result<Self> {
        let path = root.to_str().context("Project path must be UTF-8")?;
        let mut lease = db.acquire().await?;
        lease.close_on_drop();
        let exclusive: bool = sqlx::query_scalar(
            "SELECT pg_try_advisory_lock(hashtextextended('terran.workbench.' || $1,0))",
        )
        .bind(path)
        .fetch_one(&mut *lease)
        .await?;
        ensure!(exclusive, "This workspace is open in another Terran server");
        let mut tx = db.begin().await?;
        sqlx::query(
            "INSERT INTO engineering.workspace(station_id,root)
            SELECT id,$2 FROM orbit.station WHERE slug=$1 AND snapshot ? 'project'
            ON CONFLICT(station_id) DO NOTHING",
        )
        .bind(slug)
        .bind(path)
        .execute(&mut *tx)
        .await?;
        let (id, Json(tree)) = sqlx::query_as::<_, (String, Json<Tree>)>(
            "SELECT w.id::text,w.files FROM engineering.workspace w JOIN orbit.station s
            ON s.id=w.station_id WHERE s.slug=$1 AND w.root=$2",
        )
        .bind(slug)
        .bind(path)
        .fetch_optional(&mut *tx)
        .await?
        .context("Use a new station name for a new project directory")?;
        tree.verify(root)?;
        sqlx::query("UPDATE engineering.run SET status='Failed',activity='Interrupted',
            message='Server stopped during this run. Check the stack and retry.',
            finished_at=now(),updated_at=now() WHERE workspace_id=$1::text::uuid AND status='Running'")
            .bind(&id).execute(&mut *tx).await?;
        tx.commit().await?;
        Ok(Self {
            db,
            id,
            root: root.to_path_buf(),
            _lease: lease,
        })
    }

    pub async fn database_key(&self) -> Result<String> {
        Ok(sqlx::query_scalar(
            "SELECT database_key::text FROM engineering.workspace WHERE id=$1::text::uuid",
        )
        .bind(&self.id)
        .fetch_one(&self.db)
        .await?)
    }

    pub async fn tree(&self) -> Result<Tree> {
        Ok(sqlx::query_scalar::<_, Json<Tree>>(
            "SELECT files FROM engineering.workspace WHERE id=$1::text::uuid",
        )
        .bind(&self.id)
        .fetch_one(&self.db)
        .await?
        .0)
    }

    pub async fn history(&self) -> Result<Vec<Run>> {
        let rows = sqlx::query_scalar::<_, Json<StoredRun>>(&format!(
            // Keep a bounded activity feed without losing outstanding decisions,
            // their evidence or the most recent release and trial events.
            "WITH events AS (
                SELECT id,status,request->>'task' AS task,request->'trial'->>'proposal' AS proposal
                {RECORDS}
            ), visible AS (
                (SELECT id FROM events ORDER BY id DESC LIMIT 80)
                UNION ALL SELECT id FROM events WHERE status IN ('Proposed','Running')
                UNION ALL (SELECT id FROM events WHERE task IN ('Build','Upgrade','Stop','Discard') ORDER BY id DESC LIMIT 1)
                UNION ALL (SELECT id FROM events WHERE task IN ('TryApp','EndTrial','Discard') ORDER BY id DESC LIMIT 1)
                UNION ALL (SELECT id FROM events WHERE (task='Test' AND proposal IS NULL)
                    OR (task='Discard' AND status='Succeeded') ORDER BY id DESC LIMIT 1)
                UNION ALL (SELECT DISTINCT ON (proposal,task) id FROM events
                    WHERE proposal IN (SELECT id::text FROM events WHERE status='Proposed')
                      AND task NOT IN ('Repair','Implement')
                    ORDER BY proposal,task,id DESC)
            )
            SELECT {SUMMARY} {RECORDS} AND id IN (SELECT id FROM visible) ORDER BY id DESC"
        ))
        .bind(&self.id)
        .fetch_all(&self.db)
        .await?;
        Ok(rows.into_iter().map(|r| r.0.public()).collect())
    }

    pub async fn report(&self, key: &str) -> Result<Report> {
        let (Json(row), header) = sqlx::query_as::<_, (Json<StoredRun>, String)>(&format!(
            "SELECT {SUMMARY}, left(message, 24000) {RECORDS} AND id::text=$2"
        ))
        .bind(&self.id)
        .bind(key)
        .fetch_one(&self.db)
        .await?;
        let run = row.public();
        let checks = super::checks::checks(run.job.task, run.status, &header);
        let card = if run.job.task.agent()
            && matches!(
                run.status,
                Status::Succeeded | Status::Proposed | Status::Applied | Status::Rejected
            ) {
            station::work::briefing::Card::from_reply(&header)
        } else {
            None
        };
        Ok(Report { run, checks, card })
    }

    /// Research is attached explicitly. Never turn a speculative finding into
    /// a standing requirement or an automatic repair instruction.
    pub async fn research(&self, key: &str) -> Result<String> {
        let (revision, source, body) = sqlx::query_as::<_, (i64, String, String)>(
            "SELECT revision, request->>'source', message FROM engineering.run
             WHERE workspace_id=$1::text::uuid AND id::text=$2
               AND request->>'task'='Research' AND status='Succeeded'
               AND created_at > COALESCE(
                 (SELECT max(created_at) FROM engineering.run WHERE workspace_id=$1::text::uuid
                  AND request->>'task'='Discard' AND status='Succeeded'), '-infinity')",
        )
        .bind(&self.id)
        .bind(key)
        .fetch_optional(&self.db)
        .await?
        .context("Select a completed research report from this build")?;
        ensure!(!body.trim().is_empty(), "Research report is empty");
        Ok(format!(
            "Research / R{revision} / source {source} / run {key}\n{body}"
        ))
    }

    pub async fn diagnostics(&self, selected: Option<&str>) -> Result<String> {
        let rows = sqlx::query_as::<_, (String,String)>(
            "SELECT concat(request->>'task',' / R',revision,' / ',status,' / source ',coalesce(request->>'source','unknown'),' / run ',id),right(message,CASE WHEN $2::text IS NULL THEN 6500 ELSE 16384 END) FROM engineering.run
            WHERE workspace_id=$1::text::uuid AND request->>'task' IN
              ('Build','Images','Test','TestSchema','TestApi','TestWorker','TestPublic','Browser','Review','Logs','Upgrade','TryApp')
            AND (($2::text IS NULL AND NOT (request ? 'trial')) OR id::text=$2)
            AND finished_at IS NOT NULL AND created_at > COALESCE(
                (SELECT max(created_at) FROM engineering.run WHERE workspace_id=$1::text::uuid AND request->>'task'='Discard' AND status='Succeeded'), '-infinity')
            ORDER BY id DESC LIMIT 3"
        ).bind(&self.id).bind(selected).fetch_all(&self.db).await?;
        ensure!(
            selected.is_none() || rows.len() == 1,
            "That report is unavailable in the current project. Select another check."
        );
        Ok(rows
            .into_iter()
            .map(|(a, b)| format!("{a}\n{b}"))
            .collect::<Vec<_>>()
            .join("\n\n"))
    }

    pub async fn candidate_checks(&self, proposal: &str, source: &str) -> Result<String> {
        let latest = sqlx::query_scalar::<_, String>(
            "SELECT id::text FROM engineering.run WHERE workspace_id=$1::text::uuid
             AND request->'trial'->>'proposal'=$2 AND request->>'task' IN
             ('Test','TestSchema','TestApi','TestWorker','TestPublic','Browser','Images')
             AND request->>'source'=$3 AND status IN ('Succeeded','Failed')
             ORDER BY id DESC LIMIT 1",
        )
        .bind(&self.id)
        .bind(proposal)
        .bind(source)
        .fetch_optional(&self.db)
        .await?;
        match latest {
            Some(check) => self.diagnostics(Some(&check)).await,
            None => Ok(String::new()),
        }
    }

    /// Materialize a pending proposal only in memory. This uses exactly the
    /// conflict detection and bounds used by publish, without touching disk.
    pub async fn candidate(&self, key: &str, approved: &Tree) -> Result<(String, Tree)> {
        let (scope, Json(changes)) = sqlx::query_as::<_, (String, Json<Vec<Change>>)>(
            "SELECT scope,patch FROM engineering.run
             WHERE workspace_id=$1::text::uuid AND id::text=$2 AND status='Proposed'",
        )
        .bind(&self.id)
        .bind(key)
        .fetch_optional(&self.db)
        .await?
        .context("Choose a pending proposal")?;
        ensure!(!changes.is_empty(), "This proposal is no longer available");
        Ok((scope, approved.merge(&changes)?))
    }

    pub async fn revision(
        &self,
        report: &str,
        job: &Job,
        approved: &Tree,
    ) -> Result<(Trial, Tree)> {
        use station::work::Task;
        let reviewed = self.report(report).await?.run;
        ensure!(
            reviewed.job.task.accepts_proposal()
                && matches!(reviewed.status, Status::Succeeded | Status::Failed)
                && job.task == Task::Repair,
            "Choose a completed proposal review or test"
        );
        let mut trial = reviewed.trial.context("Select a proposal report")?;
        let owner = self.report(&trial.proposal).await?.run.job;
        ensure!(
            matches!(owner.task, Task::Implement | Task::Repair),
            "Use the original planning or foundation action for this proposal"
        );
        ensure!(
            owner.subject == job.subject && owner.module == job.module && owner.route == job.route,
            "Revise with the original team"
        );
        let (_, candidate) = self.candidate(&trial.proposal, approved).await?;
        trial.base = approved.fingerprint();
        Ok((trial, candidate))
    }

    pub async fn begin(
        &self,
        job: &Job,
        scope: &str,
        prompt: &str,
        source: &str,
        trial: Option<Trial>,
    ) -> Result<String> {
        let mut request = serde_json::to_value(job)?;
        request["source"] = source.into();
        if let Some(trial) = trial {
            request["trial"] = serde_json::to_value(trial)?;
        }
        Ok(sqlx::query_scalar(
            "INSERT INTO engineering.run(workspace_id,revision,request,scope,status,activity,prompt)
             VALUES($1::text::uuid,$2,$3,$4,'Running','Starting',$5) RETURNING id::text"
        ).bind(&self.id).bind(job.revision).bind(Json(request)).bind(scope).bind(prompt)
            .fetch_one(&self.db).await?)
    }

    pub async fn progress(&self, key: &str, activity: &str) -> Result<()> {
        sqlx::query(
            "UPDATE engineering.run SET activity=$3,updated_at=now()
            WHERE workspace_id=$1::text::uuid AND id::text=$2 AND status='Running'",
        )
        .bind(&self.id)
        .bind(key)
        .bind(activity)
        .execute(&self.db)
        .await?;
        Ok(())
    }

    pub async fn finish(
        &self,
        key: &str,
        status: Status,
        message: &str,
        changes: &[Change],
    ) -> Result<()> {
        let paths = changes.iter().map(|c| &c.path).collect::<Vec<_>>();
        let activity = status.name();
        let updated = sqlx::query(
            "UPDATE engineering.run SET status=$3,activity=left($4,180),message=$5,
            paths=$6,patch=$7,updated_at=now(),finished_at=now()
            WHERE workspace_id=$1::text::uuid AND id::text=$2 AND status='Running'",
        )
        .bind(&self.id)
        .bind(key)
        .bind(format!("{status:?}"))
        .bind(activity)
        .bind(message)
        .bind(Json(paths))
        .bind(Json(changes))
        .execute(&self.db)
        .await?;
        ensure!(updated.rows_affected() == 1, "Run already ended");
        Ok(())
    }

    pub async fn reject(&self, key: &str) -> Result<()> {
        let updated = sqlx::query("UPDATE engineering.run SET status='Rejected',decided_at=now(),
            updated_at=now(),patch='[]' WHERE workspace_id=$1::text::uuid AND id::text=$2 AND status='Proposed'")
            .bind(&self.id).bind(key).execute(&self.db).await?;
        ensure!(updated.rows_affected() == 1, "Proposal already decided");
        Ok(())
    }

    /// The caller serializes changes with build and discard operations.
    /// Discard drops all source snapshots but retains the experiment's run log.
    pub async fn publish(&self, proposal: Option<&str>) -> Result<()> {
        let mut tx = self.db.begin().await?;
        let Json(tree) = sqlx::query_scalar::<_, Json<Tree>>(
            "SELECT files FROM engineering.workspace WHERE id=$1::text::uuid FOR UPDATE",
        )
        .bind(&self.id)
        .fetch_one(&mut *tx)
        .await?;
        let next = if let Some(key) = proposal {
            let Json(delta) = sqlx::query_scalar::<_,Json<Vec<Change>>>(
                "UPDATE engineering.run SET status='Applied',decided_at=now(),updated_at=now()
                WHERE workspace_id=$1::text::uuid AND id::text=$2 AND status='Proposed' RETURNING patch"
            ).bind(&self.id).bind(key).fetch_optional(&mut *tx).await?.context("Proposal already decided")?;
            let merged = tree.merge(&delta)?;
            // Only accepting the revision retires earlier drafts. A failed
            // run, a rejected revision or a conflict must leave them intact.
            sqlx::query(
                "WITH RECURSIVE replaced(id) AS (
                    SELECT request->'trial'->>'proposal' FROM engineering.run
                    WHERE workspace_id=$1::text::uuid AND id::text=$2 AND request->>'task'='Repair'
                    UNION
                    SELECT r.request->'trial'->>'proposal' FROM engineering.run r
                    JOIN replaced p ON p.id=r.id::text
                    WHERE r.workspace_id=$1::text::uuid AND r.request->>'task'='Repair'
                )
                UPDATE engineering.run SET status='Rejected',decided_at=now(),updated_at=now(),patch='[]'
                WHERE workspace_id=$1::text::uuid AND status='Proposed' AND id::text IN (SELECT id FROM replaced)",
            )
            .bind(&self.id)
            .bind(key)
            .execute(&mut *tx)
            .await?;
            merged
        } else {
            sqlx::query(
                "UPDATE engineering.run SET patch='[]',updated_at=now(),
                status=CASE WHEN status='Proposed' THEN 'Rejected' ELSE status END
                WHERE workspace_id=$1::text::uuid AND patch<>'[]'",
            )
            .bind(&self.id)
            .execute(&mut *tx)
            .await?;
            Tree::default()
        };
        sqlx::query(
            "UPDATE engineering.workspace SET files=$2,updated_at=now() WHERE id=$1::text::uuid",
        )
        .bind(&self.id)
        .bind(Json(&next))
        .execute(&mut *tx)
        .await?;
        let switch = tree.replace(&self.root, &next)?;
        tx.commit().await?;
        switch.commit();
        Ok(())
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use station::{Station, work::Task};
    #[test]
    fn existing_activity_and_paths_become_service_facts_only() -> Result<()> {
        use station::project::Role;
        let mut row = serde_json::json!({
            "id":"sample", "scope":"Web", "status":"Running",
            "job":{"revision":4, "task":"Repair","subject":1,"model":"demo","effort":"medium"},
            "activity":"Read frontend/private.ts",
            "files":["frontend/checks/private.ts","backend/db/upgrade.psql",
                     "worker/requirements.txt","worker/Dockerfile","CONTRACT.md"]
        });
        let public = |v| serde_json::from_value::<StoredRun>(v).unwrap().public();
        let r = public(row.clone());
        assert_eq!(r.phase, Some(Phase::Inspect));
        assert_eq!(r.impact.services, [Role::Web, Role::Postgres, Role::Worker]);
        assert!(r.impact.shared && r.impact.upgrade && r.impact.dependencies);
        assert!(r.impact.tests && r.impact.deployment);
        let wire = serde_json::to_string(&r)?;
        for hidden in [
            "private",
            "requirements.txt",
            "CONTRACT.md",
            "Dockerfile",
            "upgrade.psql",
        ] {
            assert!(!wire.contains(hidden));
        }
        row["status"] = "Proposed".into();
        row["activity"] = "Write private details".into();
        assert_eq!(public(row).phase, None);
        Ok(())
    }
    #[tokio::test]
    #[ignore = "Requires a disposable PostgreSQL 18 database in TERRAN_TEST_DATABASE_URL"]
    async fn pending_changes_survive_review_and_can_be_discarded() -> Result<()> {
        let db = PgPool::connect(&std::env::var("TERRAN_TEST_DATABASE_URL")?).await?;
        sqlx::migrate!().run(&db).await?;
        let tmp = tempfile::tempdir()?;
        let root = tmp.path().join("test");
        std::fs::create_dir(&root)?;
        sqlx::query("INSERT INTO orbit.station(slug,snapshot) VALUES('fixture',$1)")
            .bind(Json(Station::workspace()))
            .execute(&db)
            .await?;
        let store = Store::open(db.clone(), "fixture", &root).await?;
        assert!(Store::open(db, "fixture", &root).await.is_err());
        let job = Job {
            revision: 0,
            task: Task::Implement,
            subject: None,
            route: None,
            module: None,
            model: "fixture".into(),
            effort: "medium".into(),
        };
        let source = Tree::default().fingerprint();
        let id = store
            .begin(&job, "Project", "Test note", &source, None)
            .await?;
        sqlx::query("UPDATE engineering.run SET created_at=created_at-interval '65 seconds' WHERE id::text=$1")
            .bind(&id).execute(&store.db).await?;
        assert!(store.history().await?[0].elapsed >= 65);
        assert_eq!(store.report(&id).await?.run.source, Some(source));
        let mut tree = store.tree().await?;
        tree.set("demo.txt", Some("example".into()))?;
        store
            .finish(
                &id,
                Status::Proposed,
                r#"{"card":{"advice":"TestFirst","coverage":"Expanded","findings":[],"teams":["Web"]},"handoff":"Check this"}"#,
                &Tree::default().changes(&tree),
            )
            .await?;
        assert_eq!(store.history().await?[0].status, Status::Proposed);
        let report = store.report(&id).await?;
        let public = serde_json::to_string(&report)?;
        assert!(report.run.impact.shared);
        assert_eq!(
            report.card.unwrap().coverage,
            station::work::briefing::Coverage::Expanded
        );
        for private in [
            "demo.txt",
            "example",
            "Test note",
            "Check this",
            "diff",
            "prompt",
            "sections",
        ] {
            assert!(!public.contains(private), "{private}");
        }
        let (owner, candidate) = store.candidate(&id, &store.tree().await?).await?;
        assert_eq!(owner, "Project");
        assert_eq!(candidate, tree);
        assert!(store.candidate(&id, &candidate).await.is_err());
        assert_eq!(store.tree().await?, Tree::default());
        assert!(!root.join("demo.txt").exists());
        let trial = Trial {
            proposal: id.clone(),
            base: Tree::default().fingerprint(),
        };
        let test = Job {
            task: Task::Test,
            ..job.clone()
        };
        let test_id = store
            .begin(&test, &owner, "", &candidate.fingerprint(), Some(trial))
            .await?;
        let run = store.report(&test_id).await?.run;
        assert_eq!(run.source, Some(candidate.fingerprint()));
        assert_eq!(run.trial.unwrap().proposal, id);
        store
            .finish(
                &test_id,
                Status::Succeeded,
                "Checks passed on a fresh Docker stack\nSQL",
                &[],
            )
            .await?;
        let stamp = candidate.fingerprint();
        assert!(store.candidate_checks(&id, &stamp).await?.contains("SQL"));
        assert!(store.candidate_checks(&test_id, &stamp).await?.is_empty());
        assert!(store.candidate_checks(&id, "earlier").await?.is_empty());
        let mut repair = Job {
            task: Task::Repair,
            ..job.clone()
        };
        let base = Tree::default();
        for task in [Task::Browser, Task::TryApp] {
            let trial = Trial {
                proposal: id.clone(),
                base: base.fingerprint(),
            };
            let check = Job {
                task,
                ..job.clone()
            };
            let run = store.begin(&check, &owner, "", &stamp, Some(trial)).await?;
            store.finish(&run, Status::Failed, task.name(), &[]).await?;
            let (_, draft) = store.revision(&run, &repair, &base).await?;
            assert_eq!(draft, candidate);
            assert!(store.diagnostics(Some(&run)).await?.contains(task.name()));
            assert!(
                store
                    .candidate_checks(&id, &stamp)
                    .await?
                    .contains(Task::Browser.name())
            );
        }
        let (_, draft) = store.revision(&test_id, &repair, &base).await?;
        assert_eq!(candidate, draft);
        repair.subject = Some(3);
        assert!(store.revision(&test_id, &repair, &base).await.is_err());
        repair.subject = None;
        assert!(store.revision(&id, &repair, &base).await.is_err());
        // Revisions chain without changing either the approved snapshot or
        // any other proposal until a player accepts a replacement.
        let make = async |task: Job, parent: Option<String>| {
            let trial = parent.map(|proposal| Trial {
                proposal,
                base: base.fingerprint(),
            });
            let key = store.begin(&task, &owner, "", &stamp, trial).await?;
            let mut next = Tree::default();
            next.set("extra.txt", Some(key.clone()))?;
            store
                .finish(&key, Status::Proposed, "ok", &base.changes(&next))
                .await?;
            Result::<String>::Ok(key)
        };
        let first = make(job.clone(), None).await?;
        let second = make(repair.clone(), Some(first.clone())).await?;
        let third = make(repair.clone(), Some(second.clone())).await?;
        let rejected = make(repair, Some(third.clone())).await?;
        store.reject(&rejected).await?;
        assert_eq!(store.report(&third).await?.run.status, Status::Proposed);
        assert_eq!(store.report(&first).await?.run.status, Status::Proposed);
        assert_eq!(store.tree().await?, base);
        store.publish(Some(&third)).await?;
        assert_eq!(store.report(&first).await?.run.status, Status::Rejected);
        assert_eq!(store.report(&second).await?.run.status, Status::Rejected);
        assert_eq!(store.report(&third).await?.run.status, Status::Applied);
        assert_eq!(store.report(&id).await?.run.status, Status::Proposed);
        store.publish(Some(&id)).await?;
        assert!(store.candidate(&id, &Tree::default()).await.is_err());
        assert!(store.publish(Some(&id)).await.is_err());
        assert_eq!(std::fs::read_to_string(root.join("demo.txt"))?, "example");
        store.publish(None).await?;
        assert_eq!(store.report(&id).await?.run.status, Status::Applied);
        assert_eq!(store.tree().await?, Tree::default());
        assert!(!root.join("demo.txt").exists());
        let history = store.history().await?;
        assert_eq!(
            history.iter().find(|r| r.id == test_id).unwrap().status,
            Status::Succeeded
        );
        assert_eq!(
            history.iter().find(|r| r.id == id).unwrap().status,
            Status::Applied
        );
        assert!(store.diagnostics(Some(&test_id)).await?.contains("SQL"));
        assert!(store.diagnostics(None).await?.is_empty());
        assert!(store.diagnostics(Some(&id)).await.is_err());
        let mut job = job;
        job.task = Task::Images;
        let input = tree.fingerprint();
        let check = store.begin(&job, "Project", "", &input, None).await?;
        assert!(store.diagnostics(Some(&check)).await.is_err());
        store
            .finish(&check, Status::Failed, "compiler report", &[])
            .await?;
        for task in [
            Task::Test,
            Task::Browser,
            Task::TestSchema,
            Task::TestApi,
            Task::TestWorker,
            Task::TestPublic,
        ] {
            job.task = task;
            let key = store.begin(&job, "Project", "", &input, None).await?;
            store
                .finish(&key, Status::Failed, "different test", &[])
                .await?;
            assert!(
                store
                    .diagnostics(Some(&key))
                    .await?
                    .contains("different test")
            );
        }
        assert!(!store.diagnostics(None).await?.contains("compiler report"));
        let attached = store.diagnostics(Some(&check)).await?;
        assert!(
            attached.contains("compiler report")
                && attached.contains(&input)
                && !attached.contains("different test")
        );
        assert!(store.research(&check).await.is_err());
        job.task = Task::Research;
        let research = store
            .begin(&job, "Project", "Compare options", &input, None)
            .await?;
        assert!(store.research(&research).await.is_err());
        store
            .finish(&research, Status::Succeeded, "Owner plan", &[])
            .await?;
        let brief = store.research(&research).await?;
        assert!(brief.contains("Owner plan") && brief.contains(&input));
        assert!(store.diagnostics(Some(&research)).await.is_err());
        assert!(!store.diagnostics(None).await?.contains("Owner plan"));
        job.task = Task::Discard;
        let discard = store.begin(&job, "Project", "", &input, None).await?;
        store
            .finish(&discard, Status::Succeeded, "Reset", &[])
            .await?;
        assert!(store.diagnostics(Some(&check)).await.is_err());
        assert!(store.research(&research).await.is_err());

        let mut pins = Vec::new();
        let mut parent = None;
        for (task, status) in [
            (Task::Build, Status::Succeeded),
            (Task::Test, Status::Succeeded),
            (Task::TryApp, Status::Succeeded),
            (Task::Implement, Status::Proposed),
            (Task::Test, Status::Failed),
            (Task::Browser, Status::Succeeded),
            (Task::Review, Status::Running),
        ] {
            job.task = task;
            let key = store
                .begin(&job, "Project", "", &input, parent.clone())
                .await?;
            if status != Status::Running {
                store.finish(&key, status, "", &[]).await?;
            }
            if status == Status::Proposed {
                parent = Some(Trial {
                    proposal: key.clone(),
                    base: input.clone(),
                });
            }
            pins.push(key);
        }
        job.task = Task::Research;
        sqlx::query(
            "INSERT INTO engineering.run(workspace_id,revision,request,scope,status)
            SELECT $1::text::uuid,0,$2,'Project','Succeeded' FROM generate_series(1,100)",
        )
        .bind(&store.id)
        .bind(Json(&job))
        .execute(&store.db)
        .await?;
        let rows = store.history().await?;
        assert_eq!(rows.len(), 80 + pins.len());
        assert!(rows[..80].iter().all(|r| r.job.task == Task::Research));
        assert!(rows[80..].iter().rev().map(|r| &r.id).eq(pins.iter()));
        Ok(())
    }
}
