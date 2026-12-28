//! Persistence for the fleet. The caller holds the design library lock while
//! comparing a run with the current editor state or choosing a release baseline.
use anyhow::{Context, Result, ensure};
use sqlx::{PgConnection, types::Json};
use station::{
    Id, Provider,
    fleet::{Brief, Phase, Run},
};

// JSON is the shared Rust representation. SQL keeps the five approved sections
// as typed columns. RETURNING uses the same projection as every read so a
// caller always gets PostgreSQL's timestamps, including after an approval.
const RECORD: &str = "json_build_object(
    'id', id, 'provider', provider, 'phase', phase, 'brief', brief,
    'instruction', instruction, 'baseline', baseline_run_id, 'progress', progress,
    'documents', CASE WHEN scope IS NOT NULL THEN json_build_object(
        'scope', scope, 'specification', specification, 'plan', plan,
        'directives', directives, 'checks', checks) END,
    'files', files, 'directory', directory, 'preview', preview,
    'approved_at', approved_at, 'created_at', created_at
)";

#[derive(serde::Serialize)]
pub struct ListedRun {
    #[serde(flatten)]
    pub run: Run,
    pub stale: bool,
}

/// Keep every pending assignment, the 80 latest terminal rows and each live
/// project's latest release. Deduplicate IDs before reading briefs and documents.
pub async fn listing(c: &mut PgConnection) -> Result<Vec<ListedRun>> {
    let query = format!(
        "WITH pending AS (
            SELECT id, project_id FROM fleet.run WHERE finished_at IS NULL
         ), releases AS (
            SELECT p.project_id, latest.id AS release_id
            FROM (
                SELECT id AS project_id FROM design.project
                UNION SELECT project_id FROM pending
            ) p
            CROSS JOIN LATERAL (
                SELECT id FROM fleet.run
                WHERE project_id = p.project_id AND phase = 'Complete'
                ORDER BY finished_at DESC, id DESC LIMIT 1
            ) latest
         ), visible AS (
            SELECT id FROM pending
            UNION
            (SELECT id FROM fleet.run WHERE finished_at IS NOT NULL
             ORDER BY finished_at DESC, id DESC LIMIT 80)
            UNION SELECT release_id FROM releases
         )
         SELECT {RECORD}, phase = 'Review' AND baseline_run_id IS DISTINCT FROM release_id
         FROM visible JOIN fleet.run USING (id) LEFT JOIN releases USING (project_id)
         ORDER BY created_at DESC, id DESC"
    );
    let rows = sqlx::query_as::<_, (Json<Run>, bool)>(&query)
        .fetch_all(c)
        .await?;
    Ok(rows
        .into_iter()
        .map(|(Json(run), stale)| ListedRun { run, stale })
        .collect())
}

pub async fn list(c: &mut PgConnection) -> Result<Vec<Run>> {
    Ok(listing(c)
        .await?
        .into_iter()
        .map(|entry| entry.run)
        .collect())
}

pub async fn active(c: &mut PgConnection) -> Result<Vec<Run>> {
    let rows = sqlx::query_scalar::<_, Json<Run>>(&format!(
        "SELECT {RECORD} FROM fleet.run WHERE finished_at IS NULL ORDER BY created_at DESC, id DESC"
    ))
    .fetch_all(c)
    .await?;
    Ok(rows.into_iter().map(|Json(row)| row).collect())
}

pub async fn get(c: &mut PgConnection, id: Id) -> Result<Run> {
    let Json(run) = sqlx::query_scalar::<_, Json<Run>>(&format!(
        "SELECT {RECORD} FROM fleet.run WHERE id = $1"
    ))
    .bind(id)
    .fetch_optional(c)
    .await?
    .context("Unknown assignment")?;
    Ok(run)
}

/// Builds may finish in a different order than their plans were requested.
pub async fn latest(c: &mut PgConnection, project: Id) -> Result<Option<Id>> {
    Ok(sqlx::query_scalar(
        "SELECT id FROM fleet.run WHERE project_id = $1 AND phase = 'Complete'
         ORDER BY finished_at DESC, id DESC LIMIT 1",
    )
    .bind(project)
    .fetch_optional(c)
    .await?)
}

pub async fn create(
    c: &mut PgConnection,
    brief: &Brief,
    provider: Provider,
    instruction: &str,
    baseline: Option<Id>,
) -> Result<Run> {
    let Json(run) = sqlx::query_scalar::<_, Json<Run>>(&format!(
        "INSERT INTO fleet.run(brief, provider, instruction, baseline_run_id, progress)
         VALUES ($1, $2, $3, $4, 'Preparing a plan') RETURNING {RECORD}"
    ))
    .bind(Json(brief))
    .bind(match provider {
        Provider::Codex => "Codex",
        Provider::OpenCode => "OpenCode",
    })
    .bind(instruction)
    .bind(baseline)
    .fetch_one(c)
    .await?;
    Ok(run)
}

/// Compare and update in one statement. A worker finishing after cancellation
/// cannot revive the assignment. The guard trigger enforces the state machine
/// and freezes the proposal at the start of review.
pub async fn update(c: &mut PgConnection, run: &Run, expected: Phase) -> Result<Run> {
    if let Some(documents) = &run.documents {
        ensure!(documents.valid(), "Invalid proposal sections");
    }
    let Json(saved) = sqlx::query_scalar::<_, Json<Run>>(&format!(
        "WITH input AS (SELECT $1::jsonb AS requested)
         UPDATE fleet.run SET
            phase = (requested->>'phase')::fleet.phase,
            progress = requested->>'progress',
            scope = requested#>>'{{documents,scope}}',
            specification = requested#>>'{{documents,specification}}',
            plan = requested#>>'{{documents,plan}}',
            directives = requested#>>'{{documents,directives}}',
            checks = requested#>>'{{documents,checks}}',
            files = ARRAY(SELECT jsonb_array_elements_text(requested->'files')),
            directory = requested->>'directory',
            preview = requested->>'preview'
         FROM input
         WHERE id = (requested->>'id')::uuid AND phase = $2::text::fleet.phase
            AND provider = requested->>'provider' AND instruction = requested->>'instruction'
            AND brief = requested->'brief'
            AND baseline_run_id IS NOT DISTINCT FROM (requested->>'baseline')::uuid
         RETURNING {RECORD}"
    ))
    .bind(Json(run))
    .bind(match expected {
        Phase::Planning => "Planning",
        Phase::Review => "Review",
        Phase::Building => "Building",
        Phase::Complete => "Complete",
        Phase::Failed => "Failed",
        Phase::Cancelled => "Cancelled",
    })
    .fetch_optional(c)
    .await?
    .context("The assignment has changed. Refresh the fleet before continuing.")?;
    Ok(saved)
}

/// Review is durable. Interrupted workers must not silently resume or replay
/// an approval on a subsequent server start.
pub async fn recover(c: &mut PgConnection) -> Result<()> {
    sqlx::query(
        "UPDATE fleet.run SET phase = 'Failed',
            progress = 'The server stopped during this assignment. Request a new plan to retry.'
         WHERE phase IN ('Planning', 'Building')",
    )
    .execute(c)
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests;
