//! Folder listing for the UI's folder picker. The browser cannot see real paths, so the daemon
//! lists them. Only folders are returned, and the API sits behind the same token as everything else.

use std::{
    fs,
    path::{Path, PathBuf},
};

use serde::Serialize;

use crate::adapters::Harness;

const MAX_ENTRIES: usize = 500;

#[derive(Debug, Serialize)]
pub struct Entry {
    pub name: String,
    pub path: PathBuf,
    /// A git repository: a likely project.
    pub git: bool,
    /// A Claude Code or Codex settings folder: a likely profile.
    pub harness: Option<Harness>,
}

#[derive(Debug, Serialize)]
pub struct Listing {
    pub path: PathBuf,
    pub parent: Option<PathBuf>,
    pub entries: Vec<Entry>,
    /// More folders exist than are shown.
    pub truncated: bool,
}

pub fn list(dir: &Path, show_hidden: bool) -> std::io::Result<Listing> {
    let mut entries: Vec<Entry> = fs::read_dir(dir)?
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            // Follows symlinks, so a linked folder is listed; unreadable entries are skipped.
            let path = entry.path();
            (path.is_dir() && (show_hidden || !name.starts_with('.'))).then(|| Entry {
                git: path.join(".git").exists(),
                harness: Harness::detect(&path),
                name,
                path,
            })
        })
        .collect();
    entries.sort_by_key(|entry| entry.name.to_lowercase());
    let truncated = entries.len() > MAX_ENTRIES;
    entries.truncate(MAX_ENTRIES);
    Ok(Listing {
        path: dir.to_path_buf(),
        parent: dir.parent().map(Path::to_path_buf),
        entries,
        truncated,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(name: &str) -> PathBuf {
        let root =
            std::env::temp_dir().join(format!("helm-core-browse-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("Beta/.git")).unwrap();
        fs::create_dir_all(root.join("alpha")).unwrap();
        fs::create_dir_all(root.join(".codex-work")).unwrap();
        fs::write(root.join(".codex-work/config.toml"), "").unwrap();
        fs::write(root.join("notes.txt"), "").unwrap();
        root
    }

    #[test]
    fn lists_only_folders_sorted_ignoring_case_and_hides_dot_folders_by_default() {
        let root = tree("sorted");
        let listing = list(&root, false).unwrap();
        let names: Vec<_> = listing.entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["alpha", "Beta"]);
        assert_eq!(listing.parent.as_deref(), root.parent());
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn marks_git_repositories_and_tool_profile_folders() {
        let root = tree("marks");
        let listing = list(&root, true).unwrap();
        let find = |name: &str| listing.entries.iter().find(|e| e.name == name).unwrap();
        assert!(find("Beta").git && !find("alpha").git);
        assert_eq!(find(".codex-work").harness, Some(Harness::Codex));
        assert_eq!(find("alpha").harness, None);
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn unreadable_or_missing_folders_are_an_error_and_huge_folders_are_truncated() {
        assert!(list(Path::new("/definitely/not/here"), false).is_err());
        let root =
            std::env::temp_dir().join(format!("helm-core-browse-big-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for i in 0..MAX_ENTRIES + 3 {
            fs::create_dir_all(root.join(format!("d{i:04}"))).unwrap();
        }
        let listing = list(&root, false).unwrap();
        assert_eq!(
            (listing.entries.len(), listing.truncated),
            (MAX_ENTRIES, true)
        );
        fs::remove_dir_all(&root).unwrap();
    }
}
