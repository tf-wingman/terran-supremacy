//! Workbench storage and execution are opt-in for dedicated project roots.
mod checks;
pub mod desk;
mod dispatch;
mod docker;
mod stack;
pub mod store;

use crate::{Service, read};
use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use station::work::{Board, Decision, Launch, Report};
use std::sync::Arc;

type Failure = (StatusCode, String);
fn problem(e: anyhow::Error) -> Failure {
    let message = station::notice::operator(Some(&e.to_string()), "Workbench request failed");
    (StatusCode::CONFLICT, message.into())
}

fn desk(s: &Service) -> Result<&Arc<desk::Desk>, Failure> {
    s.desk
        .as_ref()
        .ok_or((StatusCode::NOT_FOUND, "No workbench".into()))
}

pub(super) async fn board(State(s): State<Service>) -> Result<Json<Board>, Failure> {
    desk(&s)?.board().await.map(Json).map_err(problem)
}

pub(super) async fn mark(
    State(s): State<Service>,
    Json(mark): Json<station::work::playtest::Mark>,
) -> Result<StatusCode, Failure> {
    desk(&s)?.store.mark(mark).await.map_err(problem)?;
    Ok(StatusCode::NO_CONTENT)
}

pub(super) async fn launch(
    State(s): State<Service>,
    Json(request): Json<Launch>,
) -> Result<String, Failure> {
    let city = read(&s.db, &s.slug)
        .await
        .map_err(|(code, text)| (code, text.into()))?;
    desk(&s)?.launch(city, request).await.map_err(problem)
}

pub(super) async fn detail(
    State(s): State<Service>,
    Path(key): Path<String>,
) -> Result<Json<Report>, Failure> {
    desk(&s)?
        .store
        .report(&key)
        .await
        .map(Json)
        .map_err(problem)
}

pub(super) async fn decide(
    State(s): State<Service>,
    Path(key): Path<String>,
    Json(decision): Json<Decision>,
) -> Result<StatusCode, Failure> {
    desk(&s)?.decide(&key, decision).await.map_err(problem)?;
    Ok(StatusCode::NO_CONTENT)
}
