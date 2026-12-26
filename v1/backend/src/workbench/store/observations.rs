//! Keep manual browser observations in the IDE. Never read a browser profile,
//! contact the product, or change the architecture revision to record a verdict.
use super::Store;
use anyhow::{Context, Result, ensure};
use sha2::{Digest, Sha256};
use sqlx::types::Json;
use station::{
    Station,
    project::Specification,
    work::{
        Board,
        playtest::{Mark, Observation, Site, Verdict},
    },
};
use std::collections::HashMap;

const STALE: &str = "Browser review changed. Check the version and rule again.";

// A spoken rule can move when earlier sections grow. Match by its owner,
// exact text and occurrence within that owner. A wording change starts fresh.
fn rule_keys(city: &Station) -> Vec<Vec<u8>> {
    let spec = Specification::read(city);
    let mut keys = Vec::with_capacity(spec.rule_count);
    for section in &spec.sections {
        let mut repeats = HashMap::new();
        for text in &section.rules {
            let occurrence = repeats.entry(text).or_insert(0usize);
            let value =
                serde_json::to_vec(&(&section.scope, text, *occurrence)).expect("rule identity");
            keys.push(Sha256::digest(value).to_vec());
            *occurrence += 1;
        }
    }
    keys
}

impl Store {
    pub async fn observations(&self, board: &Board) -> Result<Vec<Observation>> {
        let sites: Vec<_> = [Site::Preview, Site::Trial]
            .into_iter()
            .filter_map(|s| s.deployment(board).map(|r| r.id.as_str()))
            .collect();
        if sites.is_empty() {
            return Ok(vec![]);
        }
        let rows = sqlx::query_as::<_, (String, Vec<u8>, Json<Verdict>)>(
            "SELECT run_id::text,rule_key,to_jsonb(verdict)
             FROM engineering.observation
             WHERE run_id=ANY($1::text[]::uuid[]) AND deleted_at IS NULL",
        )
        .bind(sites)
        .fetch_all(&self.db)
        .await?;
        if rows.is_empty() {
            return Ok(vec![]);
        }
        let city = sqlx::query_scalar::<_, Json<Station>>(
            "SELECT s.snapshot FROM orbit.station s JOIN engineering.workspace w
             ON w.station_id=s.id WHERE w.id=$1::text::uuid",
        )
        .bind(&self.id)
        .fetch_one(&self.db)
        .await?
        .0;
        let by_key: HashMap<_, _> = rule_keys(&city)
            .into_iter()
            .enumerate()
            .map(|(i, key)| (key, i))
            .collect();
        Ok(rows
            .into_iter()
            .filter_map(|(run, key, Json(verdict))| {
                Some(Observation {
                    run,
                    revision: city.revision,
                    rule: *by_key.get(&key)?,
                    verdict,
                })
            })
            .collect())
    }

    pub async fn mark(&self, change: Mark) -> Result<()> {
        let mut tx = self.db.begin().await?;
        // Serialize marks with graph edits, new deployments and other clients.
        let city = sqlx::query_scalar::<_, Json<Station>>(
            "SELECT s.snapshot FROM orbit.station s JOIN engineering.workspace w ON w.station_id=s.id
             WHERE w.id=$1::text::uuid FOR SHARE OF s FOR UPDATE OF w"
        ).bind(&self.id).fetch_one(&mut *tx).await?.0;
        ensure!(city.revision == change.revision, STALE);
        let keys = rule_keys(&city);
        let key = keys.get(change.rule).context(STALE)?;
        let tasks: &[&str] = match change.site {
            Site::Preview => &["Build", "Upgrade", "Stop", "Discard"],
            Site::Trial => &["TryApp", "EndTrial", "Discard"],
        };
        let (id, task, status) = sqlx::query_as::<_, (String, String, String)>(
            "SELECT id::text,request->>'task',status FROM engineering.run
             WHERE workspace_id=$1::text::uuid AND request->>'task'=ANY($2)
             ORDER BY id DESC LIMIT 1 FOR SHARE",
        )
        .bind(&self.id)
        .bind(tasks)
        .fetch_optional(&mut *tx)
        .await?
        .context(STALE)?;
        ensure!(
            change.run == id
                && status == "Succeeded"
                && matches!(task.as_str(), "Build" | "Upgrade" | "TryApp"),
            STALE
        );
        let previous = sqlx::query_scalar::<_, Json<Verdict>>(
            "SELECT to_jsonb(verdict) FROM engineering.observation
             WHERE run_id=$1::text::uuid AND rule_key=$2 AND deleted_at IS NULL",
        )
        .bind(&id)
        .bind(key)
        .fetch_optional(&mut *tx)
        .await?;
        ensure!(change.expected == previous.map(|x| x.0), STALE);
        if let Some(verdict) = change.verdict {
            sqlx::query(
                "INSERT INTO engineering.observation(run_id,rule_key,verdict)
                 VALUES ($1::text::uuid,$2,$3)
                 ON CONFLICT (run_id,rule_key) DO UPDATE
                 SET verdict=excluded.verdict,updated_at=now(),deleted_at=NULL",
            )
            .bind(&id)
            .bind(key)
            .bind(match verdict {
                Verdict::Works => "Works",
                Verdict::Issue => "Issue",
            })
            .execute(&mut *tx)
            .await?;
        } else {
            sqlx::query(
                "UPDATE engineering.observation SET updated_at=now(),deleted_at=now()
                 WHERE run_id=$1::text::uuid AND rule_key=$2 AND deleted_at IS NULL",
            )
            .bind(&id)
            .bind(key)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use station::{
        Command, Edit,
        project::Role,
        work::{Job, Status, Task},
    };
    fn add(city: &mut Station, edit: Edit) {
        city.apply(Command {
            revision: city.revision,
            edit,
        })
        .unwrap();
    }
    #[test]
    fn marks_follow_the_rule_through_insertions_but_do_not_cross_owners_or_text() {
        let mut city = Station::workspace();
        add(&mut city, Edit::Dock(Role::Web));
        add(&mut city, Edit::Requirement(Some(1), "Show name".into()));
        let first = rule_keys(&city).remove(0);
        add(&mut city, Edit::Requirement(None, "Show name".into()));
        let keys = rule_keys(&city);
        assert_ne!(keys[0], first);
        assert_eq!(keys[1], first);
        city.project.as_mut().unwrap().requirements[0] = "Show title".into();
        assert_ne!(rule_keys(&city)[0], keys[0]);
    }

    #[tokio::test]
    #[ignore = "Requires a disposable PostgreSQL 18 database in TERRAN_TEST_DATABASE_URL"]
    async fn browser_marks_follow_one_deployment_and_reject_stale_input() -> Result<()> {
        let db = sqlx::PgPool::connect(&std::env::var("TERRAN_TEST_DATABASE_URL")?).await?;
        sqlx::migrate!().run(&db).await?;
        let tmp = tempfile::tempdir()?;
        let mut city = Station::workspace();
        add(&mut city, Edit::Requirement(None, "Reopen my draft".into()));
        sqlx::query(
            "INSERT INTO orbit.station(slug,snapshot,revision) VALUES ('observations',$1,$2)",
        )
        .bind(Json(&city))
        .bind(city.revision)
        .execute(&db)
        .await?;
        let store = Store::open(db, "observations", tmp.path()).await?;
        let mut job = Job {
            task: Task::Build,
            revision: city.revision,
            subject: None,
            module: None,
            route: None,
            model: String::new(),
            effort: String::new(),
        };
        let id = store.begin(&job, "Preview", "", "version", None).await?;
        let mut mark = Mark {
            site: Site::Preview,
            run: id.clone(),
            revision: city.revision,
            rule: 0,
            expected: None,
            verdict: Some(Verdict::Works),
        };
        assert!(store.mark(mark.clone()).await.is_err());
        store.finish(&id, Status::Succeeded, "", &[]).await?;
        store.mark(mark.clone()).await?;
        assert!(store.mark(mark.clone()).await.is_err());
        let board = Board {
            runs: store.history().await?,
            ..Board::default()
        };
        assert_eq!(store.observations(&board).await?[0].verdict, Verdict::Works);
        mark.expected = Some(Verdict::Works);
        mark.verdict = Some(Verdict::Issue);
        store.mark(mark.clone()).await?;
        assert_eq!(store.observations(&board).await?[0].verdict, Verdict::Issue);
        mark.expected = Some(Verdict::Issue);
        mark.verdict = None;
        store.mark(mark.clone()).await?;
        assert!(store.observations(&board).await?.is_empty());
        mark.expected = None;
        mark.verdict = Some(Verdict::Works);
        store.mark(mark.clone()).await?;
        mark.expected = Some(Verdict::Works);
        for invalid in [
            Mark {
                site: Site::Trial,
                ..mark.clone()
            },
            Mark {
                revision: 0,
                ..mark.clone()
            },
            Mark {
                rule: 5,
                ..mark.clone()
            },
        ] {
            assert!(store.mark(invalid).await.is_err());
        }
        job.task = Task::Stop;
        store.begin(&job, "Stop", "", "version", None).await?;
        assert!(store.mark(mark).await.is_err());
        let board = Board {
            runs: store.history().await?,
            ..Board::default()
        };
        assert!(store.observations(&board).await?.is_empty());
        Ok(())
    }
}
