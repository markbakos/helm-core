//! Everything specific to one coding-agent CLI lives here, so a change in a CLI touches one match arm.
//! Nothing is tied to a particular user's profile names: profiles are directories plus a harness.

use std::{
    fs,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Harness {
    Claude,
    Codex,
    /// Not an agent: a project command started from the Projects tab.
    Task,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    New,
    /// Continue the most recent session in the project folder.
    Continue,
    /// Open the harness's own session picker.
    Pick,
    /// Reopen one specific conversation, given by id. Never guesses "the last one".
    Resume,
}

/// How a launched agent reports back to the daemon.
pub struct Reporting<'a> {
    /// Path of this executable, used as the hook/notify command.
    pub exe: &'a Path,
}

impl Harness {
    pub fn label(self) -> &'static str {
        match self {
            Harness::Claude => "Claude Code",
            Harness::Codex => "Codex",
            Harness::Task => "Command",
        }
    }

    /// Program to run. `HELM_CORE_CLAUDE_BIN` / `HELM_CORE_CODEX_BIN` override the PATH lookup.
    pub fn program(self) -> String {
        let (var, default) = match self {
            Harness::Claude => ("HELM_CORE_CLAUDE_BIN", "claude"),
            Harness::Codex => ("HELM_CORE_CODEX_BIN", "codex"),
            Harness::Task => return String::new(),
        };
        std::env::var(var).unwrap_or_else(|_| default.to_string())
    }

    pub fn default_dir(self, home: &Path) -> PathBuf {
        home.join(match self {
            Harness::Claude => ".claude",
            Harness::Codex | Harness::Task => ".codex",
        })
    }

    /// Whether a quiet terminal should be read as "waiting for the user" (no needs-input signal).
    pub fn guesses_waiting(self) -> bool {
        self == Harness::Codex
    }

    /// Environment that selects the profile. The harness's default directory needs none, and setting
    /// it would change where Claude keeps its global state.
    pub fn profile_env(self, dir: &Path, home: &Path) -> Option<(&'static str, String)> {
        if self == Harness::Task {
            return None;
        }
        let default = self.default_dir(home);
        let same = fs::canonicalize(&default).ok() == fs::canonicalize(dir).ok() || default == dir;
        let var = match self {
            Harness::Claude => "CLAUDE_CONFIG_DIR",
            Harness::Codex | Harness::Task => "CODEX_HOME",
        };
        (!same).then(|| (var, dir.to_string_lossy().into_owned()))
    }

    /// `conversation` is the tool's own id: for a new Claude session it is chosen by us, for `Resume` it is required
    /// (without one the tool's picker opens, so a wrong conversation is never resumed silently).
    pub fn args(
        self,
        mode: Mode,
        conversation: Option<&str>,
        reporting: &Reporting,
    ) -> Vec<String> {
        let exe = reporting.exe.to_string_lossy();
        match self {
            Harness::Claude => {
                let mut args = match mode {
                    Mode::New => conversation
                        .map_or(vec![], |id| vec!["--session-id".to_string(), id.into()]),
                    Mode::Continue => vec!["--continue".to_string()],
                    Mode::Pick => vec!["--resume".to_string()],
                    Mode::Resume => vec!["--resume".to_string()]
                        .into_iter()
                        .chain(conversation.map(String::from))
                        .collect(),
                };
                args.extend(["--settings".into(), claude_hook_settings(&exe)]);
                args
            }
            Harness::Task => vec![],
            Harness::Codex => {
                let mut args = match mode {
                    Mode::New => vec![],
                    Mode::Continue => vec!["resume".to_string(), "--last".into()],
                    Mode::Pick => vec!["resume".to_string()],
                    Mode::Resume => vec!["resume".to_string()]
                        .into_iter()
                        .chain(conversation.map(String::from))
                        .collect(),
                };
                args.extend([
                    "-c".into(),
                    format!("notify=[{}, \"notify\"]", toml_string(&exe)),
                ]);
                args
            }
        }
    }

    /// Which harness a directory belongs to, judged by files each one leaves behind.
    pub fn detect(dir: &Path) -> Option<Harness> {
        let has = |name: &str| dir.join(name).exists();
        if has("config.toml") || has("state_5.sqlite") {
            Some(Harness::Codex)
        } else if has("projects") || has("settings.json") {
            Some(Harness::Claude)
        } else if has("sessions") && has("auth.json") {
            Some(Harness::Codex)
        } else {
            None
        }
    }
}

/// Per-launch hooks passed with `--settings`; the user's own configuration is untouched.
fn claude_hook_settings(exe: &str) -> String {
    let command = format!("{} hook", shell_quote(exe));
    let entry = serde_json::json!([{ "hooks": [{ "type": "command", "command": command }] }]);
    let events = [
        "UserPromptSubmit",
        "Notification",
        "PostToolUse",
        "Stop",
        "SubagentStart",
        "SubagentStop",
    ];
    let hooks: serde_json::Map<String, serde_json::Value> = events
        .iter()
        .map(|event| (event.to_string(), entry.clone()))
        .collect();
    serde_json::json!({ "hooks": hooks }).to_string()
}

fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', r"'\''"))
}

fn toml_string(value: &str) -> String {
    toml::Value::String(value.to_string()).to_string()
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Candidate {
    pub harness: Harness,
    pub dir: PathBuf,
    pub name: String,
}

/// Looks for profile directories next to where the harnesses keep theirs: dot-folders in the home
/// directory named after a harness, and folders inside such a folder (for example a profiles folder).
pub fn discover(home: &Path) -> Vec<Candidate> {
    let mut found = Vec::new();
    let Ok(entries) = fs::read_dir(home) else {
        return found;
    };
    let mut roots: Vec<PathBuf> = entries
        .flatten()
        .filter(|entry| {
            let name = entry.file_name().to_string_lossy().to_lowercase();
            (name.starts_with(".claude") || name.starts_with(".codex")) && entry.path().is_dir()
        })
        .map(|entry| entry.path())
        .collect();
    roots.sort();
    for root in roots {
        if let Some(harness) = Harness::detect(&root) {
            found.push(Candidate {
                harness,
                name: profile_name(&root),
                dir: root,
            });
            continue;
        }
        let Ok(children) = fs::read_dir(&root) else {
            continue;
        };
        let mut children: Vec<PathBuf> = children
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.is_dir())
            .collect();
        children.sort();
        for child in children {
            if let Some(harness) = Harness::detect(&child) {
                found.push(Candidate {
                    harness,
                    name: profile_name(&child),
                    dir: child,
                });
            }
        }
    }
    found
}

pub fn profile_name(dir: &Path) -> String {
    dir.file_name()
        .map(|name| name.to_string_lossy().trim_start_matches('.').to_string())
        .unwrap_or_else(|| "profile".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("helm-core-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn reporting() -> Reporting<'static> {
        Reporting {
            exe: Path::new("/opt/helm core/helm-core"),
        }
    }

    #[test]
    fn claude_launch_injects_hooks_per_launch_and_never_edits_config() {
        let args = Harness::Claude.args(Mode::Continue, None, &reporting());
        assert_eq!(args[0], "--continue");
        assert_eq!(args[1], "--settings");
        let settings: serde_json::Value = serde_json::from_str(&args[2]).unwrap();
        assert!(
            settings["hooks"]["Stop"][0]["hooks"][0]["command"]
                .as_str()
                .unwrap()
                .starts_with("'/opt/helm core/helm-core' hook")
        );
        assert!(settings["hooks"]["SubagentStart"].is_array());
    }

    #[test]
    fn resume_targets_one_conversation_and_falls_back_to_the_picker_without_an_id() {
        let id = "6f53695d-a247-47aa-8325-c4d170209d1e";
        assert_eq!(
            Harness::Claude.args(Mode::Resume, Some(id), &reporting())[..2],
            ["--resume", id]
        );
        assert_eq!(
            Harness::Claude.args(Mode::Resume, None, &reporting())[..2],
            ["--resume", "--settings"]
        );
        assert_eq!(
            Harness::Claude.args(Mode::New, Some(id), &reporting())[..2],
            ["--session-id", id]
        );
        assert_eq!(
            Harness::Codex.args(Mode::Resume, Some(id), &reporting())[..2],
            ["resume", id]
        );
        assert_eq!(
            Harness::Codex.args(Mode::Resume, None, &reporting())[..2],
            ["resume", "-c"]
        );
    }

    #[test]
    fn codex_launch_overrides_notify_for_this_launch_only() {
        let args = Harness::Codex.args(Mode::Pick, None, &reporting());
        assert_eq!(&args[..2], ["resume", "-c"]);
        assert_eq!(args[2], r#"notify=["/opt/helm core/helm-core", "notify"]"#);
        assert_eq!(
            Harness::Codex.args(Mode::Continue, None, &reporting())[..2],
            ["resume", "--last"]
        );
        assert_eq!(Harness::Codex.args(Mode::New, None, &reporting())[0], "-c");
    }

    #[test]
    fn default_directories_need_no_profile_variable_but_others_do() {
        let home = temp("home");
        let default = home.join(".claude");
        fs::create_dir_all(&default).unwrap();
        assert_eq!(Harness::Claude.profile_env(&default, &home), None);
        let other = home.join(".claude-work");
        fs::create_dir_all(&other).unwrap();
        assert_eq!(
            Harness::Claude.profile_env(&other, &home).unwrap().0,
            "CLAUDE_CONFIG_DIR"
        );
        assert_eq!(
            Harness::Codex.profile_env(&other, &home).unwrap().0,
            "CODEX_HOME"
        );
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn detection_and_discovery_use_markers_not_names() {
        let home = temp("discover");
        let claude = home.join(".claude");
        fs::create_dir_all(claude.join("projects")).unwrap();
        let codex2 = home.join(".codex2");
        fs::create_dir_all(&codex2).unwrap();
        fs::write(codex2.join("config.toml"), "").unwrap();
        let nested = home.join(".codex-profiles").join("team");
        fs::create_dir_all(&nested).unwrap();
        fs::write(nested.join("config.toml"), "").unwrap();
        fs::create_dir_all(home.join(".codex-empty")).unwrap();
        fs::create_dir_all(home.join(".config")).unwrap();

        let found: Vec<_> = discover(&home)
            .into_iter()
            .map(|c| (c.harness, c.name))
            .collect();
        assert_eq!(
            found,
            [
                (Harness::Claude, "claude".into()),
                (Harness::Codex, "team".into()),
                (Harness::Codex, "codex2".into())
            ]
        );
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn shell_quoting_survives_apostrophes() {
        assert_eq!(shell_quote("a'b"), r"'a'\''b'");
    }
}
