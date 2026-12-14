//! HTTP endpoints for the git workbench. Every route names a registered project, so only folders
//! the owner added can be touched.

use std::path::PathBuf;

use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::StatusCode,
    routing::{get, post},
};
use serde::{Deserialize, Serialize};

use crate::{
    adapters::Harness,
    api::AppState,
    error::ApiError,
    git::{self, Branch, CommitFile, Diff, Status},
    status::State as SessionState,
};

/// One writing git command at a time: two at once would fight over git's index lock.
static WRITE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/projects/{id}/git", get(status))
        .route("/projects/{id}/git/diff", get(diff))
        .route("/projects/{id}/git/commits/{commit}", get(commit_files))
        .route(
            "/projects/{id}/git/branches",
            get(branches).post(create_branch),
        )
        .route("/projects/{id}/git/checkout", post(checkout))
        .route("/projects/{id}/git/branches/rename", post(rename_branch))
        .route("/projects/{id}/git/branches/delete", post(delete_branch))
        .route("/projects/{id}/git/commit", post(commit))
        .route("/projects/{id}/git/push", post(push))
        .route("/projects/{id}/git/fetch", post(fetch))
        .route("/projects/{id}/git/pull", post(pull))
        .route("/projects/{id}/git/discard", post(discard))
        .route("/projects/{id}/git/undo", post(undo))
        .route("/projects/{id}/git/ignore", post(ignore))
}

fn project_path(state: &AppState, id: &str) -> Result<PathBuf, ApiError> {
    state
        .store
        .snapshot()
        .projects
        .into_iter()
        .find(|p| p.id == id)
        .map(|p| p.path)
        .ok_or_else(|| ApiError::not_found("project"))
}

#[derive(Serialize)]
struct StatusView {
    #[serde(flatten)]
    status: Status,
    /// An agent session is working in this project right now, so files may change under a commit.
    agent_working: bool,
}

async fn status(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<StatusView>, ApiError> {
    let status = git::status(&project_path(&state, &id)?).await?;
    let agent_working = state.sessions.list().iter().any(|s| {
        s.meta.project_id == id
            && s.meta.harness != Harness::Task
            && s.state == SessionState::Working
    });
    Ok(Json(StatusView {
        status,
        agent_working,
    }))
}

#[derive(Deserialize)]
struct DiffQuery {
    path: String,
    /// A commit id: show that commit's change to the file instead of the working folder's.
    commit: Option<String>,
}

async fn diff(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Query(query): Query<DiffQuery>,
) -> Result<Json<Diff>, ApiError> {
    let repo = project_path(&state, &id)?;
    if let Some(commit) = query.commit {
        return Ok(Json(git::commit_diff(&repo, &commit, &query.path).await?));
    }
    let current = git::status(&repo).await?;
    let change = current
        .changes
        .iter()
        .find(|c| c.path == query.path)
        .ok_or_else(|| ApiError::not_found("changed file"))?;
    Ok(Json(
        git::file_diff(&repo, change, current.head.is_some()).await?,
    ))
}

async fn commit_files(
    State(state): State<AppState>,
    Path((id, commit)): Path<(String, String)>,
) -> Result<Json<Vec<CommitFile>>, ApiError> {
    Ok(Json(
        git::commit_files(&project_path(&state, &id)?, &commit).await?,
    ))
}

async fn branches(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<Vec<Branch>>, ApiError> {
    Ok(Json(git::branches(&project_path(&state, &id)?).await?))
}

#[derive(Deserialize)]
struct CommitBody {
    message: String,
    paths: Vec<String>,
    #[serde(default)]
    amend: bool,
    /// Push straight after committing.
    #[serde(default)]
    push: bool,
}

#[derive(Serialize)]
struct Done {
    /// Set when the commit worked but the push did not, so the user knows the commit exists.
    push_error: Option<String>,
}

async fn commit(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<CommitBody>,
) -> Result<Json<Done>, ApiError> {
    let repo = project_path(&state, &id)?;
    let _write = WRITE.lock().await;
    git::commit(&repo, &body.message, &body.paths, body.amend).await?;
    let push_error = if body.push {
        git::push(&repo).await.err().map(|e| e.1)
    } else {
        None
    };
    Ok(Json(Done { push_error }))
}

async fn push(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let repo = project_path(&state, &id)?;
    let _write = WRITE.lock().await;
    Ok(Json(
        serde_json::json!({ "output": git::push(&repo).await? }),
    ))
}

async fn fetch(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    let repo = project_path(&state, &id)?;
    let _write = WRITE.lock().await;
    git::fetch(&repo).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn pull(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    let repo = project_path(&state, &id)?;
    let _write = WRITE.lock().await;
    git::pull(&repo).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct DiscardBody {
    path: String,
}

async fn discard(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<DiscardBody>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let repo = project_path(&state, &id)?;
    let _write = WRITE.lock().await;
    let backup = git::discard(
        &repo,
        &body.path,
        &state.data_dir.join("backups").join("git").join(&id),
    )
    .await?;
    Ok(Json(serde_json::json!({ "backup": backup })))
}

#[derive(Deserialize)]
struct UndoBody {
    commit: String,
    /// Keep the undone work staged (soft) or as plain changes (mixed).
    soft: bool,
}

async fn undo(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<UndoBody>,
) -> Result<StatusCode, ApiError> {
    let repo = project_path(&state, &id)?;
    let _write = WRITE.lock().await;
    git::undo_commits(&repo, &body.commit, body.soft).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct IgnoreBody {
    path: String,
    scope: git::IgnoreScope,
}

async fn ignore(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<IgnoreBody>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let repo = project_path(&state, &id)?;
    let _write = WRITE.lock().await;
    let pattern = git::ignore(&repo, &body.path, body.scope).await?;
    Ok(Json(serde_json::json!({ "pattern": pattern })))
}

#[derive(Deserialize)]
struct CheckoutBody {
    branch: String,
    #[serde(default)]
    remote: bool,
}

async fn checkout(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<CheckoutBody>,
) -> Result<StatusCode, ApiError> {
    let repo = project_path(&state, &id)?;
    let _write = WRITE.lock().await;
    git::checkout(&repo, &body.branch, body.remote).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct NewBranchBody {
    name: String,
    /// An existing branch to start from; HEAD when absent.
    start: Option<String>,
    #[serde(default)]
    start_is_remote: bool,
}

async fn create_branch(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<NewBranchBody>,
) -> Result<StatusCode, ApiError> {
    let repo = project_path(&state, &id)?;
    let _write = WRITE.lock().await;
    git::create_branch(
        &repo,
        &body.name,
        body.start.as_deref().map(|s| (s, body.start_is_remote)),
    )
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct RenameBody {
    from: String,
    to: String,
}

async fn rename_branch(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<RenameBody>,
) -> Result<StatusCode, ApiError> {
    let repo = project_path(&state, &id)?;
    let _write = WRITE.lock().await;
    git::rename_branch(&repo, &body.from, &body.to).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct DeleteBody {
    name: String,
    #[serde(default)]
    force: bool,
}

async fn delete_branch(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<DeleteBody>,
) -> Result<StatusCode, ApiError> {
    let repo = project_path(&state, &id)?;
    let _write = WRITE.lock().await;
    git::delete_branch(&repo, &body.name, body.force).await?;
    Ok(StatusCode::NO_CONTENT)
}
