//! Project commands: a script is an ordered list of shell commands, each running in its own
//! terminal so its output stays readable. Stopping sends Ctrl+C, or runs the command the owner
//! gave for it, and kills what is still alive afterwards.

use std::{
    collections::HashMap,
    sync::{Arc, LazyLock, Mutex},
    time::Duration,
};

use axum::{
    Json, Router,
    extract::{Path, State},
    http::StatusCode,
    routing::{post, put},
};

use crate::{
    adapters::{Harness, Mode},
    api::AppState,
    error::ApiError,
    sessions::{Manager, ScriptRun, Session, SessionMeta, Spec, now_ms},
    store::{Project, Script},
};

/// Bumped by every Start and Stop of a script, so a start that is still working through its later
/// commands notices it was stopped or replaced.
static RUNS: LazyLock<Mutex<HashMap<(String, String), u64>>> = LazyLock::new(Default::default);

fn bump(project: &str, script: &str) -> u64 {
    let mut runs = RUNS.lock().unwrap();
    let n = runs.entry((project.into(), script.into())).or_default();
    *n += 1;
    *n
}

fn is_current(project: &str, script: &str, run: u64) -> bool {
    RUNS.lock().unwrap().get(&(project.into(), script.into())) == Some(&run)
}

const CTRL_C_GRACE: Duration = Duration::from_secs(10);
const STOP_COMMAND_GRACE: Duration = Duration::from_secs(30);

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/projects/{id}/scripts", put(save))
        .route("/projects/{id}/scripts/{script}/start", post(start))
        .route("/projects/{id}/scripts/{script}/stop", post(stop))
}

async fn save(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(scripts): Json<Vec<Script>>,
) -> Result<Json<Vec<Script>>, ApiError> {
    Ok(Json(state.store.set_scripts(&id, scripts)?))
}

fn find(
    state: &AppState,
    project_id: &str,
    script_id: &str,
) -> Result<(Project, Script), ApiError> {
    let project = state
        .store
        .snapshot()
        .projects
        .into_iter()
        .find(|p| p.id == project_id)
        .ok_or_else(|| ApiError::not_found("project"))?;
    let script = project
        .scripts
        .iter()
        .find(|s| s.id == script_id)
        .cloned()
        .ok_or_else(|| ApiError::not_found("script"))?;
    Ok((project, script))
}

/// The owner's own shell, so `npm`, `nvm` and the like resolve as they do in their terminal; the
/// daemon itself may run with a bare service environment.
pub fn user_shell() -> String {
    std::env::var("SHELL")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "/bin/sh".into())
}

/// Flags that make the shell read the owner's profile files, for shells that have them.
fn login_flags(shell: &str) -> &'static [&'static str] {
    match shell.rsplit('/').next().unwrap_or(shell) {
        "bash" | "zsh" | "fish" | "ksh" => &["-l", "-i"],
        _ => &[],
    }
}

/// Arguments that run `command` in the owner's shell.
pub fn shell_args(shell: &str, command: &str) -> Vec<String> {
    login_flags(shell)
        .iter()
        .copied()
        .chain(["-c", command])
        .map(String::from)
        .collect()
}

/// Arguments for an interactive shell with nothing to run.
pub fn shell_interactive_args(shell: &str) -> Vec<String> {
    login_flags(shell).iter().map(|f| f.to_string()).collect()
}

fn launch(
    sessions: &Manager,
    shell: &str,
    project: &Project,
    script: &Script,
    step: usize,
) -> Result<(), ApiError> {
    let command = &script.steps[step].command;
    let name = if script.steps.len() > 1 {
        format!("{} · {command}", script.name)
    } else {
        script.name.clone()
    };
    let meta = SessionMeta {
        id: sessions.new_id(),
        project_id: project.id.clone(),
        project_name: project.name.clone(),
        profile_id: String::new(),
        profile_name: String::new(),
        harness: Harness::Task,
        mode: Mode::New,
        started_ms: now_ms(),
        name: Some(name.chars().take(80).collect()),
        conversation: None,
        script: Some(ScriptRun {
            id: script.id.clone(),
            step,
        }),
    };
    let session = sessions.start(
        meta,
        Spec {
            program: shell.to_string(),
            args: shell_args(shell, command),
            cwd: project.path.clone(),
            env: Vec::new(),
        },
    )?;
    session.mark_running();
    Ok(())
}

async fn start(
    State(state): State<AppState>,
    Path((project_id, script_id)): Path<(String, String)>,
) -> Result<StatusCode, ApiError> {
    let (project, script) = find(&state, &project_id, &script_id)?;
    if !project.path.is_dir() {
        return Err(ApiError::invalid(format!(
            "{} no longer exists",
            project.path.display()
        )));
    }
    let previous = state.sessions.script_sessions(&project_id, &script_id);
    if previous.iter().any(|s| s.is_running()) {
        return Err(ApiError::conflict(format!(
            "“{}” is already running",
            script.name
        )));
    }
    for old in previous {
        state.sessions.dismiss(&old.meta.id)?;
    }
    let shell = user_shell();
    launch(&state.sessions, &shell, &project, &script, 0)?;
    let run = bump(&project_id, &script_id);
    if script.steps.len() > 1 {
        tokio::spawn(launch_rest(
            state.sessions.clone(),
            shell,
            project,
            script,
            run,
        ));
    }
    Ok(StatusCode::NO_CONTENT)
}

/// Starts the later commands one by one, each after the delay set on the one before. A command
/// that already finished successfully (`docker compose up -d` does) does not hold the rest back;
/// one that failed, or a Stop or a new Start, ends the sequence.
async fn launch_rest(
    sessions: Arc<Manager>,
    shell: String,
    project: Project,
    script: Script,
    run: u64,
) {
    for step in 1..script.steps.len() {
        tokio::time::sleep(Duration::from_secs(
            script.steps[step - 1].delay_secs.into(),
        ))
        .await;
        if !is_current(&project.id, &script.id, run) {
            return;
        }
        let failed = sessions
            .script_sessions(&project.id, &script.id)
            .iter()
            .any(|s| {
                s.meta.script.as_ref().is_some_and(|r| r.step == step - 1)
                    && s.exit_code().is_some_and(|code| code != 0)
            });
        if failed {
            eprintln!(
                "step {step} of “{}” failed; the later commands were not started",
                script.name
            );
            return;
        }
        if let Err(error) = launch(&sessions, &shell, &project, &script, step) {
            eprintln!(
                "cannot start step {} of “{}”: {error:?}",
                step + 1,
                script.name
            );
            return;
        }
    }
}

async fn stop(
    State(state): State<AppState>,
    Path((project_id, script_id)): Path<(String, String)>,
) -> Result<StatusCode, ApiError> {
    let (project, script) = find(&state, &project_id, &script_id)?;
    bump(&project_id, &script_id);
    let running: Vec<_> = state
        .sessions
        .script_sessions(&project_id, &script_id)
        .into_iter()
        .filter(|s| s.is_running())
        .collect();
    tokio::spawn(async move {
        // Last started stops first: the app goes down before the database it uses.
        // A step with a stop command is stopped even when its start command already exited
        // (`docker compose up -d` leaves things running but ends itself).
        for (index, step) in script.steps.iter().enumerate().rev() {
            let session = running
                .iter()
                .find(|s| s.meta.script.as_ref().map_or(0, |r| r.step) == index);
            if step.stop.is_some() || session.is_some() {
                stop_one(session.map(|s| &**s), step.stop.clone(), &project).await;
            }
        }
    });
    Ok(StatusCode::NO_CONTENT)
}

async fn stop_one(session: Option<&Session>, stop: Option<String>, project: &Project) {
    let grace = match &stop {
        Some(command) => {
            let shell = user_shell();
            let run = tokio::process::Command::new(&shell)
                .args(shell_args(&shell, command))
                .current_dir(&project.path)
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .kill_on_drop(true)
                .status();
            if tokio::time::timeout(STOP_COMMAND_GRACE, run).await.is_err() {
                eprintln!("stop command timed out: {command}");
            }
            STOP_COMMAND_GRACE
        }
        None => {
            if let Some(session) = session {
                let _ = session.write(b"\x03");
            }
            CTRL_C_GRACE
        }
    };
    let deadline = tokio::time::Instant::now() + grace;
    let Some(session) = session else { return };
    while session.is_running() {
        if tokio::time::Instant::now() >= deadline {
            session.kill();
            return;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Step;

    fn project() -> Project {
        Project {
            id: "p".into(),
            name: "proj".into(),
            path: std::env::temp_dir(),
            profile: None,
            muted: false,
            scripts: Vec::new(),
            group: None,
            color: None,
        }
    }

    fn script(commands: &[&str]) -> Script {
        Script {
            id: "s".into(),
            name: "dev".into(),
            steps: commands
                .iter()
                .map(|c| Step {
                    command: c.to_string(),
                    stop: None,
                    delay_secs: 0,
                })
                .collect(),
        }
    }

    fn manager() -> (std::path::PathBuf, Arc<Manager>) {
        let dir = std::env::temp_dir().join(format!("helm-core-scripts-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        (dir.clone(), Manager::load(&dir).unwrap())
    }

    #[test]
    fn login_shells_for_known_shells_only() {
        assert_eq!(shell_args("/bin/bash", "x"), ["-l", "-i", "-c", "x"]);
        assert_eq!(shell_args("/bin/sh", "x"), ["-c", "x"]);
    }

    #[tokio::test]
    async fn ctrl_c_stops_a_running_command_and_it_is_not_saved() {
        let (dir, sessions) = manager();
        let (project, script) = (project(), script(&["sleep 60"]));
        launch(&sessions, "/bin/sh", &project, &script, 0).unwrap();
        let run = sessions.script_sessions("p", "s").remove(0);
        assert!(run.is_running());
        stop_one(Some(&run), None, &project).await;
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert!(!run.is_running());
        assert!(
            !std::fs::read_to_string(dir.join("sessions.json"))
                .unwrap()
                .contains("sleep")
        );
    }

    #[tokio::test]
    async fn a_stop_command_is_used_instead_of_ctrl_c() {
        let (_dir, sessions) = manager();
        let marker = std::env::temp_dir().join(format!("helm-core-stop-{}", std::process::id()));
        let _ = std::fs::remove_file(&marker);
        // Ignores Ctrl+C; only the stop command (which ends it via the marker file) can stop it.
        let wait = format!(
            "trap '' INT; while [ ! -e {} ]; do sleep 0.1; done",
            marker.display()
        );
        let (project, script) = (project(), script(&[&wait]));
        launch(&sessions, "/bin/sh", &project, &script, 0).unwrap();
        let run = sessions.script_sessions("p", "s").remove(0);
        stop_one(
            Some(&run),
            Some(format!("touch {}", marker.display())),
            &project,
        )
        .await;
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert!(!run.is_running());
        let _ = std::fs::remove_file(&marker);
    }

    #[tokio::test]
    async fn the_stop_command_runs_even_when_nothing_is_running() {
        let marker =
            std::env::temp_dir().join(format!("helm-core-detached-{}", std::process::id()));
        stop_one(
            None,
            Some(format!("touch {}", marker.display())),
            &project(),
        )
        .await;
        assert!(marker.exists());
        let _ = std::fs::remove_file(&marker);
    }

    async fn run_all(name: &str, commands: &[&str]) -> (std::path::PathBuf, Arc<Manager>) {
        let dir = std::env::temp_dir().join(format!("helm-core-seq-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let sessions = Manager::load(&dir).unwrap();
        let mut script = script(commands);
        script.id = format!("seq-{name}");
        let project = project();
        launch(&sessions, "/bin/sh", &project, &script, 0).unwrap();
        let run = bump("p", &script.id);
        launch_rest(sessions.clone(), "/bin/sh".into(), project, script, run).await;
        (dir, sessions)
    }

    #[tokio::test]
    async fn later_commands_start_after_an_earlier_one_exits_successfully() {
        let a = std::env::temp_dir().join(format!("helm-core-seq-a-{}", std::process::id()));
        let b = std::env::temp_dir().join(format!("helm-core-seq-b-{}", std::process::id()));
        let (ca, cb) = (
            format!("touch {}", a.display()),
            format!("touch {}", b.display()),
        );
        run_all("ok", &["true", &ca, &cb]).await;
        tokio::time::sleep(Duration::from_millis(800)).await;
        assert!(a.exists() && b.exists());
        let _ = (std::fs::remove_file(&a), std::fs::remove_file(&b));
    }

    #[tokio::test]
    async fn a_failed_command_holds_back_the_rest() {
        let m = std::env::temp_dir().join(format!("helm-core-seq-m-{}", std::process::id()));
        let _ = std::fs::remove_file(&m);
        let touch = format!("touch {}", m.display());
        run_all("fail", &["exit 3", &touch]).await;
        tokio::time::sleep(Duration::from_millis(800)).await;
        assert!(!m.exists());
    }
}
