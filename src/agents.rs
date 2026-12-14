//! Managing the agent profiles: their instructions file (AGENTS.md / CLAUDE.md), MCP servers, a
//! terminal that signs in or works inside the profile, and opening folders in the file manager.
//! Reading is done here; changing MCP servers goes through the tool's own `mcp add|remove`, so the
//! tool writes its own config the way it expects.

use std::{path::PathBuf, process::Stdio, time::Duration};

use axum::{
    Json, Router,
    extract::{Path, State},
    http::StatusCode,
    routing::{get, post},
};
use serde::{Deserialize, Serialize};

use crate::{
    adapters::{Harness, Mode},
    api::AppState,
    error::ApiError,
    scripts::{shell_args, shell_interactive_args, user_shell},
    sessions::{SessionMeta, SessionView, Spec, now_ms},
    store::{Profile, Project, write_atomic},
};

const MAX_INSTRUCTIONS_BYTES: usize = 1024 * 1024;
const CLI_TIMEOUT: Duration = Duration::from_secs(30);

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/profiles/create", post(create))
        .route(
            "/profiles/{id}/instructions",
            get(read_instructions).put(write_instructions),
        )
        .route("/profiles/{id}/mcp", get(list_mcp).post(add_mcp))
        .route(
            "/profiles/{id}/mcp/{name}",
            axum::routing::delete(remove_mcp),
        )
        .route("/profiles/{id}/open", post(open_profile))
        .route("/profiles/{id}/terminal", post(profile_terminal))
        .route("/projects/{id}/open", post(open_project))
        .route("/projects/{id}/terminal", post(project_terminal))
}

fn find_profile(state: &AppState, id: &str) -> Result<Profile, ApiError> {
    state
        .store
        .snapshot()
        .profiles
        .into_iter()
        .find(|p| p.id == id)
        .ok_or_else(|| ApiError::not_found("profile"))
}

fn find_project(state: &AppState, id: &str) -> Result<Project, ApiError> {
    state
        .store
        .snapshot()
        .projects
        .into_iter()
        .find(|p| p.id == id)
        .ok_or_else(|| ApiError::not_found("project"))
}

#[derive(Deserialize)]
struct NewProfile {
    name: String,
    harness: Harness,
    dir: Option<String>,
}

async fn create(
    State(state): State<AppState>,
    Json(body): Json<NewProfile>,
) -> Result<(StatusCode, Json<Profile>), ApiError> {
    let profile = state
        .store
        .create_profile(&body.name, body.harness, body.dir.as_deref())?;
    Ok((StatusCode::CREATED, Json(profile)))
}

// ---- instructions file -------------------------------------------------------------------------

/// Codex reads AGENTS.md from its home, Claude Code reads CLAUDE.md from its config folder.
fn instructions_file(profile: &Profile) -> PathBuf {
    profile.dir.join(match profile.harness {
        Harness::Claude => "CLAUDE.md",
        _ => "AGENTS.md",
    })
}

fn modified_ms(path: &std::path::Path) -> Option<u64> {
    let time = std::fs::metadata(path).ok()?.modified().ok()?;
    time.duration_since(std::time::UNIX_EPOCH)
        .ok()
        .map(|d| d.as_millis() as u64)
}

#[derive(Serialize)]
struct Instructions {
    path: PathBuf,
    exists: bool,
    text: String,
    /// Sent back when saving, so a change made elsewhere meanwhile is not overwritten silently.
    modified_ms: Option<u64>,
}

async fn read_instructions(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<Instructions>, ApiError> {
    let path = instructions_file(&find_profile(&state, &id)?);
    let (exists, text) = match std::fs::read_to_string(&path) {
        Ok(text) => (true, text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (false, String::new()),
        Err(e) => return Err(anyhow::Error::from(e).into()),
    };
    Ok(Json(Instructions {
        modified_ms: modified_ms(&path),
        path,
        exists,
        text,
    }))
}

#[derive(Deserialize)]
struct SaveInstructions {
    text: String,
    modified_ms: Option<u64>,
}

async fn write_instructions(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<SaveInstructions>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let path = instructions_file(&find_profile(&state, &id)?);
    save_instructions(&path, &body.text, body.modified_ms)?;
    Ok(Json(
        serde_json::json!({ "modified_ms": modified_ms(&path) }),
    ))
}

fn save_instructions(
    path: &std::path::Path,
    text: &str,
    expected: Option<u64>,
) -> Result<(), ApiError> {
    if text.len() > MAX_INSTRUCTIONS_BYTES {
        return Err(ApiError::invalid("the file is over 1 MB"));
    }
    if modified_ms(path) != expected {
        return Err(ApiError::conflict(
            "this file changed somewhere else since you opened it; reload it first",
        ));
    }
    // A symlinked file (shared between profiles, say) keeps its link: write to what it points at.
    let target = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    write_atomic(&target, text)?;
    Ok(())
}

// ---- MCP servers -------------------------------------------------------------------------------

#[derive(Serialize, Debug, PartialEq)]
pub struct McpServer {
    pub name: String,
    pub kind: &'static str,
    /// The command line or the address, for display.
    pub detail: String,
}

fn parse_codex_mcp(config: &str) -> Vec<McpServer> {
    let Ok(root) = toml::from_str::<toml::Table>(config) else {
        return Vec::new();
    };
    let Some(toml::Value::Table(servers)) = root.get("mcp_servers") else {
        return Vec::new();
    };
    servers
        .iter()
        .map(|(name, server)| {
            let text = |key: &str| server.get(key).and_then(|v| v.as_str());
            match text("url") {
                Some(url) => McpServer {
                    name: name.clone(),
                    kind: "http",
                    detail: url.into(),
                },
                None => {
                    let args = server
                        .get("args")
                        .and_then(|a| a.as_array())
                        .into_iter()
                        .flatten()
                        .filter_map(|a| a.as_str());
                    let line: Vec<&str> = text("command").into_iter().chain(args).collect();
                    McpServer {
                        name: name.clone(),
                        kind: "stdio",
                        detail: line.join(" "),
                    }
                }
            }
        })
        .collect()
}

fn parse_claude_mcp(json: &str) -> Vec<McpServer> {
    let Ok(root) = serde_json::from_str::<serde_json::Value>(json) else {
        return Vec::new();
    };
    let Some(servers) = root["mcpServers"].as_object() else {
        return Vec::new();
    };
    servers
        .iter()
        .map(|(name, server)| match server["url"].as_str() {
            Some(url) => McpServer {
                name: name.clone(),
                kind: "http",
                detail: url.into(),
            },
            None => {
                let args = server["args"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|a| a.as_str());
                let line: Vec<&str> = server["command"].as_str().into_iter().chain(args).collect();
                McpServer {
                    name: name.clone(),
                    kind: "stdio",
                    detail: line.join(" "),
                }
            }
        })
        .collect()
}

/// Claude keeps user-level MCP servers in `.claude.json`: in the home folder for the default
/// profile, inside the profile's folder for any other.
fn claude_json(profile: &Profile, home: &std::path::Path) -> PathBuf {
    let default = home.join(".claude");
    if std::fs::canonicalize(&profile.dir).ok() == std::fs::canonicalize(&default).ok() {
        home.join(".claude.json")
    } else {
        profile.dir.join(".claude.json")
    }
}

fn read_mcp(profile: &Profile, home: &std::path::Path) -> Vec<McpServer> {
    let (file, parse): (PathBuf, fn(&str) -> Vec<McpServer>) = match profile.harness {
        Harness::Claude => (claude_json(profile, home), parse_claude_mcp),
        _ => (profile.dir.join("config.toml"), parse_codex_mcp),
    };
    std::fs::read_to_string(file)
        .map(|t| parse(&t))
        .unwrap_or_default()
}

async fn list_mcp(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<Vec<McpServer>>, ApiError> {
    let profile = find_profile(&state, &id)?;
    Ok(Json(read_mcp(&profile, state.store.home())))
}

/// Words of a command line; single or double quotes group words. No other shell syntax.
pub fn split_command(line: &str) -> Result<Vec<String>, ApiError> {
    let (mut words, mut word, mut quote, mut has_word) = (Vec::new(), String::new(), None, false);
    for c in line.chars() {
        match (c, quote) {
            ('\'' | '"', None) => (quote, has_word) = (Some(c), true),
            (q, Some(open)) if q == open => quote = None,
            (c, None) if c.is_whitespace() => {
                if has_word {
                    words.push(std::mem::take(&mut word));
                    has_word = false;
                }
            }
            (c, _) => {
                word.push(c);
                has_word = true;
            }
        }
    }
    if quote.is_some() {
        return Err(ApiError::invalid("a quote in the command is not closed"));
    }
    if has_word {
        words.push(word);
    }
    Ok(words)
}

#[derive(Deserialize)]
struct NewMcp {
    name: String,
    /// An address for a streamable-HTTP server, or...
    url: Option<String>,
    /// ...a command line for a local one.
    command: Option<String>,
    /// `KEY=value` entries for a local server.
    #[serde(default)]
    env: Vec<String>,
}

fn valid_name(name: &str) -> bool {
    // Must not start with "-": the name sits on a command line and would read as an option.
    (1..=40).contains(&name.len())
        && name.starts_with(|c: char| c.is_ascii_alphanumeric())
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn valid_env(entry: &str) -> bool {
    entry.split_once('=').is_some_and(|(key, _)| {
        key.chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    })
}

/// The arguments of `codex mcp add` / `claude mcp add` for a checked request.
fn add_args(harness: Harness, new: &NewMcp) -> Result<Vec<String>, ApiError> {
    if !valid_name(&new.name) {
        return Err(ApiError::invalid(
            "a name is 1 to 40 letters, digits, - or _",
        ));
    }
    let s = |v: &str| v.to_string();
    let mut args = vec![s("mcp"), s("add")];
    if harness == Harness::Claude {
        args.extend([s("--scope"), s("user")]);
    }
    match (
        new.url.as_deref().map(str::trim).filter(|u| !u.is_empty()),
        new.command
            .as_deref()
            .map(str::trim)
            .filter(|c| !c.is_empty()),
    ) {
        (Some(url), None) => {
            if !(url.starts_with("https://") || url.starts_with("http://")) {
                return Err(ApiError::invalid(
                    "an address starts with http:// or https://",
                ));
            }
            match harness {
                Harness::Claude => args.extend([s("--transport"), s("http"), s(&new.name), s(url)]),
                _ => args.extend([s(&new.name), s("--url"), s(url)]),
            }
        }
        (None, Some(command)) => {
            let words = split_command(command)?;
            if words.is_empty() {
                return Err(ApiError::invalid("give a command"));
            }
            if let Some(bad) = new.env.iter().find(|e| !valid_env(e)) {
                return Err(ApiError::invalid(format!("“{bad}” is not KEY=value")));
            }
            args.push(s(&new.name));
            for entry in &new.env {
                args.extend([
                    s(if harness == Harness::Claude {
                        "-e"
                    } else {
                        "--env"
                    }),
                    entry.clone(),
                ]);
            }
            args.push(s("--"));
            args.extend(words);
        }
        _ => return Err(ApiError::invalid("give either an address or a command")),
    }
    Ok(args)
}

async fn run_cli(state: &AppState, profile: &Profile, args: &[String]) -> Result<(), ApiError> {
    let mut command = tokio::process::Command::new(profile.harness.program());
    command
        .args(args)
        .current_dir(state.store.home())
        .stdin(Stdio::null())
        .kill_on_drop(true);
    if let Some((key, value)) = profile
        .harness
        .profile_env(&profile.dir, state.store.home())
    {
        command.env(key, value);
    }
    let output = tokio::time::timeout(CLI_TIMEOUT, command.output())
        .await
        .map_err(|_| ApiError::invalid("the tool did not answer within 30 seconds"))?
        .map_err(|e| {
            ApiError::invalid(format!("cannot run `{}`: {e}", profile.harness.program()))
        })?;
    if output.status.success() {
        return Ok(());
    }
    let text = String::from_utf8_lossy(&output.stderr);
    let text = if text.trim().is_empty() {
        String::from_utf8_lossy(&output.stdout)
    } else {
        text
    };
    Err(ApiError::invalid(text.trim().to_string()))
}

async fn add_mcp(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<NewMcp>,
) -> Result<StatusCode, ApiError> {
    let profile = find_profile(&state, &id)?;
    if read_mcp(&profile, state.store.home())
        .iter()
        .any(|s| s.name == body.name)
    {
        return Err(ApiError::conflict(format!(
            "there is already a server called “{}”",
            body.name
        )));
    }
    run_cli(&state, &profile, &add_args(profile.harness, &body)?).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn remove_mcp(
    State(state): State<AppState>,
    Path((id, name)): Path<(String, String)>,
) -> Result<StatusCode, ApiError> {
    let profile = find_profile(&state, &id)?;
    if !read_mcp(&profile, state.store.home())
        .iter()
        .any(|s| s.name == name)
    {
        return Err(ApiError::not_found("server"));
    }
    let mut args = vec!["mcp".to_string(), "remove".into()];
    if profile.harness == Harness::Claude {
        args.extend(["--scope".to_string(), "user".into()]);
    }
    args.push(name);
    run_cli(&state, &profile, &args).await?;
    Ok(StatusCode::NO_CONTENT)
}

// ---- folders and terminals ---------------------------------------------------------------------

fn open_in_file_manager(path: &std::path::Path) -> Result<(), ApiError> {
    if !path.is_dir() {
        return Err(ApiError::invalid(format!(
            "{} does not exist",
            path.display()
        )));
    }
    let opener = if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    let mut child = std::process::Command::new(opener)
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| ApiError::invalid(format!("cannot run `{opener}`: {e}")))?;
    // Some file managers stay attached; wait elsewhere so the daemon collects the process.
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

async fn open_profile(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    open_in_file_manager(&find_profile(&state, &id)?.dir)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn open_project(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    open_in_file_manager(&find_project(&state, &id)?.path)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, Default)]
struct TerminalBody {
    /// Run the tool's sign-in instead of a plain shell.
    #[serde(default)]
    login: bool,
}

fn login_command(harness: Harness) -> Option<String> {
    match harness {
        Harness::Codex => Some(format!("{} login", harness.program())),
        Harness::Claude => Some(format!("{} auth login", harness.program())),
        Harness::Task => None,
    }
}

fn start_terminal(
    state: &AppState,
    cwd: PathBuf,
    env: Vec<(String, String)>,
    command: Option<String>,
    meta: SessionMeta,
) -> Result<(StatusCode, Json<SessionView>), ApiError> {
    if !cwd.is_dir() {
        return Err(ApiError::invalid(format!(
            "{} does not exist",
            cwd.display()
        )));
    }
    let shell = user_shell();
    let args = match &command {
        Some(command) => shell_args(&shell, command),
        None => shell_interactive_args(&shell),
    };
    let session = state.sessions.start(
        meta,
        Spec {
            program: shell,
            args,
            cwd,
            env,
        },
    )?;
    session.mark_running();
    Ok((StatusCode::CREATED, Json(session.view())))
}

async fn profile_terminal(
    State(state): State<AppState>,
    Path(id): Path<String>,
    body: Option<Json<TerminalBody>>,
) -> Result<(StatusCode, Json<SessionView>), ApiError> {
    let profile = find_profile(&state, &id)?;
    let login = body.is_some_and(|b| b.login);
    let env = profile
        .harness
        .profile_env(&profile.dir, state.store.home())
        .map(|(k, v)| vec![(k.to_string(), v)])
        .unwrap_or_default();
    let meta = SessionMeta {
        id: state.sessions.new_id(),
        project_id: format!("profile:{}", profile.id),
        project_name: format!("{} (profile)", profile.name),
        profile_id: profile.id.clone(),
        profile_name: String::new(),
        harness: Harness::Task,
        mode: Mode::New,
        started_ms: now_ms(),
        name: Some(if login {
            "Sign in".to_string()
        } else {
            "Terminal".to_string()
        }),
        conversation: None,
        script: None,
    };
    start_terminal(
        &state,
        profile.dir.clone(),
        env,
        login.then(|| login_command(profile.harness)).flatten(),
        meta,
    )
}

async fn project_terminal(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<(StatusCode, Json<SessionView>), ApiError> {
    let project = find_project(&state, &id)?;
    let meta = SessionMeta {
        id: state.sessions.new_id(),
        project_id: project.id.clone(),
        project_name: project.name.clone(),
        profile_id: String::new(),
        profile_name: String::new(),
        harness: Harness::Task,
        mode: Mode::New,
        started_ms: now_ms(),
        name: Some("Terminal".to_string()),
        conversation: None,
        script: None,
    };
    start_terminal(&state, project.path.clone(), Vec::new(), None, meta)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn new(name: &str, url: Option<&str>, command: Option<&str>, env: &[&str]) -> NewMcp {
        NewMcp {
            name: name.into(),
            url: url.map(Into::into),
            command: command.map(Into::into),
            env: env.iter().map(|e| e.to_string()).collect(),
        }
    }

    #[test]
    fn splits_command_lines_with_quotes() {
        assert_eq!(
            split_command(r#"npx -y "my server" 'a b' ''"#).unwrap(),
            ["npx", "-y", "my server", "a b", ""]
        );
        assert!(split_command("echo 'oops").is_err());
        assert!(split_command("   ").unwrap().is_empty());
    }

    #[test]
    fn builds_the_add_commands_each_tool_expects() {
        let local = new("db", None, Some("node srv.js --x"), &["K=v"]);
        assert_eq!(
            add_args(Harness::Codex, &local).unwrap().join(" "),
            "mcp add db --env K=v -- node srv.js --x"
        );
        assert_eq!(
            add_args(Harness::Claude, &local).unwrap().join(" "),
            "mcp add --scope user db -e K=v -- node srv.js --x"
        );
        let remote = new("web", Some("https://x.dev/mcp"), None, &[]);
        assert_eq!(
            add_args(Harness::Codex, &remote).unwrap().join(" "),
            "mcp add web --url https://x.dev/mcp"
        );
        assert_eq!(
            add_args(Harness::Claude, &remote).unwrap().join(" "),
            "mcp add --scope user --transport http web https://x.dev/mcp"
        );
        // Nothing that could be read as an option, and exactly one of address or command.
        assert!(add_args(Harness::Codex, &new("--x", None, Some("a"), &[])).is_err());
        assert!(add_args(Harness::Codex, &new("a", Some("ftp://x"), None, &[])).is_err());
        assert!(add_args(Harness::Codex, &new("a", Some("https://x"), Some("b"), &[])).is_err());
        assert!(add_args(Harness::Codex, &new("a", None, Some("b"), &["noequals"])).is_err());
        assert!(add_args(Harness::Codex, &new("a", None, Some("b"), &["--rm=1"])).is_err());
    }

    #[test]
    fn reads_the_servers_both_tools_have_configured() {
        let codex = "[mcp_servers.web]\nurl = \"https://x.dev/mcp\"\n[mcp_servers.db]\ncommand = \"node\"\nargs = [\"a.js\", \"--x\"]\n[mcp_servers.db.tools.t]\napproval_mode = \"approve\"\n";
        assert_eq!(
            parse_codex_mcp(codex),
            [
                McpServer {
                    name: "db".into(),
                    kind: "stdio",
                    detail: "node a.js --x".into()
                },
                McpServer {
                    name: "web".into(),
                    kind: "http",
                    detail: "https://x.dev/mcp".into()
                },
            ]
        );
        let claude = r#"{"mcpServers":{"a":{"type":"http","url":"https://a.dev"},"b":{"command":"npx","args":["-y","b"]}},"other":1}"#;
        assert_eq!(parse_claude_mcp(claude).len(), 2);
        assert!(parse_claude_mcp("not json").is_empty() && parse_codex_mcp("= =").is_empty());
    }

    #[test]
    fn saving_instructions_refuses_to_overwrite_a_file_changed_elsewhere_and_keeps_symlinks() {
        let dir = std::env::temp_dir().join(format!("helm-core-agents-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("AGENTS.md");
        save_instructions(&file, "one", None).unwrap();
        assert!(
            save_instructions(&file, "again", None).is_err(),
            "exists but opened as new"
        );
        let seen = modified_ms(&file);
        save_instructions(&file, "two", seen).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(&file, "changed elsewhere").unwrap();
        assert!(save_instructions(&file, "three", seen).is_err());
        let shared = dir.join("shared.md");
        std::fs::write(&shared, "s").unwrap();
        let link = dir.join("CLAUDE.md");
        std::os::unix::fs::symlink(&shared, &link).unwrap();
        save_instructions(&link, "via link", modified_ms(&link)).unwrap();
        assert!(
            std::fs::symlink_metadata(&link)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(std::fs::read_to_string(&shared).unwrap(), "via link");
        assert!(
            save_instructions(
                &file,
                &"x".repeat(MAX_INSTRUCTIONS_BYTES + 1),
                modified_ms(&file)
            )
            .is_err()
        );
    }
}
