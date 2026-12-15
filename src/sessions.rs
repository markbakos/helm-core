//! Agent sessions: each runs in a pseudo-terminal owned by the daemon, streamed to browsers, with
//! recent output kept so a terminal can reattach. Persistence is the harness's own: after a daemon
//! restart a session shows as stopped and is brought back with the harness's resume.

use std::{
    collections::VecDeque,
    io::{Read, Write},
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Instant, SystemTime, UNIX_EPOCH},
};

use anyhow::Context;
use portable_pty::{ChildKiller, CommandBuilder, MasterPty, PtySize, native_pty_system};
use serde::{Deserialize, Serialize};
use tokio::sync::broadcast;

use crate::{
    adapters::{Harness, Mode},
    auth::random_hex,
    error::ApiError,
    notify,
    status::{HookKind, State, Status},
    store::{Store, write_atomic},
};

const REPLAY_BYTES: usize = 256 * 1024;
const MAX_RUNNING: usize = 32;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SessionMeta {
    pub id: String,
    pub project_id: String,
    pub project_name: String,
    pub profile_id: String,
    pub profile_name: String,
    pub harness: Harness,
    pub mode: Mode,
    pub started_ms: u64,
    /// Chosen by the user; shown as "Unnamed Session" when empty.
    #[serde(default)]
    pub name: Option<String>,
    /// The tool's own id of this session's conversation, so Resume reopens exactly this one.
    #[serde(default)]
    pub conversation: Option<String>,
    /// Set when this is a project command rather than an agent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub script: Option<ScriptRun>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ScriptRun {
    pub id: String,
    pub step: usize,
}

const MAX_NAME_CHARS: usize = 80;

/// Conversation ids go on a command line, so only the plain id characters the tools use are accepted.
pub fn valid_conversation(id: &str) -> bool {
    // Must not start with '-', or the tool would read it as an option.
    (8..=64).contains(&id.len())
        && id.starts_with(|c: char| c.is_ascii_alphanumeric())
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// A random version-4 UUID, the form `claude --session-id` requires.
pub fn new_uuid() -> String {
    let h = random_hex(16);
    let variant = ["8", "9", "a", "b"][usize::from_str_radix(&h[16..17], 16).unwrap_or(0) % 4];
    format!(
        "{}-{}-4{}-{}{}-{}",
        &h[..8],
        &h[8..12],
        &h[13..16],
        variant,
        &h[17..20],
        &h[20..32]
    )
}

/// Trims a user-entered name; blank means "no name".
pub fn clean_name(raw: Option<&str>) -> Result<Option<String>, ApiError> {
    let name = raw.map(str::trim).filter(|n| !n.is_empty());
    match name {
        Some(n) if n.chars().count() > MAX_NAME_CHARS => Err(ApiError::invalid(format!(
            "name is longer than {MAX_NAME_CHARS} characters"
        ))),
        Some(n) if n.chars().any(char::is_control) => {
            Err(ApiError::invalid("name cannot contain control characters"))
        }
        other => Ok(other.map(str::to_owned)),
    }
}

#[derive(Clone)]
pub enum Msg {
    Data(Arc<Vec<u8>>),
    Exit(i32),
}

pub struct Spec {
    pub program: String,
    pub args: Vec<String>,
    pub cwd: PathBuf,
    pub env: Vec<(String, String)>,
}

struct Term {
    master: Box<dyn MasterPty + Send>,
    writer: Box<dyn Write + Send>,
    killer: Box<dyn ChildKiller + Send + Sync>,
}

struct Output {
    replay: VecDeque<u8>,
}

pub struct Session {
    pub meta: SessionMeta,
    name: Mutex<Option<String>>,
    conversation: Mutex<Option<String>>,
    status: Mutex<Status>,
    out: Mutex<Output>,
    tx: broadcast::Sender<Msg>,
    term: Mutex<Option<Term>>,
    announced: Mutex<State>,
    restored: bool,
}

#[derive(Serialize)]
pub struct SubAgentView {
    pub id: String,
    pub kind: String,
    pub running_secs: u64,
}

#[derive(Serialize)]
pub struct SessionView {
    #[serde(flatten)]
    pub meta: SessionMeta,
    pub state: State,
    pub state_secs: u64,
    pub subagents: Vec<SubAgentView>,
    pub exit_code: Option<i32>,
    pub restored: bool,
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

impl Session {
    fn new(meta: SessionMeta, status: Status, term: Option<Term>, restored: bool) -> Arc<Self> {
        let announced = status.state;
        Arc::new(Self {
            name: Mutex::new(meta.name.clone()),
            conversation: Mutex::new(meta.conversation.clone()),
            meta,
            status: Mutex::new(status),
            out: Mutex::new(Output {
                replay: VecDeque::new(),
            }),
            tx: broadcast::channel(256).0,
            term: Mutex::new(term),
            announced: Mutex::new(announced),
            restored,
        })
    }

    /// The identity of the session including its current name, for the UI and for saving.
    fn current_meta(&self) -> SessionMeta {
        SessionMeta {
            name: self.name.lock().unwrap().clone(),
            conversation: self.conversation.lock().unwrap().clone(),
            ..self.meta.clone()
        }
    }

    /// Remembers which conversation this window is on (it changes after /clear). True if it changed.
    pub fn set_conversation(&self, id: &str) -> bool {
        if !valid_conversation(id) {
            return false;
        }
        let mut current = self.conversation.lock().unwrap();
        let changed = current.as_deref() != Some(id);
        if changed {
            *current = Some(id.to_owned());
        }
        changed
    }

    pub fn view(&self) -> SessionView {
        let now = Instant::now();
        let status = self.status.lock().unwrap();
        SessionView {
            meta: self.current_meta(),
            state: status.state,
            state_secs: now.duration_since(status.since).as_secs(),
            subagents: status
                .subagents
                .iter()
                .map(|a| SubAgentView {
                    id: a.id.clone(),
                    kind: a.kind.clone(),
                    running_secs: now.duration_since(a.started).as_secs(),
                })
                .collect(),
            exit_code: status.exit_code,
            restored: self.restored,
        }
    }

    pub fn apply_hook(&self, kind: HookKind, agent: Option<(String, String)>) {
        self.status
            .lock()
            .unwrap()
            .hook(kind, agent, Instant::now());
    }

    /// Output so far and a receiver for what follows, taken together so nothing is missed or doubled.
    /// The second value is the exit code when the process has already ended.
    pub fn attach(&self) -> (Vec<u8>, broadcast::Receiver<Msg>, Option<i32>) {
        let out = self.out.lock().unwrap();
        let exit = self.status.lock().unwrap().exit_code;
        (
            out.replay.iter().copied().collect(),
            self.tx.subscribe(),
            exit,
        )
    }

    pub fn write(&self, bytes: &[u8]) -> std::io::Result<()> {
        if bytes.contains(&b'\r') || bytes.contains(&b'\n') {
            self.status.lock().unwrap().enter(Instant::now());
        }
        match self.term.lock().unwrap().as_mut() {
            Some(term) => term
                .writer
                .write_all(bytes)
                .and_then(|()| term.writer.flush()),
            None => Ok(()),
        }
    }

    pub fn resize(&self, cols: u16, rows: u16) {
        if let Some(term) = self.term.lock().unwrap().as_ref() {
            let _ = term.master.resize(PtySize {
                rows: rows.max(1),
                cols: cols.max(1),
                pixel_width: 0,
                pixel_height: 0,
            });
        }
    }

    /// A command has no prompt to wait at: it is simply working until it exits.
    pub fn mark_running(&self) {
        self.apply_hook(HookKind::PromptSubmitted, None);
    }

    pub fn kill(&self) {
        if let Some(term) = self.term.lock().unwrap().as_mut() {
            let _ = term.killer.kill();
        }
    }

    /// How the process ended; None while it is alive.
    pub fn exit_code(&self) -> Option<i32> {
        self.status.lock().unwrap().exit_code
    }

    pub fn is_running(&self) -> bool {
        self.status.lock().unwrap().state != State::Stopped
    }
}

pub struct Manager {
    sessions: Mutex<Vec<Arc<Session>>>,
    file: PathBuf,
}

impl Manager {
    /// Loads sessions remembered from the last run; they are shown as stopped until resumed.
    pub fn load(data_dir: &std::path::Path) -> anyhow::Result<Arc<Self>> {
        let file = data_dir.join("sessions.json");
        let metas: Vec<SessionMeta> = match std::fs::read_to_string(&file) {
            Ok(text) => serde_json::from_str(&text)
                .with_context(|| format!("{} is not valid; fix or remove it", file.display()))?,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(error) => {
                return Err(error).with_context(|| format!("cannot read {}", file.display()));
            }
        };
        let now = Instant::now();
        let sessions = metas
            .into_iter()
            .map(|meta| {
                let mut status = Status::new(now, false);
                status.exited(0, now);
                Session::new(meta, status, None, true)
            })
            .collect();
        Ok(Arc::new(Self {
            sessions: Mutex::new(sessions),
            file,
        }))
    }

    pub fn list(&self) -> Vec<SessionView> {
        self.sessions
            .lock()
            .unwrap()
            .iter()
            .map(|s| s.view())
            .collect()
    }

    pub fn get(&self, id: &str) -> Option<Arc<Session>> {
        self.sessions
            .lock()
            .unwrap()
            .iter()
            .find(|s| s.meta.id == id)
            .cloned()
    }

    /// The sessions started from one script, in step order.
    pub fn script_sessions(&self, project_id: &str, script_id: &str) -> Vec<Arc<Session>> {
        let mut found: Vec<_> = self
            .sessions
            .lock()
            .unwrap()
            .iter()
            .filter(|s| {
                s.meta.project_id == project_id
                    && s.meta.script.as_ref().is_some_and(|r| r.id == script_id)
            })
            .cloned()
            .collect();
        found.sort_by_key(|s| s.meta.script.as_ref().map(|r| r.step));
        found
    }

    pub fn new_id(&self) -> String {
        loop {
            let id = random_hex(6);
            if self.get(&id).is_none() {
                return id;
            }
        }
    }

    pub fn persist(&self) {
        let metas: Vec<SessionMeta> = self
            .sessions
            .lock()
            .unwrap()
            .iter()
            .filter(|s| s.meta.harness != Harness::Task)
            .map(|s| s.current_meta())
            .collect();
        if let Err(error) = serde_json::to_string_pretty(&metas)
            .map_err(Into::into)
            .and_then(|text| write_atomic(&self.file, &text))
        {
            eprintln!("cannot save sessions: {error:#}");
        }
    }

    pub fn start(&self, meta: SessionMeta, spec: Spec) -> Result<Arc<Session>, ApiError> {
        if self
            .sessions
            .lock()
            .unwrap()
            .iter()
            .filter(|s| s.is_running())
            .count()
            >= MAX_RUNNING
        {
            return Err(ApiError::conflict(format!(
                "{MAX_RUNNING} sessions are already running; close one first"
            )));
        }
        let pair = native_pty_system()
            .openpty(PtySize {
                rows: 30,
                cols: 100,
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|e| anyhow::anyhow!("cannot open a terminal: {e}"))?;
        let mut command = CommandBuilder::new(&spec.program);
        command.args(&spec.args);
        command.cwd(&spec.cwd);
        command.env("TERM", "xterm-256color");
        command.env("COLORTERM", "truecolor");
        for (key, value) in &spec.env {
            command.env(key, value);
        }
        let mut child = pair.slave.spawn_command(command).map_err(|e| {
            ApiError::invalid(format!(
                "cannot start `{}`: {e}. Is it installed and on PATH?",
                spec.program
            ))
        })?;
        drop(pair.slave);
        let mut reader = pair
            .master
            .try_clone_reader()
            .map_err(|e| anyhow::anyhow!("cannot read the terminal: {e}"))?;
        let writer = pair
            .master
            .take_writer()
            .map_err(|e| anyhow::anyhow!("cannot write to the terminal: {e}"))?;
        let term = Term {
            master: pair.master,
            writer,
            killer: child.clone_killer(),
        };
        let session = Session::new(
            meta.clone(),
            Status::new(Instant::now(), meta.harness.guesses_waiting()),
            Some(term),
            false,
        );

        let shared = session.clone();
        std::thread::spawn(move || {
            let mut buf = [0u8; 8192];
            loop {
                match reader.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        let mut out = shared.out.lock().unwrap();
                        out.replay.extend(&buf[..n]);
                        let excess = out.replay.len().saturating_sub(REPLAY_BYTES);
                        out.replay.drain(..excess);
                        shared.status.lock().unwrap().output(Instant::now());
                        let _ = shared.tx.send(Msg::Data(Arc::new(buf[..n].to_vec())));
                    }
                }
            }
            let code = child
                .wait()
                .map(|status| status.exit_code() as i32)
                .unwrap_or(-1);
            let _out = shared.out.lock().unwrap();
            shared.status.lock().unwrap().exited(code, Instant::now());
            shared.term.lock().unwrap().take();
            let _ = shared.tx.send(Msg::Exit(code));
        });

        self.sessions.lock().unwrap().push(session.clone());
        self.persist();
        Ok(session)
    }

    pub fn rename(&self, id: &str, name: Option<&str>) -> Result<SessionView, ApiError> {
        let session = self.get(id).ok_or_else(|| ApiError::not_found("session"))?;
        *session.name.lock().unwrap() = clean_name(name)?;
        self.persist();
        Ok(session.view())
    }

    /// Stops the process if it is running and forgets the session.
    pub fn dismiss(&self, id: &str) -> Result<(), ApiError> {
        let session = self.get(id).ok_or_else(|| ApiError::not_found("session"))?;
        session.kill();
        self.sessions.lock().unwrap().retain(|s| s.meta.id != id);
        self.persist();
        Ok(())
    }

    /// Re-evaluates quiet-terminal guesses and sends desktop notifications on state changes.
    pub fn spawn_watcher(self: &Arc<Self>, store: Arc<Store>) {
        let manager = self.clone();
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(std::time::Duration::from_secs(1));
            loop {
                interval.tick().await;
                let data = store.snapshot();
                let sessions: Vec<_> = manager.sessions.lock().unwrap().clone();
                for session in sessions {
                    let state = {
                        let mut status = session.status.lock().unwrap();
                        status.tick(Instant::now());
                        status.state
                    };
                    let previous =
                        std::mem::replace(&mut *session.announced.lock().unwrap(), state);
                    let muted = data
                        .projects
                        .iter()
                        .find(|p| p.id == session.meta.project_id)
                        .is_none_or(|p| p.muted);
                    if previous == state || muted || !data.settings.notifications {
                        continue;
                    }
                    let headline = match (previous, state) {
                        (_, State::NeedsYou) => "Needs you",
                        (State::Working | State::NeedsYou, State::Done) => "Finished",
                        _ => continue,
                    };
                    notify::send(
                        &format!("{headline}: {}", session.meta.project_name),
                        &format!(
                            "{} · {}",
                            session.meta.harness.label(),
                            session.meta.profile_name
                        ),
                    );
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn meta(id: &str, harness: Harness) -> SessionMeta {
        SessionMeta {
            id: id.into(),
            project_id: "p".into(),
            project_name: "proj".into(),
            profile_id: "f".into(),
            profile_name: "prof".into(),
            harness,
            mode: Mode::New,
            started_ms: 0,
            name: None,
            conversation: None,
            script: None,
        }
    }

    fn manager(name: &str) -> (PathBuf, Arc<Manager>) {
        let dir =
            std::env::temp_dir().join(format!("helm-core-sessions-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let manager = Manager::load(&dir).unwrap();
        (dir, manager)
    }

    fn sh(script: &str) -> Spec {
        Spec {
            program: "sh".into(),
            args: vec!["-c".into(), script.into()],
            cwd: std::env::temp_dir(),
            env: vec![("HELM_TEST".into(), "yes".into())],
        }
    }

    async fn collect_until_exit(mut rx: broadcast::Receiver<Msg>) -> (String, i32) {
        let mut text = Vec::new();
        loop {
            match tokio::time::timeout(std::time::Duration::from_secs(10), rx.recv())
                .await
                .expect("session did not finish")
                .unwrap()
            {
                Msg::Data(bytes) => text.extend_from_slice(&bytes),
                Msg::Exit(code) => return (String::from_utf8_lossy(&text).into_owned(), code),
            }
        }
    }

    #[tokio::test]
    async fn runs_a_process_in_a_terminal_with_env_streams_output_and_reports_exit() {
        let (dir, manager) = manager("run");
        let session = manager
            .start(
                meta("a", Harness::Claude),
                sh("echo hello-$HELM_TEST; exit 7"),
            )
            .unwrap();
        let (replay, rx, exit) = session.attach();
        let (live, code) = match exit {
            Some(code) => (String::new(), code),
            None => collect_until_exit(rx).await,
        };
        let all = format!("{}{live}", String::from_utf8_lossy(&replay));
        assert!(all.contains("hello-yes"), "got {all:?}");
        assert_eq!(code, 7);
        assert_eq!(session.view().state, State::Stopped);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[tokio::test]
    async fn input_reaches_the_process_and_a_late_attach_replays_earlier_output() {
        let (dir, manager) = manager("input");
        let session = manager
            .start(meta("b", Harness::Codex), sh("read line; echo got:$line"))
            .unwrap();
        session.write(b"ping\r").unwrap();
        let (_, rx, exit) = session.attach();
        if exit.is_none() {
            collect_until_exit(rx).await;
        }
        let (replay, _, exit) = session.attach();
        assert!(String::from_utf8_lossy(&replay).contains("got:ping"));
        assert_eq!(exit, Some(0));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[tokio::test]
    async fn a_missing_program_is_a_clear_error_and_dismiss_kills_a_running_session() {
        let (dir, manager) = manager("errors");
        let missing = Spec {
            program: "/nonexistent/agent".into(),
            args: vec![],
            cwd: std::env::temp_dir(),
            env: vec![],
        };
        assert!(
            manager
                .start(meta("c", Harness::Claude), missing)
                .err()
                .unwrap()
                .1
                .contains("PATH")
        );

        let session = manager
            .start(meta("d", Harness::Claude), sh("sleep 60"))
            .unwrap();
        assert!(session.is_running());
        manager.dismiss("d").unwrap();
        assert!(manager.get("d").is_none());
        assert!(manager.dismiss("d").is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[tokio::test]
    async fn remembered_sessions_come_back_stopped_after_a_restart() {
        let (dir, first) = manager("restart");
        first
            .start(meta("e", Harness::Claude), sh("exit 0"))
            .unwrap();
        let second = Manager::load(&dir).unwrap();
        let listed = second.list();
        assert_eq!(listed.len(), 1);
        assert!(listed[0].restored && listed[0].state == State::Stopped);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn names_are_trimmed_and_blank_means_unnamed() {
        assert_eq!(
            clean_name(Some("  Fix login  ")).unwrap().as_deref(),
            Some("Fix login")
        );
        assert_eq!(clean_name(Some("   ")).unwrap(), None);
        assert_eq!(clean_name(None).unwrap(), None);
        assert!(clean_name(Some(&"x".repeat(MAX_NAME_CHARS + 1))).is_err());
        assert!(clean_name(Some("a\u{7}b")).is_err());
    }

    #[tokio::test]
    async fn a_session_name_can_be_set_cleared_and_survives_a_restart() {
        let (dir, first) = manager("rename");
        first
            .start(meta("n", Harness::Claude), sh("sleep 5"))
            .unwrap();
        let renamed = first.rename("n", Some(" Fix login ")).unwrap();
        assert_eq!(renamed.meta.name.as_deref(), Some("Fix login"));
        assert!(first.rename("missing", Some("x")).is_err());
        assert_eq!(
            Manager::load(&dir).unwrap().list()[0].meta.name.as_deref(),
            Some("Fix login")
        );
        assert_eq!(first.rename("n", Some("")).unwrap().meta.name, None);
        assert_eq!(Manager::load(&dir).unwrap().list()[0].meta.name, None);
        first.dismiss("n").unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn generated_ids_are_version_4_uuids_and_only_plain_ids_are_accepted() {
        for _ in 0..50 {
            let id = new_uuid();
            let parts: Vec<_> = id.split('-').collect();
            assert_eq!(
                parts.iter().map(|p| p.len()).collect::<Vec<_>>(),
                [8, 4, 4, 4, 12]
            );
            assert!(
                parts[2].starts_with('4') && "89ab".contains(&parts[3][..1]),
                "{id}"
            );
            assert!(valid_conversation(&id));
        }
        assert!(!valid_conversation("short"));
        assert!(!valid_conversation("a; rm -rf ~ ; a;"));
        assert!(!valid_conversation("--dangerously-skip-permissions"));
    }

    #[tokio::test]
    async fn two_sessions_in_one_folder_keep_their_own_conversations_across_a_restart() {
        let (dir, first) = manager("conversations");
        let a = first
            .start(meta("a", Harness::Claude), sh("sleep 5"))
            .unwrap();
        let b = first
            .start(meta("b", Harness::Claude), sh("sleep 5"))
            .unwrap();
        assert!(a.set_conversation("11111111-aaaa"));
        assert!(!a.set_conversation("11111111-aaaa"));
        assert!(b.set_conversation("22222222-bbbb"));
        assert!(!b.set_conversation("bad id"));
        first.persist();
        let listed = Manager::load(&dir).unwrap().list();
        let found = |id: &str| {
            listed
                .iter()
                .find(|s| s.meta.id == id)
                .unwrap()
                .meta
                .conversation
                .clone()
        };
        assert_eq!(found("a").as_deref(), Some("11111111-aaaa"));
        assert_eq!(found("b").as_deref(), Some("22222222-bbbb"));
        first.dismiss("a").unwrap();
        first.dismiss("b").unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
