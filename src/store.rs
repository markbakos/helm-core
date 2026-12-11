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
    #[serde(default)]
    pub settings: Settings,
    #[serde(default)]
    pub projects: Vec<Project>,
    #[serde(default)]
    pub profiles: Vec<Profile>,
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

    /// Resolves a user-typed folder (supports `~`) to an existing, canonical directory.
    pub fn folder(&self, raw: &str) -> Result<PathBuf, ApiError> {
        let raw = raw.trim();
        let expanded = match raw.strip_prefix("~/") {
            Some(rest) => self.home.join(rest),
            None if raw == "~" => self.home.clone(),
            None => PathBuf::from(raw),
        };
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
            };
            data.projects.push(project.clone());
            Ok(project)
        })
    }

    pub fn update_project(&self, id: &str, patch: ProjectPatch) -> Result<Project, ApiError> {
        self.change(|data| {
            if let Some(Some(profile)) = &patch.profile {
                require_profile(data, profile)?;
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
            Ok(project.clone())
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
}
