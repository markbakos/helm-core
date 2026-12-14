use std::{path::PathBuf, sync::Arc};

use axum::{
    Json, Router,
    extract::{
        Path, Query, State,
        ws::{Message, WebSocket, WebSocketUpgrade},
    },
    http::StatusCode,
    middleware::from_fn_with_state,
    routing::{delete, get, patch, post, put},
};
use serde::{Deserialize, Serialize};

use crate::{
    adapters::{self, Candidate, Harness, Mode, Reporting},
    auth::{self, Guard},
    browse::{self, Listing},
    error::ApiError,
    sessions::{self, Manager, Msg, Session, SessionMeta, SessionView, Spec, clean_name, now_ms},
    status::HookKind,
    store::{Data, ProjectPatch, Store},
};

#[derive(Clone)]
pub struct AppState {
    pub guard: Guard,
    pub store: Arc<Store>,
    pub sessions: Arc<Manager>,
    /// This executable, so launched agents can call back with `hook` / `notify`.
    pub exe: PathBuf,
    pub port: u16,
    pub data_dir: PathBuf,
}

pub fn router(state: &AppState) -> Router<AppState> {
    Router::new()
        .route("/session", get(|| async { StatusCode::NO_CONTENT }))
        .route("/overview", get(overview))
        .route("/discover", get(discover))
        .route("/browse", get(browse_folder))
        .route("/projects", post(add_project))
        .route(
            "/projects/{id}",
            patch(update_project).delete(remove_project),
        )
        .route("/groups", post(add_group))
        .route("/groups/{name}", delete(remove_group))
        .route("/groups/{name}/color", put(set_group_color))
        .route("/profiles", post(add_profile))
        .route("/profiles/{id}", delete(remove_profile))
        .route("/settings", patch(update_settings))
        .route("/sessions", post(start_session))
        .route(
            "/sessions/{id}",
            delete(dismiss_session).patch(rename_session),
        )
        .route("/sessions/{id}/ws", get(terminal_socket))
        .route("/hook", post(hook))
        .merge(crate::git_api::routes())
        .merge(crate::scripts::routes())
        .merge(crate::agents::routes())
        .layer(from_fn_with_state(state.guard.clone(), auth::require_token))
}

#[derive(Serialize)]
struct Overview {
    version: &'static str,
    #[serde(flatten)]
    data: Data,
    sessions: Vec<SessionView>,
}

async fn overview(State(state): State<AppState>) -> Json<Overview> {
    Json(Overview {
        version: env!("CARGO_PKG_VERSION"),
        data: state.store.snapshot(),
        sessions: state.sessions.list(),
    })
}

/// Profile folders found next to the harnesses' usual places that are not added yet.
async fn discover(State(state): State<AppState>) -> Json<Vec<Candidate>> {
    let known: Vec<_> = state
        .store
        .snapshot()
        .profiles
        .into_iter()
        .map(|p| (p.harness, p.dir))
        .collect();
    let found = adapters::discover(state.store.home());
    Json(
        found
            .into_iter()
            .filter(|c| {
                !known.iter().any(|(h, d)| {
                    *h == c.harness && std::fs::canonicalize(&c.dir).ok().as_ref() == Some(d)
                })
            })
            .collect(),
    )
}

#[derive(Deserialize)]
struct BrowseQuery {
    /// Folder to list; defaults to the home directory. `~` is expanded.
    path: Option<String>,
    #[serde(default)]
    hidden: bool,
}

async fn browse_folder(
    State(state): State<AppState>,
    Query(query): Query<BrowseQuery>,
) -> Result<Json<Listing>, ApiError> {
    let dir = state.store.folder(query.path.as_deref().unwrap_or("~"))?;
    let listing = browse::list(&dir, query.hidden)
        .map_err(|error| ApiError::invalid(format!("cannot read {}: {error}", dir.display())))?;
    Ok(Json(listing))
}

#[derive(Deserialize)]
struct NewProject {
    path: String,
    name: Option<String>,
    profile: Option<String>,
}

async fn add_project(
    State(state): State<AppState>,
    Json(body): Json<NewProject>,
) -> Result<(StatusCode, Json<crate::store::Project>), ApiError> {
    Ok((
        StatusCode::CREATED,
        Json(
            state
                .store
                .add_project(&body.path, body.name, body.profile)?,
        ),
    ))
}

#[derive(Deserialize)]
struct NewGroup {
    name: String,
}

async fn add_group(
    State(state): State<AppState>,
    Json(body): Json<NewGroup>,
) -> Result<Json<Vec<String>>, ApiError> {
    Ok(Json(state.store.add_group(&body.name)?))
}

#[derive(Deserialize)]
struct ColorBody {
    /// `#rrggbb`; empty clears it.
    color: String,
}

async fn set_group_color(
    State(state): State<AppState>,
    Path(name): Path<String>,
    Json(body): Json<ColorBody>,
) -> Result<StatusCode, ApiError> {
    state.store.set_group_color(&name, Some(&body.color))?;
    Ok(StatusCode::NO_CONTENT)
}

async fn remove_group(
    State(state): State<AppState>,
    Path(name): Path<String>,
) -> Result<Json<Vec<String>>, ApiError> {
    Ok(Json(state.store.remove_group(&name)?))
}

async fn update_project(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(patch): Json<ProjectPatch>,
) -> Result<Json<crate::store::Project>, ApiError> {
    Ok(Json(state.store.update_project(&id, patch)?))
}

async fn remove_project(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    state.store.remove_project(&id)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct NewProfile {
    dir: String,
    name: Option<String>,
    harness: Option<Harness>,
}

async fn add_profile(
    State(state): State<AppState>,
    Json(body): Json<NewProfile>,
) -> Result<(StatusCode, Json<crate::store::Profile>), ApiError> {
    Ok((
        StatusCode::CREATED,
        Json(
            state
                .store
                .add_profile(&body.dir, body.name, body.harness)?,
        ),
    ))
}

async fn remove_profile(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    state.store.remove_profile(&id)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct SettingsPatch {
    notifications: Option<bool>,
}

async fn update_settings(
    State(state): State<AppState>,
    Json(patch): Json<SettingsPatch>,
) -> Result<StatusCode, ApiError> {
    if let Some(enabled) = patch.notifications {
        state.store.set_notifications(enabled)?;
    }
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct NewSession {
    project_id: String,
    profile_id: Option<String>,
    mode: Mode,
    /// Carried over when a stopped session is resumed.
    name: Option<String>,
    /// For `resume`: the conversation to reopen.
    conversation: Option<String>,
}

async fn start_session(
    State(state): State<AppState>,
    Json(body): Json<NewSession>,
) -> Result<(StatusCode, Json<SessionView>), ApiError> {
    let data = state.store.snapshot();
    let project = data
        .projects
        .iter()
        .find(|p| p.id == body.project_id)
        .ok_or_else(|| ApiError::not_found("project"))?;
    if !project.path.is_dir() {
        return Err(ApiError::invalid(format!(
            "{} no longer exists",
            project.path.display()
        )));
    }
    let profile_id = body
        .profile_id
        .or_else(|| project.profile.clone())
        .or_else(|| (data.profiles.len() == 1).then(|| data.profiles[0].id.clone()))
        .ok_or_else(|| ApiError::invalid("choose a profile for this session"))?;
    let profile = data
        .profiles
        .iter()
        .find(|p| p.id == profile_id)
        .ok_or_else(|| ApiError::not_found("profile"))?;
    if !profile.dir.is_dir() {
        return Err(ApiError::invalid(format!(
            "profile folder {} no longer exists",
            profile.dir.display()
        )));
    }

    let id = state.sessions.new_id();
    let harness = profile.harness;
    // Claude lets us choose the id of a new conversation, so it is known from the first moment.
    let conversation = match (body.mode, harness, body.conversation) {
        (Mode::Resume, _, Some(given)) if sessions::valid_conversation(&given) => Some(given),
        (Mode::Resume, _, Some(_)) => {
            return Err(ApiError::invalid("conversation id is not valid"));
        }
        (Mode::New, Harness::Claude, _) => Some(sessions::new_uuid()),
        _ => None,
    };
    let mut env = vec![
        ("HELM_CORE_SESSION".to_string(), id.clone()),
        ("HELM_CORE_PORT".to_string(), state.port.to_string()),
        (
            "HELM_CORE_DATA_DIR".to_string(),
            state.data_dir.to_string_lossy().into_owned(),
        ),
    ];
    env.extend(
        harness
            .profile_env(&profile.dir, state.store.home())
            .map(|(key, value)| (key.to_string(), value)),
    );
    let spec = Spec {
        program: harness.program(),
        args: harness.args(
            body.mode,
            conversation.as_deref(),
            &Reporting { exe: &state.exe },
        ),
        cwd: project.path.clone(),
        env,
    };
    let meta = SessionMeta {
        id,
        project_id: project.id.clone(),
        project_name: project.name.clone(),
        profile_id: profile.id.clone(),
        profile_name: profile.name.clone(),
        harness,
        mode: body.mode,
        started_ms: now_ms(),
        name: clean_name(body.name.as_deref())?,
        conversation,
        script: None,
    };
    let session = state.sessions.start(meta, spec)?;
    Ok((StatusCode::CREATED, Json(session.view())))
}

#[derive(Deserialize)]
struct RenameBody {
    /// Empty or null clears the name.
    name: Option<String>,
}

async fn rename_session(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<RenameBody>,
) -> Result<Json<SessionView>, ApiError> {
    Ok(Json(state.sessions.rename(&id, body.name.as_deref())?))
}

async fn dismiss_session(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    state.sessions.dismiss(&id)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct HookBody {
    session: String,
    event: HookKind,
    agent_id: Option<String>,
    agent_type: Option<String>,
    conversation: Option<String>,
}

async fn hook(State(state): State<AppState>, Json(body): Json<HookBody>) -> StatusCode {
    match state.sessions.get(&body.session) {
        Some(session) => {
            if body
                .conversation
                .as_deref()
                .is_some_and(|id| session.set_conversation(id))
            {
                state.sessions.persist();
            }
            session.apply_hook(
                body.event,
                body.agent_id
                    .map(|id| (id, body.agent_type.unwrap_or_else(|| "agent".into()))),
            );
            StatusCode::NO_CONTENT
        }
        None => StatusCode::NOT_FOUND,
    }
}

async fn terminal_socket(
    State(state): State<AppState>,
    Path(id): Path<String>,
    upgrade: WebSocketUpgrade,
) -> Result<axum::response::Response, ApiError> {
    let session = state
        .sessions
        .get(&id)
        .ok_or_else(|| ApiError::not_found("session"))?;
    Ok(upgrade
        .max_message_size(1 << 20)
        .on_upgrade(move |socket| terminal(socket, session)))
}

#[derive(Deserialize)]
struct Resize {
    cols: u16,
    rows: u16,
}

/// Binary frames are keystrokes in and terminal output out; text frames carry control messages.
async fn terminal(mut socket: WebSocket, session: Arc<Session>) {
    let (replay, mut rx, exited) = session.attach();
    let exit_frame =
        |code: i32| Message::Text(serde_json::json!({ "exit": code }).to_string().into());
    if !replay.is_empty() && socket.send(Message::Binary(replay.into())).await.is_err() {
        return;
    }
    if let Some(code) = exited {
        let _ = socket.send(exit_frame(code)).await;
        return;
    }
    loop {
        tokio::select! {
            outgoing = rx.recv() => match outgoing {
                Ok(Msg::Data(bytes)) => {
                    if socket.send(Message::Binary(bytes.to_vec().into())).await.is_err() {
                        break;
                    }
                }
                Ok(Msg::Exit(code)) => {
                    let _ = socket.send(exit_frame(code)).await;
                    break;
                }
                // Too slow to keep up: drop the connection; the client reconnects and gets a replay.
                Err(_) => break,
            },
            incoming = socket.recv() => match incoming {
                Some(Ok(Message::Binary(bytes))) => {
                    if session.write(&bytes).is_err() {
                        break;
                    }
                }
                Some(Ok(Message::Text(text))) => {
                    if let Ok(Resize { cols, rows }) = serde_json::from_str(&text) {
                        session.resize(cols, rows);
                    }
                }
                Some(Ok(Message::Close(_))) | Some(Err(_)) | None => break,
                Some(Ok(_)) => {}
            },
        }
    }
}
