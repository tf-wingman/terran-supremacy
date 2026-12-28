//! Loopback API shared by the editor window and the WebAssembly build.
use crate::{config, emma, fleet::Fleet, preview, realtime, release, run_store, store};
use anyhow::{Context, Result, ensure};
use axum::{
    Json, Router,
    extract::{
        DefaultBodyLimit, Path, Request, State, WebSocketUpgrade,
        ws::{Message, WebSocket},
    },
    http::{HeaderMap, Method, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde::Deserialize;
use serde_json::{Value, json};
use station::{
    Id, Library,
    fleet::{Approval, Phase, RequestPlan, Run},
    interchange,
};
use std::collections::BTreeMap;
use tokio::sync::broadcast::error::RecvError;
use tower_http::services::ServeDir;

#[derive(Debug)]
struct Failure(anyhow::Error);

impl<E: Into<anyhow::Error>> From<E> for Failure {
    fn from(value: E) -> Self {
        Self(value.into())
    }
}

impl IntoResponse for Failure {
    fn into_response(self) -> Response {
        if self.0.downcast_ref::<sqlx::Error>().is_some() {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                "Could not access local project storage.",
            )
                .into_response();
        }
        (
            StatusCode::CONFLICT,
            self.0.to_string().chars().take(720).collect::<String>(),
        )
            .into_response()
    }
}
type Reply<T> = Result<Json<T>, Failure>;

fn allowed(port: u16, headers: &HeaderMap, method: &Method) -> bool {
    if headers.get_all(header::HOST).iter().count() != 1
        || headers.get_all(header::ORIGIN).iter().count() > 1
    {
        return false;
    }
    let Some(host) = headers.get(header::HOST).and_then(|v| v.to_str().ok()) else {
        return false;
    };
    if host != format!("127.0.0.1:{port}") && host != format!("localhost:{port}") {
        return false;
    }
    if let Some(origin) = headers.get(header::ORIGIN)
        && origin.as_bytes() != format!("http://{host}").as_bytes()
    {
        return false;
    }
    if let Some(site) = headers.get("sec-fetch-site")
        && site != "same-origin"
        && site != "none"
    {
        return false;
    }
    method == Method::GET
        || method == Method::HEAD
        || headers.get("x-terran").is_some_and(|v| v == "editor")
}

async fn guard(State(port): State<u16>, request: Request, next: Next) -> Response {
    if !allowed(port, request.headers(), request.method()) {
        return (
            StatusCode::FORBIDDEN,
            "Only the local editor can access this service.",
        )
            .into_response();
    }
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    headers.insert(header::X_CONTENT_TYPE_OPTIONS, "nosniff".parse().unwrap());
    headers.insert(header::X_FRAME_OPTIONS, "DENY".parse().unwrap());
    headers.insert(header::CACHE_CONTROL, "no-store".parse().unwrap());
    headers.insert(
        "cross-origin-resource-policy",
        "same-origin".parse().unwrap(),
    );
    response
}

pub fn router(fleet: Fleet, port: u16) -> Router {
    Router::new()
        .route("/api/health", get(health))
        .route("/api/library", get(library).post(save))
        .route("/api/runs", get(runs))
        .route("/api/plan", post(plan))
        .route("/api/replan/{id}", post(replan))
        .route("/api/approve", post(approve))
        .route("/api/cancel/{id}", post(cancel))
        .route("/api/export/{diagram}/{format}", get(export))
        .route("/api/file", post(file))
        .route("/api/manifest", post(manifest))
        .route("/api/snapshot", post(snapshot))
        .route("/api/browser", post(browser))
        .route("/api/search", post(search))
        .route("/api/events", get(events))
        .route(
            "/api/voice",
            get(|ws: WebSocketUpgrade| async move {
                ws.max_message_size(256 * 1024)
                    .on_upgrade(|s| realtime::serve(s, false))
            }),
        )
        .route(
            "/api/dictate",
            get(|ws: WebSocketUpgrade| async move {
                ws.max_message_size(256 * 1024)
                    .on_upgrade(|s| realtime::serve(s, true))
            }),
        )
        .fallback_service(ServeDir::new(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../web"),
        ))
        .layer(DefaultBodyLimit::max(24 * 1024 * 1024))
        .layer(middleware::from_fn_with_state(port, guard))
        .with_state(fleet)
}

async fn health(State(f): State<Fleet>) -> Reply<Value> {
    let workers_active: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM fleet.run WHERE phase IN ('Planning', 'Building'))",
    )
    .fetch_one(&f.pool)
    .await?;
    Ok(Json(json!({
        "version": env!("CARGO_PKG_VERSION"),
        "voice": config::openai_key().is_some(),
        "workers_active": workers_active,
    })))
}

async fn library(State(f): State<Fleet>) -> Reply<Library> {
    Ok(Json(store::load(&mut *f.pool.acquire().await?).await?))
}
async fn save(State(f): State<Fleet>, Json(l): Json<Library>) -> Reply<i64> {
    Ok(Json(f.save(&l).await?))
}
async fn runs(State(f): State<Fleet>) -> Reply<Vec<run_store::ListedRun>> {
    let mut runs = run_store::listing(&mut *f.pool.acquire().await?).await?;
    for run_store::ListedRun { run, .. } in &mut runs {
        if run.preview.is_some() {
            run.preview = Some(preview::url(f.port, run.brief.project_id, run.id))
        }
    }
    Ok(Json(runs))
}
async fn plan(State(f): State<Fleet>, Json(request): Json<RequestPlan>) -> Reply<Run> {
    Ok(Json(f.request(request).await?))
}
async fn replan(
    State(f): State<Fleet>,
    Path(id): Path<Id>,
    Json(request): Json<RequestPlan>,
) -> Reply<Run> {
    Ok(Json(f.replan(id, request).await?))
}
async fn approve(State(f): State<Fleet>, Json(request): Json<Approval>) -> Reply<Run> {
    Ok(Json(f.approve(request).await?))
}
async fn cancel(State(f): State<Fleet>, Path(id): Path<Id>) -> Reply<Run> {
    Ok(Json(f.cancel(id).await?))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Release {
    run: Id,
}
#[derive(Deserialize)]
struct Read {
    run: Id,
    path: String,
}
#[derive(Deserialize)]
struct Browse {
    run: Id,
    action: String,
    #[serde(default)]
    target: String,
    #[serde(default)]
    text: String,
}

async fn completed(f: &Fleet, id: Id) -> Result<Run> {
    let run = run_store::get(&mut *f.pool.acquire().await?, id).await?;
    ensure!(
        run.phase == Phase::Complete,
        "Wait for a completed release."
    );
    Ok(run)
}
async fn file(State(f): State<Fleet>, Json(read): Json<Read>) -> Reply<String> {
    let run = completed(&f, read.run).await?;
    Ok(Json(
        tokio::task::spawn_blocking(move || {
            release::file(&f.root, run.brief.project_id, run.id, &read.path)
        })
        .await??,
    ))
}

// Run.files is the change list. Read the complete, bounded source tree using
// the same credential and document exclusions as the next agent assignment.
async fn release_source(f: Fleet, id: Id) -> Result<BTreeMap<String, String>> {
    let run = completed(&f, id).await?;
    tokio::task::spawn_blocking(move || {
        let source = release::source(&f.root, run.brief.project_id, run.id)?;
        Ok(source.into_iter().collect())
    })
    .await?
}

// The editor transport decodes each tool result as a string.
async fn manifest(State(f): State<Fleet>, Json(request): Json<Release>) -> Reply<String> {
    let paths: Vec<_> = release_source(f, request.run).await?.into_keys().collect();
    Ok(Json(serde_json::to_string(&paths)?))
}

async fn snapshot(State(f): State<Fleet>, Json(request): Json<Release>) -> Reply<String> {
    let source = release_source(f, request.run).await?;
    Ok(Json(serde_json::to_string(&source)?))
}

async fn browser(State(f): State<Fleet>, Json(r): Json<Browse>) -> Reply<String> {
    let run = completed(&f, r.run).await?;
    run.preview.context("This build has no web preview.")?;
    Ok(Json(
        preview::browse(
            f.port,
            run.brief.project_id,
            r.run,
            &r.action,
            &r.target,
            &r.text,
        )
        .await?,
    ))
}
async fn search(Json(request): Json<Value>) -> Reply<String> {
    Ok(Json(
        emma::research(request["query"].as_str().context("Missing search text")?).await?,
    ))
}

async fn export(
    State(f): State<Fleet>,
    Path((page, format)): Path<(Id, String)>,
) -> Result<Response, Failure> {
    let state = store::load(&mut *f.pool.acquire().await?).await?;
    let (p, d) = state.diagram(page).context("Diagram not found")?;
    let (content, mime) = match format.as_str() {
        "drawio" => (interchange::drawio(p), "application/xml"),
        "md" => (interchange::markdown(p), "text/markdown"),
        "svg" => (interchange::svg(d), "image/svg+xml"),
        "json" => (serde_json::to_string_pretty(p)?, "application/json"),
        _ => return Ok(StatusCode::NOT_FOUND.into_response()),
    };
    let title = if format == "svg" { &d.name } else { &p.name };
    let slug: String = title
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .take(64)
        .collect();
    let disposition = format!("attachment; filename=\"{slug}.{format}\"");
    Ok((
        [
            (header::CONTENT_TYPE, mime),
            (header::CONTENT_DISPOSITION, &disposition),
            (
                header::CONTENT_SECURITY_POLICY,
                "sandbox; default-src 'none'",
            ),
        ],
        content,
    )
        .into_response())
}
async fn events(State(f): State<Fleet>, ws: WebSocketUpgrade) -> Response {
    let mut rx = f.changes.subscribe();
    ws.max_message_size(1024).on_upgrade(move|mut socket:WebSocket|async move{
        loop{
            tokio::select! {
                message=socket.recv()=>if matches!(message,None|Some(Err(_))|Some(Ok(Message::Close(_)))){break},
                event=rx.recv()=>{
                    let update=match event{Ok(text)=>text,Err(RecvError::Lagged(_))=>"all",_=>break};
                    if socket.send(Message::Text(update.into())).await.is_err(){break}
                }
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_cross_origin_and_unmarked_writes() {
        let mut h = HeaderMap::new();
        h.insert(header::HOST, "127.0.0.1:7420".parse().unwrap());
        assert!(allowed(7420, &h, &Method::GET));
        assert!(!allowed(7420, &h, &Method::POST));
        h.insert("x-terran", "editor".parse().unwrap());
        assert!(allowed(7420, &h, &Method::POST));
        for origin in ["null", "https://example.org", "http://127.0.0.1:7820"] {
            h.insert(header::ORIGIN, origin.parse().unwrap());
            assert!(!allowed(7420, &h, &Method::GET));
            assert!(!allowed(7420, &h, &Method::POST));
        }
        h.remove(header::ORIGIN);
        h.insert(header::ORIGIN, "http://127.0.0.1:7420".parse().unwrap());
        h.append(header::ORIGIN, "null".parse().unwrap());
        assert!(!allowed(7420, &h, &Method::GET));
        h.remove(header::ORIGIN);
        h.insert(header::HOST, "example.org:7420".parse().unwrap());
        assert!(!allowed(7420, &h, &Method::GET));
    }
}
