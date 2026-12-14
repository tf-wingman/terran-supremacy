//! Workbench storage and execution are opt-in for dedicated project roots.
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
    (StatusCode::CONFLICT, e.to_string())
}

fn desk(s: &Service) -> Result<&Arc<desk::Desk>, Failure> {
    s.desk
        .as_ref()
        .ok_or((StatusCode::NOT_FOUND, "No workbench".into()))
}

pub(super) async fn board(State(s): State<Service>) -> Result<Json<Board>, Failure> {
    desk(&s)?.board().await.map(Json).map_err(problem)
}

/// A file number belongs to one immutable, ordered list. No client-supplied
/// path is ever opened on disk, even when the workspace has external edits.
fn file_in(
    tree: &crate::worktree::Tree,
    hash: &str,
    index: usize,
) -> Result<Json<String>, Failure> {
    if tree.fingerprint() != hash {
        return Err((
            StatusCode::CONFLICT,
            "Source changed. Reopen the file.".into(),
        ));
    }
    tree.paths()
        .nth(index)
        .and_then(|p| tree.read(p))
        .map(|v| Json(v.to_owned()))
        .ok_or((StatusCode::NOT_FOUND, "File not found".into()))
}

pub(super) async fn source(
    State(s): State<Service>,
    Path((hash, index)): Path<(String, usize)>,
) -> Result<Json<String>, Failure> {
    let tree = desk(&s)?.store.tree().await.map_err(problem)?;
    file_in(&tree, &hash, index)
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn file_numbers_never_alias_a_different_version() {
        let mut tree = crate::worktree::Tree::default();
        tree.set("module.ts", Some("export {};".into())).unwrap();
        let old = tree.fingerprint();
        assert_eq!(file_in(&tree, &old, 0).unwrap().0, "export {};");
        assert_eq!(
            file_in(&tree, &old, 1).unwrap_err().0,
            StatusCode::NOT_FOUND
        );
        tree.set("CONTRACT.md", Some("Plan".into())).unwrap();
        assert_eq!(file_in(&tree, &old, 0).unwrap_err().0, StatusCode::CONFLICT);
        let before_edit = tree.fingerprint();
        assert_eq!(file_in(&tree, &before_edit, 0).unwrap().0, "Plan");
        tree.set("CONTRACT.md", Some("Next".into())).unwrap();
        assert_eq!(
            file_in(&tree, &before_edit, 0).unwrap_err().0,
            StatusCode::CONFLICT
        );
    }
}
