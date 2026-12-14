//! Projects, profiles and settings, kept in one human-editable TOML file. A file that does not
//! parse is an error, never silently replaced, so a typo cannot wipe the user's setup.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
};

use anyhow::Context;
use serde::{Deserialize, Serialize};

use crate::{
    adapters::{self, Harness},
    auth::random_hex,
    error::ApiError,
};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Settings {
    pub notifications: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            notifications: true,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Project {
    pub id: String,
    pub name: String,
    pub path: PathBuf,
    /// Profile used when a session is started without choosing one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
    /// No desktop notifications for this project.
    #[serde(default)]
    pub muted: bool,
    /// Colour tag as `#rrggbb`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// Section of the project list this project is filed under.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    /// Commands the owner runs for this project (dev server, database, ...).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scripts: Vec<Script>,
}

/// A named list of commands that start together, in order.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Script {
    /// Empty when the owner adds a new one; the daemon assigns it.
    #[serde(default)]
    pub id: String,
    pub name: String,
    pub steps: Vec<Step>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Step {
    /// Run through the owner's shell, in the project folder.
    pub command: String,
    /// How to stop it. Without one, Ctrl+C is sent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stop: Option<String>,
    /// Seconds to wait after starting this one before the next starts.
    #[serde(default)]
    pub delay_secs: u32,
}

const MAX_SCRIPTS: usize = 20;
const MAX_STEPS: usize = 10;
const MAX_COMMAND_CHARS: usize = 2000;
const MAX_DELAY_SECS: u32 = 300;

fn clean_command(raw: &str, what: &str) -> Result<String, ApiError> {
    let text = raw.trim();
    if text.is_empty() || text.chars().count() > MAX_COMMAND_CHARS || text.contains('\0') {
        return Err(ApiError::invalid(format!(
            "{what} must be 1 to {MAX_COMMAND_CHARS} characters"
        )));
    }
    Ok(text.to_string())
}

/// Checks what the browser sent and gives new scripts their ids; known ids are kept.
fn clean_scripts(scripts: Vec<Script>, existing: &[Script]) -> Result<Vec<Script>, ApiError> {
    if scripts.len() > MAX_SCRIPTS {
        return Err(ApiError::invalid(format!(
            "at most {MAX_SCRIPTS} scripts per project"
        )));
    }
    let mut out: Vec<Script> = Vec::new();
    for mut script in scripts {
        script.name = script.name.trim().to_string();
        if script.name.is_empty() || script.name.chars().count() > 80 {
            return Err(ApiError::invalid(
                "a script needs a name of up to 80 characters",
            ));
        }
        if script.steps.is_empty() || script.steps.len() > MAX_STEPS {
            return Err(ApiError::invalid(format!(
                "“{}” needs 1 to {MAX_STEPS} commands",
                script.name
            )));
        }
        for step in &mut script.steps {
            step.command = clean_command(&step.command, "a command")?;
            step.stop = match step.stop.as_deref().map(str::trim) {
                None | Some("") => None,
                Some(stop) => Some(clean_command(stop, "a stop command")?),
            };
            step.delay_secs = step.delay_secs.min(MAX_DELAY_SECS);
        }
        let known = existing.iter().any(|e| e.id == script.id);
        if !known || out.iter().any(|o| o.id == script.id) {
            script.id = unique_id(existing.iter().chain(out.iter()).map(|s| &s.id));
        }
        out.push(script);
    }
    Ok(out)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub harness: Harness,
    pub dir: PathBuf,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Data {
    /// Sections of the project list (a plain list, so it comes before the tables).
    #[serde(default)]
    pub groups: Vec<String>,
    #[serde(default)]
    pub settings: Settings,
    #[serde(default)]
    pub projects: Vec<Project>,
    #[serde(default)]
    pub profiles: Vec<Profile>,
    /// Colour of each section, by name (a table, so it comes last).
    #[serde(default)]
    pub group_colors: std::collections::BTreeMap<String, String>,
}

pub struct Store {
    path: PathBuf,
    home: PathBuf,
    data: Mutex<Data>,
}

pub fn write_atomic(path: &Path, contents: &str) -> anyhow::Result<()> {
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, contents).with_context(|| format!("cannot write {}", tmp.display()))?;
    fs::rename(&tmp, path).with_context(|| format!("cannot replace {}", path.display()))
}

impl Store {
    pub fn load(data_dir: &Path, home: PathBuf) -> anyhow::Result<Self> {
        let path = data_dir.join("config.toml");
        let data = match fs::read_to_string(&path) {
            Ok(text) => toml::from_str(&text)
                .with_context(|| format!("{} is not valid; fix or remove it", path.display()))?,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Data::default(),
            Err(error) => {
                return Err(error).with_context(|| format!("cannot read {}", path.display()));
            }
        };
        Ok(Self {
            path,
            home,
            data: Mutex::new(data),
        })
    }

    pub fn home(&self) -> &Path {
        &self.home
    }

    pub fn snapshot(&self) -> Data {
        self.data.lock().unwrap().clone()
    }

    /// Applies a change to a copy, saves it, and only then makes it current.
    fn change<T>(
        &self,
        apply: impl FnOnce(&mut Data) -> Result<T, ApiError>,
    ) -> Result<T, ApiError> {
        let mut current = self.data.lock().unwrap();
        let mut next = current.clone();
        let result = apply(&mut next)?;
        write_atomic(
            &self.path,
            &toml::to_string_pretty(&next).context("cannot encode config")?,
        )?;
        *current = next;
        Ok(result)
    }

    fn expand(&self, raw: &str) -> PathBuf {
        let raw = raw.trim();
        match raw.strip_prefix("~/") {
            Some(rest) => self.home.join(rest),
            None if raw == "~" => self.home.clone(),
            None => PathBuf::from(raw),
        }
    }

    /// Makes a brand-new profile: its folder is created (under `~/.codex-profiles` or
    /// `~/.claude-profiles` unless a folder is given) and registered. Signing in happens afterwards in
    /// a terminal with that profile's environment.
    pub fn create_profile(
        &self,
        name: &str,
        harness: Harness,
        dir: Option<&str>,
    ) -> Result<Profile, ApiError> {
        let name = name.trim();
        let slug: String = name
            .to_lowercase()
            .chars()
            .map(|c| {
                if c.is_alphanumeric() || c == '_' {
                    c
                } else {
                    '-'
                }
            })
            .collect::<String>()
            .trim_matches('-')
            .to_string();
        if name.is_empty() || name.chars().count() > 60 || slug.is_empty() {
            return Err(ApiError::invalid(
                "give the profile a name of up to 60 letters or digits",
            ));
        }
        let path = match dir.map(str::trim).filter(|d| !d.is_empty()) {
            Some(dir) => self.expand(dir),
            None => self
                .home
                .join(match harness {
                    Harness::Claude => ".claude-profiles",
                    _ => ".codex-profiles",
                })
                .join(&slug),
        };
        if path.exists() && !path.is_dir() {
            return Err(ApiError::invalid(format!(
                "{} is not a folder",
                path.display()
            )));
        }
        fs::create_dir_all(&path)
            .map_err(|e| ApiError::invalid(format!("cannot create {}: {e}", path.display())))?;
        self.add_profile(
            &path.to_string_lossy(),
            Some(name.to_string()),
            Some(harness),
        )
    }

    /// Resolves a user-typed folder (supports `~`) to an existing, canonical directory.
    pub fn folder(&self, raw: &str) -> Result<PathBuf, ApiError> {
        let expanded = self.expand(raw);
        let path = fs::canonicalize(&expanded)
            .map_err(|_| ApiError::invalid(format!("{} does not exist", expanded.display())))?;
        path.is_dir()
            .then_some(path)
            .ok_or_else(|| ApiError::invalid(format!("{} is not a folder", expanded.display())))
    }

    pub fn add_project(
        &self,
        path: &str,
        name: Option<String>,
        profile: Option<String>,
    ) -> Result<Project, ApiError> {
        let path = self.folder(path)?;
        self.change(|data| {
            if data.projects.iter().any(|p| p.path == path) {
                return Err(ApiError::conflict("that folder is already a project"));
            }
            if let Some(id) = &profile {
                require_profile(data, id)?;
            }
            let name = name
                .filter(|n| !n.trim().is_empty())
                .unwrap_or_else(|| adapters::profile_name(&path));
            let project = Project {
                id: unique_id(data.projects.iter().map(|p| &p.id)),
                name: name.trim().to_string(),
                path,
                profile,
                muted: false,
                scripts: Vec::new(),
                group: None,
                color: None,
            };
            data.projects.push(project.clone());
            Ok(project)
        })
    }

    pub fn update_project(&self, id: &str, patch: ProjectPatch) -> Result<Project, ApiError> {
        let color = patch
            .color
            .as_ref()
            .map(|c| clean_color(c.as_deref()))
            .transpose()?;
        self.change(|data| {
            if let Some(Some(profile)) = &patch.profile {
                require_profile(data, profile)?;
            }
            if let Some(Some(group)) = &patch.group {
                if !data.groups.contains(group) {
                    return Err(ApiError::invalid("unknown section"));
                }
            }
            let project = data
                .projects
                .iter_mut()
                .find(|p| p.id == id)
                .ok_or_else(|| ApiError::not_found("project"))?;
            if let Some(name) = patch.name.filter(|n| !n.trim().is_empty()) {
                project.name = name.trim().to_string();
            }
            if let Some(profile) = patch.profile {
                project.profile = profile;
            }
            if let Some(muted) = patch.muted {
                project.muted = muted;
            }
            if let Some(group) = patch.group {
                project.group = group;
            }
            if let Some(color) = color {
                project.color = color;
            }
            Ok(project.clone())
        })
    }

    pub fn add_group(&self, name: &str) -> Result<Vec<String>, ApiError> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 40 {
            return Err(ApiError::invalid(
                "a section needs a name of up to 40 characters",
            ));
        }
        self.change(|data| {
            if data.groups.iter().any(|g| g.eq_ignore_ascii_case(name)) {
                return Err(ApiError::conflict(format!(
                    "there is already a section “{name}”"
                )));
            }
            data.groups.push(name.to_string());
            Ok(data.groups.clone())
        })
    }

    pub fn set_group_color(&self, name: &str, color: Option<&str>) -> Result<(), ApiError> {
        let color = clean_color(color)?;
        self.change(|data| {
            if !data.groups.iter().any(|g| g == name) {
                return Err(ApiError::not_found("section"));
            }
            match color {
                Some(color) => data.group_colors.insert(name.to_string(), color),
                None => data.group_colors.remove(name),
            };
            Ok(())
        })
    }

    /// Projects in the section move back to the unsectioned list.
    pub fn remove_group(&self, name: &str) -> Result<Vec<String>, ApiError> {
        self.change(|data| {
            data.groups.retain(|g| g != name);
            data.group_colors.remove(name);
            for project in data
                .projects
                .iter_mut()
                .filter(|p| p.group.as_deref() == Some(name))
            {
                project.group = None;
            }
            Ok(data.groups.clone())
        })
    }

    pub fn set_scripts(&self, id: &str, scripts: Vec<Script>) -> Result<Vec<Script>, ApiError> {
        self.change(|data| {
            let project = data
                .projects
                .iter_mut()
                .find(|p| p.id == id)
                .ok_or_else(|| ApiError::not_found("project"))?;
            project.scripts = clean_scripts(scripts, &project.scripts)?;
            Ok(project.scripts.clone())
        })
    }

    pub fn remove_project(&self, id: &str) -> Result<(), ApiError> {
        self.change(|data| {
            let before = data.projects.len();
            data.projects.retain(|p| p.id != id);
            (data.projects.len() < before)
                .then_some(())
                .ok_or_else(|| ApiError::not_found("project"))
        })
    }

    pub fn add_profile(
        &self,
        dir: &str,
        name: Option<String>,
        harness: Option<Harness>,
    ) -> Result<Profile, ApiError> {
        let dir = self.folder(dir)?;
        let harness = harness.or_else(|| Harness::detect(&dir)).ok_or_else(|| {
            ApiError::invalid(
                "cannot tell which tool this folder belongs to; choose Claude Code or Codex",
            )
        })?;
        if harness == Harness::Task {
            return Err(ApiError::invalid(
                "a profile belongs to Claude Code or Codex",
            ));
        }
        self.change(|data| {
            if data
                .profiles
                .iter()
                .any(|p| p.dir == dir && p.harness == harness)
            {
                return Err(ApiError::conflict("that profile is already added"));
            }
            let name = name
                .filter(|n| !n.trim().is_empty())
                .unwrap_or_else(|| adapters::profile_name(&dir));
            let profile = Profile {
                id: unique_id(data.profiles.iter().map(|p| &p.id)),
                name: name.trim().to_string(),
                harness,
                dir,
            };
            data.profiles.push(profile.clone());
            Ok(profile)
        })
    }

    pub fn remove_profile(&self, id: &str) -> Result<(), ApiError> {
        self.change(|data| {
            let before = data.profiles.len();
            data.profiles.retain(|p| p.id != id);
            if data.profiles.len() == before {
                return Err(ApiError::not_found("profile"));
            }
            data.projects
                .iter_mut()
                .filter(|p| p.profile.as_deref() == Some(id))
                .for_each(|p| p.profile = None);
            Ok(())
        })
    }

    pub fn set_notifications(&self, enabled: bool) -> Result<(), ApiError> {
        self.change(|data| {
            data.settings.notifications = enabled;
            Ok(())
        })
    }
}

/// `profile`: absent = leave, `Some(None)` = clear, `Some(Some(id))` = set.
#[derive(Default, Deserialize)]
pub struct ProjectPatch {
    pub name: Option<String>,
    #[serde(default, deserialize_with = "double_option")]
    pub profile: Option<Option<String>>,
    pub muted: Option<bool>,
    /// Same meaning as `profile`: absent = leave, empty = take out of its section.
    #[serde(default, deserialize_with = "double_option")]
    pub group: Option<Option<String>>,
    /// Same meaning as `profile`; the colour is `#rrggbb` (or `#rgb`).
    #[serde(default, deserialize_with = "double_option")]
    pub color: Option<Option<String>>,
}

/// `#rgb` or `#rrggbb` in, `#rrggbb` lowercase out; nothing clears the colour.
fn clean_color(raw: Option<&str>) -> Result<Option<String>, ApiError> {
    let Some(raw) = raw.map(str::trim).filter(|c| !c.is_empty()) else {
        return Ok(None);
    };
    let hex = raw.strip_prefix('#').unwrap_or(raw);
    if !hex.chars().all(|c| c.is_ascii_hexdigit()) || !matches!(hex.len(), 3 | 6) {
        return Err(ApiError::invalid("a colour looks like #3b82f6"));
    }
    let full: String = if hex.len() == 3 {
        hex.chars().flat_map(|c| [c, c]).collect()
    } else {
        hex.to_string()
    };
    Ok(Some(format!("#{}", full.to_ascii_lowercase())))
}

fn double_option<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Option<String>>, D::Error> {
    Option::<String>::deserialize(deserializer).map(|value| Some(value.filter(|id| !id.is_empty())))
}

fn require_profile(data: &Data, id: &str) -> Result<(), ApiError> {
    data.profiles
        .iter()
        .any(|p| p.id == id)
        .then_some(())
        .ok_or_else(|| ApiError::invalid("unknown profile"))
}

fn unique_id<'a>(existing: impl Iterator<Item = &'a String> + Clone) -> String {
    loop {
        let id = random_hex(4);
        if !existing.clone().any(|e| *e == id) {
            return id;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup(name: &str) -> (PathBuf, Store) {
        let dir =
            std::env::temp_dir().join(format!("helm-core-store-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("proj")).unwrap();
        fs::create_dir_all(dir.join("prof")).unwrap();
        fs::write(dir.join("prof/config.toml"), "").unwrap();
        let store = Store::load(&dir, dir.clone()).unwrap();
        (dir, store)
    }

    #[test]
    fn projects_and_profiles_persist_across_restarts() {
        let (dir, store) = setup("persist");
        let profile = store.add_profile("~/prof", None, None).unwrap();
        assert_eq!(profile.harness, Harness::Codex);
        let project = store
            .add_project("~/proj", Some(" My app ".into()), Some(profile.id.clone()))
            .unwrap();
        assert_eq!(project.name, "My app");

        let again = Store::load(&dir, dir.clone()).unwrap().snapshot();
        assert_eq!((again.projects.len(), again.profiles.len()), (1, 1));
        assert_eq!(
            again.projects[0].profile.as_deref(),
            Some(profile.id.as_str())
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn bad_input_is_rejected_with_a_reason() {
        let (dir, store) = setup("bad");
        assert!(store.add_project("~/missing", None, None).is_err());
        assert!(
            store
                .add_project("~/proj", None, Some("nope".into()))
                .is_err()
        );
        fs::create_dir_all(dir.join("plain")).unwrap();
        assert!(
            store.add_profile("~/plain", None, None).is_err(),
            "undetectable harness needs an explicit choice"
        );
        assert!(
            store
                .add_profile("~/plain", None, Some(Harness::Claude))
                .is_ok()
        );
        store.add_project("~/proj", None, None).unwrap();
        assert_eq!(
            store.add_project("~/proj", None, None).unwrap_err().0,
            axum::http::StatusCode::CONFLICT
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn removing_a_profile_clears_it_from_projects_and_a_broken_file_is_not_overwritten() {
        let (dir, store) = setup("remove");
        let profile = store.add_profile("~/prof", None, None).unwrap();
        let project = store
            .add_project("~/proj", None, Some(profile.id.clone()))
            .unwrap();
        store.remove_profile(&profile.id).unwrap();
        assert!(
            store
                .snapshot()
                .projects
                .iter()
                .find(|p| p.id == project.id)
                .unwrap()
                .profile
                .is_none()
        );

        fs::write(dir.join("config.toml"), "projects = [oops").unwrap();
        assert!(Store::load(&dir, dir.clone()).is_err());
        assert_eq!(
            fs::read_to_string(dir.join("config.toml")).unwrap(),
            "projects = [oops"
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn project_patch_can_set_and_clear_the_default_profile() {
        let (dir, store) = setup("patch");
        let profile = store.add_profile("~/prof", None, None).unwrap();
        let project = store.add_project("~/proj", None, None).unwrap();
        let set: ProjectPatch =
            serde_json::from_str(&format!(r#"{{"profile":"{}","muted":true}}"#, profile.id))
                .unwrap();
        let updated = store.update_project(&project.id, set).unwrap();
        assert_eq!(
            (updated.profile.as_deref(), updated.muted),
            (Some(profile.id.as_str()), true)
        );
        let clear: ProjectPatch = serde_json::from_str(r#"{"profile":null}"#).unwrap();
        assert!(
            store
                .update_project(&project.id, clear)
                .unwrap()
                .profile
                .is_none()
        );
        let untouched: ProjectPatch = serde_json::from_str(r#"{"muted":false}"#).unwrap();
        assert!(
            store
                .update_project(&project.id, untouched)
                .unwrap()
                .profile
                .is_none()
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn scripts_are_checked_given_ids_and_survive_a_restart() {
        let (dir, store) = setup("scripts");
        let project = store.add_project("~/proj", None, None).unwrap();
        let step = |command: &str| Step {
            command: command.into(),
            stop: Some("  ".into()),
            delay_secs: 9999,
        };
        let script = |name: &str, steps| Script {
            id: String::new(),
            name: name.into(),
            steps,
        };
        assert!(
            store
                .set_scripts(&project.id, vec![script("x", vec![])])
                .is_err()
        );
        assert!(
            store
                .set_scripts(&project.id, vec![script(" ", vec![step("a")])])
                .is_err()
        );
        assert!(
            store
                .set_scripts(&project.id, vec![script("x", vec![step("  ")])])
                .is_err()
        );
        let saved = store
            .set_scripts(
                &project.id,
                vec![script(
                    "dev",
                    vec![step(" npm run db "), step("npm run start:dev")],
                )],
            )
            .unwrap();
        assert_eq!(saved[0].steps[0].command, "npm run db");
        assert_eq!(saved[0].steps[0].stop, None);
        assert_eq!(saved[0].steps[0].delay_secs, 300);
        assert!(!saved[0].id.is_empty());
        let again = Store::load(&dir, dir.clone()).unwrap().snapshot().projects[0]
            .scripts
            .clone();
        assert_eq!(again[0].id, saved[0].id);
    }

    #[test]
    fn sections_can_be_made_filled_and_removed_and_survive_a_restart() {
        let (dir, store) = setup("groups");
        let project = store.add_project("~/proj", None, None).unwrap();
        let patch = |group: Option<&str>| ProjectPatch {
            group: Some(group.map(String::from)),
            ..Default::default()
        };
        assert!(
            store
                .update_project(&project.id, patch(Some("Work")))
                .is_err(),
            "unknown section"
        );
        store.add_group(" Work ").unwrap();
        assert!(store.add_group("work").is_err(), "names are unique");
        assert!(store.add_group("  ").is_err());
        store
            .update_project(&project.id, patch(Some("Work")))
            .unwrap();
        let again = Store::load(&dir, dir.clone()).unwrap().snapshot();
        assert_eq!(
            (again.groups.clone(), again.projects[0].group.clone()),
            (vec!["Work".to_string()], Some("Work".into()))
        );
        store.update_project(&project.id, patch(None)).unwrap();
        store
            .update_project(&project.id, patch(Some("Work")))
            .unwrap();
        store.remove_group("Work").unwrap();
        let after = store.snapshot();
        assert!(after.groups.is_empty() && after.projects[0].group.is_none());
    }

    #[test]
    fn colours_are_normalised_checked_and_kept_for_projects_and_sections() {
        let (dir, store) = setup("colours");
        let project = store.add_project("~/proj", None, None).unwrap();
        let set = |color: &str| ProjectPatch {
            color: Some(Some(color.into())),
            ..Default::default()
        };
        assert_eq!(
            store
                .update_project(&project.id, set(" #ABC "))
                .unwrap()
                .color
                .as_deref(),
            Some("#aabbcc")
        );
        assert_eq!(
            store
                .update_project(&project.id, set("3B82F6"))
                .unwrap()
                .color
                .as_deref(),
            Some("#3b82f6")
        );
        for bad in ["red", "#12", "#gggggg", "#1234567"] {
            assert!(
                store.update_project(&project.id, set(bad)).is_err(),
                "{bad}"
            );
        }
        store.add_group("Work").unwrap();
        store.set_group_color("Work", Some("#10B981")).unwrap();
        assert!(store.set_group_color("Nope", Some("#fff")).is_err());
        let again = Store::load(&dir, dir.clone()).unwrap().snapshot();
        assert_eq!(again.group_colors["Work"], "#10b981");
        assert_eq!(again.projects[0].color.as_deref(), Some("#3b82f6"));
        assert_eq!(
            store.update_project(&project.id, set("")).unwrap().color,
            None
        );
        store.remove_group("Work").unwrap();
        assert!(store.snapshot().group_colors.is_empty());
    }

    #[test]
    fn a_new_profile_gets_its_folder_in_the_default_place_and_cannot_be_added_twice() {
        let (dir, store) = setup("newprofile");
        let profile = store
            .create_profile(" Work Account! ", Harness::Codex, None)
            .unwrap();
        assert_eq!(profile.name, "Work Account!");
        assert!(profile.dir.ends_with(".codex-profiles/work-account") && profile.dir.is_dir());
        let claude = store.create_profile("main", Harness::Claude, None).unwrap();
        assert!(claude.dir.ends_with(".claude-profiles/main"));
        assert!(
            store
                .create_profile("work account", Harness::Codex, None)
                .is_err(),
            "same folder twice"
        );
        assert!(store.create_profile("  ", Harness::Codex, None).is_err());
        assert!(store.create_profile("!!!", Harness::Codex, None).is_err());
        assert!(store.create_profile("x", Harness::Task, None).is_err());
        std::fs::write(dir.join("afile"), "").unwrap();
        assert!(
            store
                .create_profile("y", Harness::Codex, Some("~/afile"))
                .is_err(),
            "a file is not a folder"
        );
    }
}
