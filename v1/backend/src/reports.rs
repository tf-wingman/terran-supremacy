use super::*;
use axum::extract::Path;
use station::brief::{Action, Report, Request as Job, Runtime};
use tokio::{
    fs,
    io::AsyncWriteExt,
    time::{Duration, timeout},
};

pub(super) async fn create(
    State(s): State<Service>,
    Json(job): Json<Job>,
) -> Result<Json<(String, Report)>, Failure> {
    static SLOTS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);
    let _slot = SLOTS
        .try_acquire()
        .map_err(|_| (StatusCode::TOO_MANY_REQUESTS, "Both agents are busy"))?;
    let city = read(&s.db, &s.slug).await?;
    let brief = city.brief(job).map_err(|e| (StatusCode::CONFLICT, e))?;
    let key = sqlx::query_scalar::<_, String>("SELECT uuidv7()::text")
        .fetch_one(&s.db)
        .await
        .map_err(internal)?;
    let prompt = brief.prompt();
    let work = async {
        match job.runtime {
            Runtime::Local => Ok(brief.outline.clone()),
            Runtime::Codex => runtime::codex(&s.project, &prompt).await,
            Runtime::OpenCode => runtime::opencode(&s.project, &prompt, &key).await,
        }
    };
    let text = timeout(Duration::from_secs(180), work)
        .await
        .map_err(|_| (StatusCode::GATEWAY_TIMEOUT, "Agent timed out"))?
        .map_err(|e| {
            eprintln!("{}: {e}", job.runtime.name());
            (
                StatusCode::BAD_GATEWAY,
                if job.runtime == Runtime::Codex {
                    "Check the local Codex installation and sign-in"
                } else {
                    "Check the OpenCode 2 service, port and credentials"
                },
            )
        })?;
    if text.trim().is_empty() || text.len() > 131072 {
        return Err((StatusCode::BAD_GATEWAY, "Invalid agent response"));
    }
    let report = brief.report();
    let context = serde_json::json!({"design":brief.context,"request":job,"title":report.title});
    sqlx::query("INSERT INTO engineering.report(id,station_id,revision,subject,action,runtime,context,content)
        SELECT $1::text::uuid,id,$2,$3,$4,$5,$6,$7 FROM orbit.station WHERE slug=$8")
        .bind(&key).bind(job.revision).bind(job.subject.map(i64::from)).bind(job.action.name()).bind(job.runtime.name())
        .bind(context).bind(&text).bind(&s.slug).execute(&s.db).await.map_err(internal)?;
    Ok(Json((key, report)))
}

type Record = (String, DbJson<Job>, String, DbJson<serde_json::Value>);
fn decode((id, DbJson(request), title, DbJson(design)): Record) -> (String, Report) {
    (id, Report::from_design(request, title, design))
}
const SELECT: &str = "SELECT r.id::text, r.context->'request', r.context->>'title', coalesce(r.context->'design','{}'::jsonb)
    FROM engineering.report r JOIN orbit.station s ON r.station_id=s.id WHERE s.slug=$1";

pub(super) async fn archive(
    State(s): State<Service>,
) -> Result<Json<Vec<(String, Report)>>, Failure> {
    let records =
        sqlx::query_as::<_, Record>(&format!("{SELECT} ORDER BY r.created_at DESC LIMIT 24"))
            .bind(&s.slug)
            .fetch_all(&s.db)
            .await
            .map_err(internal)?;
    Ok(Json(records.into_iter().map(decode).collect()))
}

pub(super) async fn export(
    State(s): State<Service>,
    Path(id): Path<String>,
) -> Result<String, Failure> {
    let (key, DbJson(request), content) = sqlx::query_as::<_, (String, DbJson<Job>, String)>(
        "SELECT r.id::text, r.context->'request', r.content FROM engineering.report r
         JOIN orbit.station s ON r.station_id=s.id WHERE s.slug=$1 AND r.id::text=$2",
    )
    .bind(&s.slug)
    .bind(id)
    .fetch_optional(&s.db)
    .await
    .map_err(internal)?
    .ok_or((StatusCode::NOT_FOUND, "Report not found"))?;
    // Only use the database-generated UUID and a closed set of directory names.
    let dir = match request.action {
        Action::Research => "RESEARCH",
        Action::Specify => "SPECS",
        Action::Plan => "PLANS",
        Action::Audit => "AUDITS",
        Action::Notes | Action::Explain => "NOTES",
    };
    let mut folder = s.project.clone();
    for part in ["DIRECTIVES", dir] {
        folder.push(part);
        if let Err(e) = fs::create_dir(&folder).await
            && e.kind() != std::io::ErrorKind::AlreadyExists
        {
            return Err(internal(e));
        }
        if !fs::symlink_metadata(&folder)
            .await
            .map_err(internal)?
            .is_dir()
        {
            return Err((StatusCode::CONFLICT, "Invalid export directory"));
        }
    }
    let filename = format!("{}-{}.md", request.action.name().to_ascii_lowercase(), key);
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(folder.join(&filename))
        .await
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::AlreadyExists {
                (StatusCode::CONFLICT, "Already exported")
            } else {
                internal(e)
            }
        })?;
    let text = format!(
        "<!-- Terran Supremacy | station revision {} | subject {} | {} -->\n\n{}\n",
        request.revision,
        request
            .subject
            .map_or_else(|| "station".to_string(), |id| id.to_string()),
        request.runtime.name(),
        content
    );
    file.write_all(text.as_bytes()).await.map_err(internal)?;
    file.flush().await.map_err(internal)?;
    Ok(format!("DIRECTIVES/{dir}/{filename}"))
}
