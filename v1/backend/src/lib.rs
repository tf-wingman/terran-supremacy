//! Loopback-only local service for Terran Supremacy.
mod reports;
mod runtime;
mod voice;
mod workbench;
mod worktree;
use axum::{
    Json, Router,
    body::Body,
    extract::{
        State, WebSocketUpgrade,
        ws::{Message, WebSocket},
    },
    http::{HeaderMap, Request, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::get,
};
use sqlx::{PgPool, postgres::PgConnectOptions, types::Json as DbJson};
use station::{Command, Station};
use std::{env, path::PathBuf};
use tokio::sync::watch;
use tower_http::services::ServeDir;

#[derive(Clone)]
struct Service {
    desk: Option<std::sync::Arc<workbench::desk::Desk>>,
    voice: Option<voice::Recognizer>,
    project: PathBuf,
    slug: String,
    db: PgPool,
    changes: watch::Sender<i64>,
}

type Failure = (StatusCode, &'static str);

fn internal(e: impl std::fmt::Display) -> Failure {
    eprintln!("Station service error: {e}");
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        "Station service unavailable",
    )
}

async fn read(db: &PgPool, slug: &str) -> Result<Station, Failure> {
    sqlx::query_scalar::<_, DbJson<Station>>("SELECT snapshot FROM orbit.station WHERE slug=$1")
        .bind(slug)
        .fetch_one(db)
        .await
        .map(|v| v.0)
        .map_err(internal)
}

async fn snapshot(State(s): State<Service>) -> Result<Json<Station>, Failure> {
    Ok(Json(read(&s.db, &s.slug).await?))
}

async fn specification(State(s): State<Service>) -> Result<Response, Failure> {
    let city = read(&s.db, &s.slug).await?;
    Ok((
        [(header::X_CONTENT_TYPE_OPTIONS, "nosniff")],
        station::project::Specification::text(&city),
    )
        .into_response())
}

async fn edit(
    State(s): State<Service>,
    Json(command): Json<Command>,
) -> Result<Json<Station>, Failure> {
    let mut tx = s.db.begin().await.map_err(internal)?;
    let mut city = sqlx::query_scalar::<_, DbJson<Station>>(
        "SELECT snapshot FROM orbit.station WHERE slug=$1 FOR UPDATE",
    )
    .bind(&s.slug)
    .fetch_one(&mut *tx)
    .await
    .map_err(internal)?
    .0;
    if city.revision != command.revision {
        return Err((StatusCode::CONFLICT, "Station changed. Review and retry"));
    }
    city.apply(command.clone())
        .map_err(|e| (StatusCode::UNPROCESSABLE_ENTITY, e))?;
    sqlx::query(
        "WITH updated AS (
        UPDATE orbit.station SET snapshot=$1, revision=$2, updated_at=now()
        WHERE slug=$4 RETURNING id,revision
    ) INSERT INTO orbit.construction(station_id,revision,command)
        SELECT id,revision,$3 FROM updated",
    )
    .bind(DbJson(&city))
    .bind(city.revision)
    .bind(DbJson(&command))
    .bind(&s.slug)
    .execute(&mut *tx)
    .await
    .map_err(internal)?;
    tx.commit().await.map_err(internal)?;
    s.changes.send_replace(city.revision);
    Ok(Json(city))
}

async fn live(State(s): State<Service>, ws: WebSocketUpgrade) -> Response {
    ws.on_upgrade(move |socket| stream(s, socket))
}

async fn stream(s: Service, mut socket: WebSocket) {
    let mut changes = s.changes.subscribe();
    loop {
        let Ok(city) = read(&s.db, &s.slug).await else {
            break;
        };
        let Ok(payload) = serde_json::to_string(&city) else {
            break;
        };
        if socket.send(Message::Text(payload.into())).await.is_err() {
            break;
        }
        loop {
            tokio::select! {
                _ = changes.changed() => break,
                result = socket.recv() => match result {
                    Some(Ok(Message::Pong(_) | Message::Ping(_))) => (),
                    _ => return,
                }
            }
        }
    }
}

// The game can start local coding sessions. Reject foreign web origins and DNS rebinding.
fn allowed(headers: &HeaderMap, port: u16) -> bool {
    let Some(host) = headers.get(header::HOST).and_then(|v| v.to_str().ok()) else {
        return false;
    };
    if host != format!("127.0.0.1:{port}") && host != format!("localhost:{port}") {
        return false;
    }
    headers
        .get(header::ORIGIN)
        .is_none_or(|origin| origin == &format!("http://{host}"))
        && headers
            .get("sec-fetch-site")
            .is_none_or(|v| v == "none" || v == "same-origin")
}

async fn guard(State(port): State<u16>, request: Request<Body>, next: Next) -> Response {
    if !allowed(request.headers(), port) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    headers.insert(header::X_FRAME_OPTIONS, "DENY".parse().unwrap());
    headers.insert(header::CACHE_CONTROL, "no-store".parse().unwrap());
    response
}

pub async fn run() -> anyhow::Result<()> {
    let workbench = env::var("TERRAN_WORKBENCH").as_deref() == Ok("1");
    if workbench {
        anyhow::ensure!(
            env::var_os("TERRAN_PROJECT").is_some()
                && env::var_os("TERRAN_STATION").is_some()
                && env::var_os("TERRAN_DATABASE_URL").is_some(),
            "A workbench needs TERRAN_PROJECT, TERRAN_STATION and TERRAN_DATABASE_URL"
        );
    }
    let port = env::var("TERRAN_PORT")
        .unwrap_or_else(|_| "7410".into())
        .parse::<u16>()?;
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port)).await?;
    let options = match env::var("TERRAN_DATABASE_URL") {
        Ok(url) => url.parse()?,
        Err(_) => PgConnectOptions::new()
            .socket("/run/postgresql")
            .username("terran_game")
            .database("terran_supremacy"),
    };
    let db = PgPool::connect_with(options).await?;
    sqlx::migrate!().run(&db).await?;
    let slug = env::var("TERRAN_STATION").unwrap_or_else(|_| "services".into());
    anyhow::ensure!(station::valid_text(&slug, 64), "Invalid station key");
    sqlx::query(
        "INSERT INTO orbit.station(slug,snapshot) VALUES($1,$2) ON CONFLICT(slug) DO NOTHING",
    )
    .bind(&slug)
    .bind(DbJson(if workbench {
        Station::workspace()
    } else {
        Station::default()
    }))
    .execute(&db)
    .await?;
    let project = env::var_os("TERRAN_PROJECT").map(PathBuf::from).unwrap_or(
        PathBuf::from(env::var("HOME")?).join(".local/share/terran-supremacy/port-meridian"),
    );
    if workbench {
        anyhow::ensure!(
            project.is_absolute() && project.parent().is_some(),
            "Choose an absolute project path"
        );
    }
    tokio::fs::create_dir_all(&project).await?;
    let desk = if workbench {
        let store = workbench::store::Store::open(db.clone(), &slug, &project).await?;
        let app_port = env::var("TERRAN_APP_PORT")
            .unwrap_or_else(|_| "7810".into())
            .parse()?;
        anyhow::ensure!(
            app_port != port,
            "Choose separate ports for the IDE and the application"
        );
        Some(workbench::desk::Desk::open(store, app_port).await?)
    } else {
        anyhow::ensure!(
            read(&db, &slug)
                .await
                .map_err(|(_, e)| anyhow::anyhow!(e))?
                .project
                .is_none(),
            "This is a software project. Reopen it with TERRAN_WORKBENCH=1"
        );
        None
    };
    let s = Service {
        desk,
        voice: voice::configured()?,
        project: project.canonicalize()?,
        changes: watch::channel(
            read(&db, &slug)
                .await
                .map_err(|(_, e)| anyhow::anyhow!(e))?
                .revision,
        )
        .0,
        db,
        slug,
    };
    let web = env::var_os("TERRAN_WEB")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../web"));
    let project_routes = if workbench {
        Router::new()
            .route("/spec.txt", get(specification))
            .route("/api/work", get(workbench::board).post(workbench::launch))
            .route("/api/playtest", axum::routing::post(workbench::mark))
            .route(
                "/api/work/{key}",
                get(workbench::detail).post(workbench::decide),
            )
    } else {
        Router::new()
            .route("/api/reports", get(reports::archive).post(reports::create))
            .route(
                "/api/reports/{id}/export",
                axum::routing::post(reports::export),
            )
    };
    let app = project_routes
        .route("/api/station", get(snapshot).post(edit))
        .route("/api/live", get(live))
        .route("/api/voice", axum::routing::post(voice::transcribe))
        .fallback_service(ServeDir::new(web))
        .layer(middleware::from_fn_with_state(port, guard))
        .with_state(s);
    println!("Terran Supremacy running at http://127.0.0.1:{port}");
    axum::serve(listener, app).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_local_clients() {
        let mut h = HeaderMap::new();
        h.insert(header::HOST, "127.0.0.1:7410".parse().unwrap());
        assert!(allowed(&h, 7410));
        h.insert(header::ORIGIN, "http://127.0.0.1:7410".parse().unwrap());
        assert!(allowed(&h, 7410));
        h.insert(header::ORIGIN, "https://other.example".parse().unwrap());
        assert!(!allowed(&h, 7410));
        h.remove(header::ORIGIN);
        h.insert(header::HOST, "other.example:7410".parse().unwrap());
        assert!(!allowed(&h, 7410));
    }
}
