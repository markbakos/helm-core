//! The git workbench: runs the user's own `git` in a registered project and reads its output.
//!
//! Commands always get an argument array (never a shell), paths come after `--` and are taken
//! literally, nothing is forced, and a command that hangs or prompts is stopped. Reading never
//! takes git's optional locks, so looking at a repository does not disturb an agent working in it.

use std::{path::Path, process::Stdio, time::Duration};

use serde::Serialize;
use tokio::process::Command;

use crate::error::ApiError;

const READ_TIMEOUT: Duration = Duration::from_secs(30);
const NETWORK_TIMEOUT: Duration = Duration::from_secs(120);
const MAX_DIFF_BYTES: usize = 512 * 1024;
const MAX_UNPUSHED: usize = 100;

struct Output {
    stdout: Vec<u8>,
    ok: bool,
    message: String,
}

async fn run(repo: &Path, args: &[&str], timeout: Duration) -> Result<Output, ApiError> {
    let mut command = Command::new("git");
    command
        .current_dir(repo)
        .arg("--literal-pathspecs")
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .kill_on_drop(true);
    let child = command.output();
    let output = match tokio::time::timeout(timeout, child).await {
        Ok(Ok(output)) => output,
        Ok(Err(error)) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(ApiError::invalid("git is not installed or not on PATH"));
        }
        Ok(Err(error)) => return Err(anyhow::Error::from(error).into()),
        Err(_) => {
            return Err(ApiError::invalid(format!(
                "git {} did not finish within {} seconds and was stopped",
                args.first().copied().unwrap_or(""),
                timeout.as_secs()
            )));
        }
    };
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
    let stdout_text = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    Ok(Output {
        ok: output.status.success(),
        message: if stderr.is_empty() {
            stdout_text
        } else {
            stderr
        },
        stdout: output.stdout,
    })
}

/// Runs git and turns a failure into the message git itself printed.
async fn must(repo: &Path, args: &[&str], timeout: Duration) -> Result<Vec<u8>, ApiError> {
    let output = run(repo, args, timeout).await?;
    if output.ok {
        Ok(output.stdout)
    } else {
        Err(ApiError::invalid(format!(
            "git {}: {}",
            args.first().copied().unwrap_or(""),
            output.message
        )))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Added,
    Modified,
    Deleted,
    Renamed,
    Untracked,
    Conflicted,
}

#[derive(Clone, Debug, Serialize)]
pub struct Change {
    pub path: String,
    /// Where a renamed file came from.
    pub from: Option<String>,
    pub kind: Kind,
    /// Some part of the change is already staged (shown, but it does not decide what a commit contains).
    pub staged: bool,
}

#[derive(Debug, Serialize)]
pub struct Commit {
    pub id: String,
    pub author: String,
    pub when: i64,
    pub subject: String,
}

#[derive(Debug, Serialize)]
pub struct Status {
    /// `None` when HEAD is detached.
    pub branch: Option<String>,
    /// Short commit id of HEAD, if the repository has any commit.
    pub head: Option<String>,
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
    pub changes: Vec<Change>,
    /// The repository has no remote at all, so nothing can be pushed or pulled.
    pub no_remote: bool,
    /// Commits that exist only here: ahead of the upstream, or on no remote when there is no upstream.
    pub unpushed: Vec<Commit>,
}

fn kind_of(x: char, y: char) -> Kind {
    if x == 'D' || y == 'D' {
        Kind::Deleted
    } else if x == 'R' || y == 'R' || x == 'C' || y == 'C' {
        Kind::Renamed
    } else if x == 'A' || y == 'A' {
        Kind::Added
    } else {
        Kind::Modified
    }
}

#[derive(Default)]
struct Parsed {
    branch: Option<String>,
    head: Option<String>,
    upstream: Option<String>,
    ahead: u32,
    behind: u32,
    changes: Vec<Change>,
}

/// Parses `git status --porcelain=v2 -z --branch`.
fn parse_status(raw: &[u8]) -> Parsed {
    let text = String::from_utf8_lossy(raw);
    let mut tokens = text.split('\0');
    let mut parsed = Parsed::default();
    while let Some(token) = tokens.next() {
        if let Some(header) = token.strip_prefix("# ") {
            let (key, value) = header.split_once(' ').unwrap_or((header, ""));
            match key {
                "branch.oid" if value != "(initial)" => {
                    parsed.head = Some(value.chars().take(8).collect())
                }
                "branch.head" if value != "(detached)" => parsed.branch = Some(value.to_owned()),
                "branch.upstream" => parsed.upstream = Some(value.to_owned()),
                "branch.ab" => {
                    let mut numbers = value
                        .split(' ')
                        .filter_map(|n| n.trim_start_matches(['+', '-']).parse().ok());
                    parsed.ahead = numbers.next().unwrap_or(0);
                    parsed.behind = numbers.next().unwrap_or(0);
                }
                _ => {}
            }
            continue;
        }
        let mut fields = token.splitn(2, ' ');
        match (fields.next(), fields.next()) {
            (Some("?"), Some(path)) => parsed.changes.push(Change {
                path: path.to_owned(),
                from: None,
                kind: Kind::Untracked,
                staged: false,
            }),
            (Some("1"), Some(rest)) => {
                // XY sub mH mI mW hH hI path
                let parts: Vec<&str> = rest.splitn(8, ' ').collect();
                if let [xy, .., path] = parts[..] {
                    let (x, y) = (
                        xy.chars().next().unwrap_or('.'),
                        xy.chars().nth(1).unwrap_or('.'),
                    );
                    parsed.changes.push(Change {
                        path: path.to_owned(),
                        from: None,
                        kind: kind_of(x, y),
                        staged: x != '.',
                    });
                }
            }
            (Some("2"), Some(rest)) => {
                // XY sub mH mI mW hH hI Xscore path, then the original path as the next token
                let parts: Vec<&str> = rest.splitn(9, ' ').collect();
                let from = tokens.next().map(str::to_owned);
                if let [xy, .., path] = parts[..] {
                    let (x, y) = (
                        xy.chars().next().unwrap_or('.'),
                        xy.chars().nth(1).unwrap_or('.'),
                    );
                    parsed.changes.push(Change {
                        path: path.to_owned(),
                        from,
                        kind: kind_of(x, y),
                        staged: x != '.',
                    });
                }
            }
            (Some("u"), Some(rest)) => {
                if let Some(path) = rest.splitn(10, ' ').last() {
                    parsed.changes.push(Change {
                        path: path.to_owned(),
                        from: None,
                        kind: Kind::Conflicted,
                        staged: false,
                    });
                }
            }
            _ => {}
        }
    }
    parsed.changes.sort_by_key(|c| c.path.to_lowercase());
    parsed
}

fn parse_commits(raw: &[u8]) -> Vec<Commit> {
    String::from_utf8_lossy(raw)
        .split('\0')
        .filter_map(|record| {
            let mut f = record.trim_start_matches('\n').split('\u{1f}');
            Some(Commit {
                id: f.next().filter(|id| !id.is_empty())?.to_owned(),
                author: f.next()?.to_owned(),
                when: f.next()?.parse().ok()?,
                subject: f.next()?.to_owned(),
            })
        })
        .collect()
}

const LOG_FORMAT: &str = "--format=%H%x1f%an%x1f%at%x1f%s";

pub async fn status(repo: &Path) -> Result<Status, ApiError> {
    if !repo.is_dir() {
        return Err(ApiError::invalid(format!(
            "{} no longer exists",
            repo.display()
        )));
    }
    let raw = run(
        repo,
        &[
            "status",
            "--porcelain=v2",
            "-z",
            "--branch",
            "--untracked-files=all",
        ],
        READ_TIMEOUT,
    )
    .await?;
    if !raw.ok {
        return Err(ApiError::invalid(
            if raw.message.contains("not a git repository") {
                "this folder is not a git repository".to_owned()
            } else {
                format!("git status: {}", raw.message)
            },
        ));
    }
    let parsed = parse_status(&raw.stdout);
    let no_remote =
        parsed.upstream.is_none() && must(repo, &["remote"], READ_TIMEOUT).await?.is_empty();
    let max = format!("--max-count={MAX_UNPUSHED}");
    let unpushed = match (&parsed.head, &parsed.upstream) {
        (None, _) => Vec::new(),
        (Some(_), None) if no_remote => Vec::new(),
        (Some(_), Some(_)) => {
            must(
                repo,
                &["log", "-z", LOG_FORMAT, &max, "@{upstream}..HEAD"],
                READ_TIMEOUT,
            )
            .await?
        }
        (Some(_), None) => {
            must(
                repo,
                &["log", "-z", LOG_FORMAT, &max, "HEAD", "--not", "--remotes"],
                READ_TIMEOUT,
            )
            .await?
        }
    };
    Ok(Status {
        branch: parsed.branch,
        head: parsed.head,
        upstream: parsed.upstream,
        ahead: parsed.ahead,
        behind: parsed.behind,
        changes: parsed.changes,
        no_remote,
        unpushed: parse_commits(&unpushed),
    })
}

#[derive(Debug, Serialize)]
pub struct Diff {
    pub text: String,
    pub truncated: bool,
}

fn cap(mut bytes: Vec<u8>) -> Diff {
    let truncated = bytes.len() > MAX_DIFF_BYTES;
    bytes.truncate(MAX_DIFF_BYTES);
    Diff {
        text: String::from_utf8_lossy(&bytes).into_owned(),
        truncated,
    }
}

/// The change to one file in the working folder compared with the last commit (staged and unstaged together).
pub async fn file_diff(repo: &Path, change: &Change, has_commits: bool) -> Result<Diff, ApiError> {
    // A new file is shown against nothing; `--no-index` exits with 1 when the files differ, which is expected.
    if change.kind == Kind::Untracked || !has_commits {
        let output = run(
            repo,
            &[
                "diff",
                "--no-index",
                "--no-color",
                "--",
                "/dev/null",
                &change.path,
            ],
            READ_TIMEOUT,
        )
        .await?;
        return Ok(cap(output.stdout));
    }
    let mut args = vec!["diff", "HEAD", "--no-color", "-M", "--"];
    if let Some(from) = &change.from {
        args.push(from);
    }
    args.push(&change.path);
    Ok(cap(must(repo, &args, READ_TIMEOUT).await?))
}

fn is_commit_id(id: &str) -> bool {
    (7..=64).contains(&id.len()) && id.chars().all(|c| c.is_ascii_hexdigit())
}

#[derive(Debug, Serialize)]
pub struct CommitFile {
    pub status: String,
    pub path: String,
}

/// The files a commit touched.
pub async fn commit_files(repo: &Path, id: &str) -> Result<Vec<CommitFile>, ApiError> {
    if !is_commit_id(id) {
        return Err(ApiError::invalid("not a commit id"));
    }
    let raw = must(
        repo,
        &["show", "--format=", "--name-status", "-z", "-M", id],
        READ_TIMEOUT,
    )
    .await?;
    let text = String::from_utf8_lossy(&raw).into_owned();
    let mut tokens = text.split('\0').filter(|t| !t.is_empty());
    let mut files = Vec::new();
    while let Some(status) = tokens.next() {
        // Renames and copies carry two paths; show the new one.
        let paths = if status.starts_with(['R', 'C']) { 2 } else { 1 };
        let mut last = None;
        for _ in 0..paths {
            last = tokens.next();
        }
        if let Some(path) = last {
            files.push(CommitFile {
                status: status.chars().take(1).collect(),
                path: path.to_owned(),
            });
        }
    }
    Ok(files)
}

pub async fn commit_diff(repo: &Path, id: &str, path: &str) -> Result<Diff, ApiError> {
    if !is_commit_id(id) {
        return Err(ApiError::invalid("not a commit id"));
    }
    Ok(cap(must(
        repo,
        &["show", "--format=", "--no-color", "-M", id, "--", path],
        READ_TIMEOUT,
    )
    .await?))
}

/// A branch, local or remote. Local ones say how they relate to their upstream.
#[derive(Debug, Serialize)]
pub struct Branch {
    pub name: String,
    pub current: bool,
    /// A remote-tracking branch such as `origin/feature`; switching to it creates a local branch.
    pub remote: bool,
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
}

/// Local branches first, then remote branches that no local branch already tracks.
pub async fn branches(repo: &Path) -> Result<Vec<Branch>, ApiError> {
    let format = "--format=%(HEAD)%1f%(refname)%1f%(refname:short)%1f%(upstream:short)%1f%(upstream:track,nobracket)";
    let raw = must(
        repo,
        &["for-each-ref", format, "refs/heads", "refs/remotes"],
        READ_TIMEOUT,
    )
    .await?;
    let all: Vec<Branch> = String::from_utf8_lossy(&raw)
        .lines()
        .filter_map(|line| {
            let mut f = line.split('\u{1f}');
            let current = f.next()? == "*";
            let full = f.next()?;
            let name = f.next()?.to_owned();
            if full.ends_with("/HEAD") {
                return None;
            }
            let upstream = f.next().filter(|u| !u.is_empty()).map(str::to_owned);
            let track = f.next().unwrap_or("");
            let count = |word: &str| {
                track
                    .split(", ")
                    .find_map(|part| part.strip_prefix(word))
                    .and_then(|n| n.trim().parse().ok())
                    .unwrap_or(0)
            };
            Some(Branch {
                name,
                current,
                remote: full.starts_with("refs/remotes/"),
                upstream,
                ahead: count("ahead "),
                behind: count("behind "),
            })
        })
        .collect();
    let tracked: Vec<String> = all.iter().filter_map(|b| b.upstream.clone()).collect();
    let (local, remote): (Vec<_>, Vec<_>) = all.into_iter().partition(|b| !b.remote);
    Ok(local
        .into_iter()
        .chain(remote.into_iter().filter(|b| !tracked.contains(&b.name)))
        .collect())
}

/// A name git accepts for a new branch; checked by git itself so every rule is its own.
async fn check_new_name(repo: &Path, name: &str) -> Result<(), ApiError> {
    if name.is_empty() || name.starts_with('-') || name.contains(char::is_whitespace) {
        return Err(ApiError::invalid(format!(
            "\"{name}\" is not a valid branch name"
        )));
    }
    if !run(repo, &["check-ref-format", "--branch", name], READ_TIMEOUT)
        .await?
        .ok
    {
        return Err(ApiError::invalid(format!(
            "\"{name}\" is not a valid branch name"
        )));
    }
    if branches(repo)
        .await?
        .iter()
        .any(|b| !b.remote && b.name == name)
    {
        return Err(ApiError::conflict(format!(
            "a branch called {name} already exists"
        )));
    }
    Ok(())
}

async fn existing(repo: &Path, name: &str, remote: bool) -> Result<Branch, ApiError> {
    branches(repo)
        .await?
        .into_iter()
        .find(|b| b.name == name && b.remote == remote)
        .ok_or_else(|| ApiError::not_found("branch"))
}

/// Switches branch. A remote branch gets a local branch that tracks it. Git refuses when local
/// changes would be overwritten; its message is passed on and nothing is forced.
pub async fn checkout(repo: &Path, name: &str, remote: bool) -> Result<(), ApiError> {
    existing(repo, name, remote).await?;
    let args: Vec<&str> = if remote {
        vec!["switch", "--track", name]
    } else {
        vec!["switch", name]
    };
    must(repo, &args, READ_TIMEOUT).await.map(|_| ())
}

/// Creates a branch and switches to it. `start` is an existing branch; without it the branch starts at HEAD.
pub async fn create_branch(
    repo: &Path,
    name: &str,
    start: Option<(&str, bool)>,
) -> Result<(), ApiError> {
    check_new_name(repo, name).await?;
    if let Some((from, remote)) = start {
        existing(repo, from, remote).await?;
    }
    let mut args = vec!["switch", "-c", name];
    if let Some((from, _)) = start {
        args.push(from);
    }
    must(repo, &args, READ_TIMEOUT).await.map(|_| ())
}

pub async fn rename_branch(repo: &Path, from: &str, to: &str) -> Result<(), ApiError> {
    existing(repo, from, false).await?;
    check_new_name(repo, to).await?;
    must(repo, &["branch", "-m", from, to], READ_TIMEOUT)
        .await
        .map(|_| ())
}

/// Deletes a local branch. Without `force` git only deletes branches already merged; the current branch never.
pub async fn delete_branch(repo: &Path, name: &str, force: bool) -> Result<(), ApiError> {
    if existing(repo, name, false).await?.current {
        return Err(ApiError::invalid(
            "switch to another branch before deleting this one",
        ));
    }
    let output = run(
        repo,
        &["branch", if force { "-D" } else { "-d" }, name],
        READ_TIMEOUT,
    )
    .await?;
    if output.ok {
        Ok(())
    } else if !force && output.message.contains("not fully merged") {
        Err(ApiError::conflict(format!(
            "{name} has commits that are not merged anywhere else"
        )))
    } else {
        Err(ApiError::invalid(format!("git branch: {}", output.message)))
    }
}

/// Commits exactly the given files (whatever their staged state) and leaves every other change as it was.
/// `paths` must be changes that exist right now; anything else is refused.
pub async fn commit(
    repo: &Path,
    message: &str,
    paths: &[String],
    amend: bool,
) -> Result<(), ApiError> {
    let message = message.trim();
    if message.is_empty() && !amend {
        return Err(ApiError::invalid("write a commit message"));
    }
    if paths.is_empty() && !amend {
        return Err(ApiError::invalid("select at least one file to commit"));
    }
    let current = status(repo).await?;
    let mut selected: Vec<&Change> = Vec::new();
    for path in paths {
        let change = current
            .changes
            .iter()
            .find(|c| &c.path == path)
            .ok_or_else(|| {
                ApiError::conflict(format!(
                    "{path} has changed on disk; refresh and select again"
                ))
            })?;
        if change.kind == Kind::Conflicted {
            return Err(ApiError::invalid(format!(
                "{path} has unresolved conflicts"
            )));
        }
        selected.push(change);
    }
    // New files must be known to git before they can be committed alone.
    let new: Vec<&str> = selected
        .iter()
        .filter(|c| c.kind == Kind::Untracked)
        .map(|c| c.path.as_str())
        .collect();
    if !new.is_empty() {
        let mut args = vec!["add", "--"];
        args.extend(new);
        must(repo, &args, READ_TIMEOUT).await?;
    }
    // A renamed file must be committed as both of its paths or git would split the rename.
    let mut pathspec: Vec<&str> = Vec::new();
    for change in &selected {
        pathspec.push(&change.path);
        if let Some(from) = &change.from {
            pathspec.push(from);
        }
    }
    let mut args = vec!["commit"];
    if amend {
        args.push("--amend");
        if message.is_empty() {
            args.push("--no-edit");
        }
    }
    if !message.is_empty() {
        args.extend(["-m", message]);
    }
    if !pathspec.is_empty() {
        args.extend(["--only", "--"]);
        args.extend(pathspec);
    }
    must(repo, &args, NETWORK_TIMEOUT).await?;
    Ok(())
}

/// Throws away one file's changes. A patch of what is lost is saved in `backup_dir` first, and the
/// discard is refused if that patch cannot be complete.
pub async fn discard(
    repo: &Path,
    path: &str,
    backup_dir: &Path,
) -> Result<std::path::PathBuf, ApiError> {
    let current = status(repo).await?;
    let change = current
        .changes
        .iter()
        .find(|c| c.path == path)
        .ok_or_else(|| ApiError::conflict(format!("{path} has changed on disk; refresh first")))?;
    if change.kind == Kind::Conflicted {
        return Err(ApiError::invalid(
            "resolve the conflict in a terminal first",
        ));
    }
    let diff = file_diff(repo, change, current.head.is_some()).await?;
    if diff.truncated {
        return Err(ApiError::invalid(
            "this change is too large to back up, so it will not be discarded here",
        ));
    }
    std::fs::create_dir_all(backup_dir).map_err(anyhow::Error::from)?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let name: String = path
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let backup = backup_dir.join(format!("{stamp}-{name}.patch"));
    std::fs::write(&backup, diff.text).map_err(anyhow::Error::from)?;
    match change.kind {
        Kind::Untracked => std::fs::remove_file(repo.join(path)).map_err(anyhow::Error::from)?,
        Kind::Added => {
            must(repo, &["rm", "-f", "--", path], READ_TIMEOUT).await?;
        }
        Kind::Renamed => {
            must(repo, &["rm", "-f", "--", path], READ_TIMEOUT).await?;
            if let Some(from) = &change.from {
                must(
                    repo,
                    &[
                        "restore",
                        "--source=HEAD",
                        "--staged",
                        "--worktree",
                        "--",
                        from,
                    ],
                    READ_TIMEOUT,
                )
                .await?;
            }
        }
        _ => {
            must(
                repo,
                &[
                    "restore",
                    "--source=HEAD",
                    "--staged",
                    "--worktree",
                    "--",
                    path,
                ],
                READ_TIMEOUT,
            )
            .await?;
        }
    }
    Ok(backup)
}

/// Takes the branch back to just before `commit`, keeping the work of that commit and the ones
/// after it: staged (`soft`) or as plain changes (`mixed`). Only commits not pushed yet qualify,
/// plus the latest one when there is no remote to compare with, so published history is not
/// rewritten here.
pub async fn undo_commits(repo: &Path, commit: &str, soft: bool) -> Result<(), ApiError> {
    if !is_commit_id(commit) {
        return Err(ApiError::invalid("not a commit id"));
    }
    let full = |rev: String| async move {
        must(repo, &["rev-parse", "--verify", "-q", &rev], READ_TIMEOUT)
            .await
            .map(|out| String::from_utf8_lossy(&out).trim().to_owned())
    };
    let target = full(format!("{commit}^{{commit}}")).await?;
    let head = full("HEAD".into()).await?;
    let unpushed = status(repo).await?.unpushed;
    if target != head && !unpushed.iter().any(|c| c.id == target) {
        return Err(ApiError::invalid(
            "only commits that are not pushed yet can be undone here",
        ));
    }
    let parent = full(format!("{target}^")).await.map_err(|_| {
        ApiError::invalid("this is the first commit of the repository; there is nothing before it")
    })?;
    must(
        repo,
        &["reset", if soft { "--soft" } else { "--mixed" }, &parent],
        READ_TIMEOUT,
    )
    .await?;
    Ok(())
}

/// What to put in `.gitignore`: this file, or the folder it is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum IgnoreScope {
    File,
    Folder,
}

fn ignore_pattern(path: &str, scope: IgnoreScope) -> Result<String, ApiError> {
    let target = match scope {
        IgnoreScope::File => path,
        IgnoreScope::Folder => path
            .rsplit_once('/')
            .map(|(dir, _)| dir)
            .ok_or_else(|| ApiError::invalid("this file is not in a folder"))?,
    };
    if target.contains('\n') {
        return Err(ApiError::invalid(
            "a name with a line break cannot be ignored here",
        ));
    }
    let mut pattern = String::from("/");
    for c in target.chars() {
        if matches!(c, '*' | '?' | '[' | '\\') {
            pattern.push('\\');
        }
        pattern.push(c);
    }
    if pattern.ends_with(' ') {
        pattern.truncate(pattern.len() - 1);
        pattern.push_str("\\ ");
    }
    if scope == IgnoreScope::Folder {
        pattern.push('/');
    }
    Ok(pattern)
}

/// Adds an untracked file (or its folder) to the project's `.gitignore`.
pub async fn ignore(repo: &Path, path: &str, scope: IgnoreScope) -> Result<String, ApiError> {
    let current = status(repo).await?;
    let change = current
        .changes
        .iter()
        .find(|c| c.path == path)
        .ok_or_else(|| ApiError::conflict(format!("{path} has changed on disk; refresh first")))?;
    if change.kind != Kind::Untracked {
        return Err(ApiError::invalid(
            "only files git does not track yet can be ignored; this one is already tracked",
        ));
    }
    let pattern = ignore_pattern(path, scope)?;
    let file = repo.join(".gitignore");
    let existing = match std::fs::read_to_string(&file) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(anyhow::Error::from(error).into()),
    };
    if existing.lines().any(|line| line == pattern) {
        return Ok(pattern);
    }
    let mut next = existing;
    if !next.is_empty() && !next.ends_with('\n') {
        next.push('\n');
    }
    next.push_str(&pattern);
    next.push('\n');
    std::fs::write(&file, next).map_err(anyhow::Error::from)?;
    Ok(pattern)
}

pub async fn push(repo: &Path) -> Result<String, ApiError> {
    let current = status(repo).await?;
    let Some(branch) = current.branch else {
        return Err(ApiError::invalid(
            "HEAD is detached; switch to a branch before pushing",
        ));
    };
    let output = if current.upstream.is_some() {
        must(repo, &["push"], NETWORK_TIMEOUT).await?
    } else {
        let remotes = must(repo, &["remote"], READ_TIMEOUT).await?;
        let remotes = String::from_utf8_lossy(&remotes).into_owned();
        let remote = match remotes.lines().collect::<Vec<_>>()[..] {
            [] => {
                return Err(ApiError::invalid(
                    "this repository has no remote to push to",
                ));
            }
            [only] => only,
            ref many if many.contains(&"origin") => "origin",
            _ => {
                return Err(ApiError::invalid(
                    "several remotes and none is called origin; set an upstream in a terminal once",
                ));
            }
        };
        must(
            repo,
            &["push", "--set-upstream", remote, &branch],
            NETWORK_TIMEOUT,
        )
        .await?
    };
    Ok(String::from_utf8_lossy(&output).into_owned())
}

pub async fn fetch(repo: &Path) -> Result<(), ApiError> {
    must(repo, &["fetch", "--prune"], NETWORK_TIMEOUT)
        .await
        .map(|_| ())
}

/// Fast-forward only: it never creates a merge commit or touches local work it cannot safely update.
pub async fn pull(repo: &Path) -> Result<(), ApiError> {
    must(repo, &["pull", "--ff-only"], NETWORK_TIMEOUT)
        .await
        .map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, path::PathBuf};

    fn git(dir: &Path, args: &[&str]) {
        let out = std::process::Command::new("git")
            .current_dir(dir)
            .args([
                "-c",
                "user.name=Tester",
                "-c",
                "user.email=t@example.com",
                "-c",
                "commit.gpgsign=false",
                "-c",
                "init.defaultBranch=main",
            ])
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    fn repo(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("helm-core-git-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        git(&dir, &["init", "-q"]);
        git(&dir, &["config", "user.name", "Tester"]);
        git(&dir, &["config", "user.email", "t@example.com"]);
        git(&dir, &["config", "commit.gpgsign", "false"]);
        dir
    }

    fn write(dir: &Path, name: &str, text: &str) {
        if let Some(parent) = dir.join(name).parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(dir.join(name), text).unwrap();
    }

    #[test]
    fn parses_every_kind_of_status_record_including_odd_names() {
        let raw = b"# branch.oid 0123456789abcdef\0# branch.head feature/x\0# branch.upstream origin/feature/x\0# branch.ab +2 -1\0\
1 .M N... 100644 100644 100644 aaaa bbbb src/a file.rs\0\
1 A. N... 000000 100644 100644 0000 cccc new.rs\0\
1 .D N... 100644 100644 000000 aaaa 0000 gone.rs\0\
2 R. N... 100644 100644 100644 aaaa bbbb R100 renamed.rs\0old name.rs\0\
u UU N... 100644 100644 100644 100644 aaaa bbbb cccc both.rs\0\
? caf\xc3\xa9.txt\0";
        let p = parse_status(raw);
        assert_eq!(
            (
                p.branch.as_deref(),
                p.head.as_deref(),
                p.upstream.as_deref(),
                p.ahead,
                p.behind
            ),
            (
                Some("feature/x"),
                Some("01234567"),
                Some("origin/feature/x"),
                2,
                1
            )
        );
        let by = |path: &str| p.changes.iter().find(|c| c.path == path).unwrap();
        assert_eq!(by("src/a file.rs").kind, Kind::Modified);
        assert!(!by("src/a file.rs").staged && by("new.rs").staged);
        assert_eq!(by("new.rs").kind, Kind::Added);
        assert_eq!(by("gone.rs").kind, Kind::Deleted);
        assert_eq!(
            (by("renamed.rs").kind, by("renamed.rs").from.as_deref()),
            (Kind::Renamed, Some("old name.rs"))
        );
        assert_eq!(by("both.rs").kind, Kind::Conflicted);
        assert_eq!(by("café.txt").kind, Kind::Untracked);
        assert_eq!(p.changes.len(), 6);
    }

    #[tokio::test]
    async fn a_folder_that_is_not_a_repository_says_so() {
        let dir = std::env::temp_dir().join(format!("helm-core-git-plain-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        // GIT_CEILING_DIRECTORIES is not set by `run`, so make sure no parent repository is found.
        let error = status(&dir).await.unwrap_err();
        assert!(
            error.1.contains("not a git repository")
                || dir.ancestors().any(|a| a.join(".git").exists())
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[tokio::test]
    async fn status_lists_staged_unstaged_and_new_files_together() {
        let dir = repo("status");
        write(&dir, "a.txt", "one\n");
        write(&dir, "b.txt", "one\n");
        git(&dir, &["add", "."]);
        git(&dir, &["commit", "-qm", "first"]);
        write(&dir, "a.txt", "two\n");
        git(&dir, &["add", "a.txt"]);
        write(&dir, "b.txt", "two\n");
        write(&dir, "dir/new file.txt", "x\n");
        let s = status(&dir).await.unwrap();
        assert_eq!(s.branch.as_deref(), Some("main"));
        let names: Vec<_> = s
            .changes
            .iter()
            .map(|c| (c.path.as_str(), c.kind, c.staged))
            .collect();
        assert_eq!(
            names,
            [
                ("a.txt", Kind::Modified, true),
                ("b.txt", Kind::Modified, false),
                ("dir/new file.txt", Kind::Untracked, false)
            ]
        );
        assert!(
            s.no_remote && s.unpushed.is_empty(),
            "without any remote nothing counts as unpushed"
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[tokio::test]
    async fn committing_a_selection_leaves_everything_else_alone() {
        let dir = repo("commit");
        write(&dir, "a.txt", "1\n");
        write(&dir, "b.txt", "1\n");
        write(&dir, "c.txt", "1\n");
        git(&dir, &["add", "."]);
        git(&dir, &["commit", "-qm", "base"]);
        write(&dir, "a.txt", "2\n");
        write(&dir, "b.txt", "2\n");
        git(&dir, &["add", "b.txt"]); // staged but not selected: must stay staged and uncommitted
        write(&dir, "c.txt", "2\n");
        write(&dir, "new.txt", "n\n");
        commit(
            &dir,
            "  Change a and add new  ",
            &["a.txt".into(), "new.txt".into()],
            false,
        )
        .await
        .unwrap();
        let s = status(&dir).await.unwrap();
        let left: Vec<_> = s
            .changes
            .iter()
            .map(|c| (c.path.as_str(), c.staged))
            .collect();
        assert_eq!(left, [("b.txt", true), ("c.txt", false)]);
        let log = must(
            &dir,
            &["log", "-1", "--format=%s", "--name-only"],
            READ_TIMEOUT,
        )
        .await
        .unwrap();
        let log = String::from_utf8_lossy(&log).into_owned();
        assert!(
            log.starts_with("Change a and add new\n")
                && log.contains("a.txt")
                && log.contains("new.txt")
                && !log.contains("b.txt"),
            "{log}"
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[tokio::test]
    async fn a_commit_refuses_empty_input_stale_paths_and_conflicts() {
        let dir = repo("refuse");
        write(&dir, "a.txt", "1\n");
        git(&dir, &["add", "."]);
        git(&dir, &["commit", "-qm", "base"]);
        write(&dir, "a.txt", "2\n");
        assert!(
            commit(&dir, "", &["a.txt".into()], false)
                .await
                .unwrap_err()
                .1
                .contains("message")
        );
        assert!(
            commit(&dir, "m", &[], false)
                .await
                .unwrap_err()
                .1
                .contains("at least one")
        );
        assert_eq!(
            commit(&dir, "m", &["--all".into()], false)
                .await
                .unwrap_err()
                .0,
            axum::http::StatusCode::CONFLICT
        );
        assert_eq!(
            commit(&dir, "m", &["../outside".into()], false)
                .await
                .unwrap_err()
                .0,
            axum::http::StatusCode::CONFLICT
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[tokio::test]
    async fn renames_are_committed_as_renames() {
        let dir = repo("rename");
        write(&dir, "old.txt", "same content here\nline two\nline three\n");
        git(&dir, &["add", "."]);
        git(&dir, &["commit", "-qm", "base"]);
        git(&dir, &["mv", "old.txt", "new.txt"]);
        let s = status(&dir).await.unwrap();
        assert_eq!(
            (s.changes[0].kind, s.changes[0].from.as_deref()),
            (Kind::Renamed, Some("old.txt"))
        );
        commit(&dir, "rename", &["new.txt".into()], false)
            .await
            .unwrap();
        let id = String::from_utf8(
            must(&dir, &["rev-parse", "HEAD"], READ_TIMEOUT)
                .await
                .unwrap(),
        )
        .unwrap();
        let files = commit_files(&dir, id.trim()).await.unwrap();
        assert_eq!(
            (files[0].status.as_str(), files[0].path.as_str()),
            ("R", "new.txt")
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[tokio::test]
    async fn push_sets_the_upstream_once_and_ahead_behind_follow() {
        let remote = repo("remote");
        git(&remote, &["config", "receive.denyCurrentBranch", "ignore"]);
        let dir = repo("pusher");
        git(&dir, &["remote", "add", "origin", remote.to_str().unwrap()]);
        write(&dir, "a.txt", "1\n");
        git(&dir, &["add", "."]);
        git(&dir, &["commit", "-qm", "one"]);
        assert!(status(&dir).await.unwrap().upstream.is_none());
        push(&dir).await.unwrap();
        let s = status(&dir).await.unwrap();
        assert_eq!(
            (s.upstream.as_deref(), s.ahead, s.unpushed.len()),
            (Some("origin/main"), 0, 0)
        );
        write(&dir, "a.txt", "2\n");
        commit(&dir, "two", &["a.txt".into()], false).await.unwrap();
        let s = status(&dir).await.unwrap();
        assert_eq!(
            (s.ahead, s.unpushed.len(), s.unpushed[0].subject.as_str()),
            (1, 1, "two")
        );
        push(&dir).await.unwrap();
        assert_eq!(status(&dir).await.unwrap().ahead, 0);
        let b = branches(&dir).await.unwrap();
        assert_eq!(
            (b[0].name.as_str(), b[0].current, b[0].upstream.as_deref()),
            ("main", true, Some("origin/main"))
        );
        fs::remove_dir_all(&dir).unwrap();
        fs::remove_dir_all(&remote).unwrap();
    }

    #[tokio::test]
    async fn diffs_cover_changed_new_and_committed_files() {
        let dir = repo("diff");
        write(&dir, "a.txt", "one\n");
        git(&dir, &["add", "."]);
        git(&dir, &["commit", "-qm", "base"]);
        write(&dir, "a.txt", "two\n");
        write(&dir, "n.txt", "fresh\n");
        let s = status(&dir).await.unwrap();
        let find = |p: &str| s.changes.iter().find(|c| c.path == p).unwrap().clone();
        let d = file_diff(&dir, &find("a.txt"), true).await.unwrap();
        assert!(d.text.contains("-one") && d.text.contains("+two"));
        let d = file_diff(&dir, &find("n.txt"), true).await.unwrap();
        assert!(d.text.contains("+fresh") && d.text.contains("new file"));
        git(&dir, &["commit", "-qam", "edit"]);
        let id = String::from_utf8(
            must(&dir, &["rev-parse", "HEAD"], READ_TIMEOUT)
                .await
                .unwrap(),
        )
        .unwrap();
        let d = commit_diff(&dir, id.trim(), "a.txt").await.unwrap();
        assert!(d.text.contains("+two"));
        assert!(commit_diff(&dir, "--help", "a.txt").await.is_err());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[tokio::test]
    async fn discard_saves_a_patch_then_restores_modified_new_and_added_files() {
        let dir = repo("discard");
        let backups = std::env::temp_dir().join(format!(
            "helm-core-git-discard-backups-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&backups);
        write(&dir, "a.txt", "keep\n");
        git(&dir, &["add", "."]);
        git(&dir, &["commit", "-qm", "base"]);
        write(&dir, "a.txt", "lose this\n");
        write(&dir, "u.txt", "untracked\n");
        write(&dir, "s.txt", "staged new\n");
        git(&dir, &["add", "s.txt"]);
        for path in ["a.txt", "u.txt", "s.txt"] {
            let patch = discard(&dir, path, &backups).await.unwrap();
            assert!(fs::metadata(&patch).unwrap().len() > 0, "{path}");
        }
        assert!(status(&dir).await.unwrap().changes.is_empty());
        assert_eq!(fs::read_to_string(dir.join("a.txt")).unwrap(), "keep\n");
        let saved: String = fs::read_dir(&backups)
            .unwrap()
            .map(|e| fs::read_to_string(e.unwrap().path()).unwrap())
            .collect();
        assert!(
            saved.contains("lose this")
                && saved.contains("untracked")
                && saved.contains("staged new")
        );
        assert_eq!(
            discard(&dir, "a.txt", &backups).await.unwrap_err().0,
            axum::http::StatusCode::CONFLICT
        );
        fs::remove_dir_all(&dir).unwrap();
        fs::remove_dir_all(&backups).unwrap();
    }

    #[tokio::test]
    async fn switching_creating_renaming_and_deleting_branches() {
        let remote = repo("br-remote");
        git(&remote, &["config", "receive.denyCurrentBranch", "ignore"]);
        let dir = repo("br");
        git(&dir, &["remote", "add", "origin", remote.to_str().unwrap()]);
        write(&dir, "a.txt", "1\n");
        git(&dir, &["add", "."]);
        git(&dir, &["commit", "-qm", "base"]);
        git(&dir, &["push", "-q", "-u", "origin", "main"]);
        git(&dir, &["branch", "feature"]);
        git(&dir, &["push", "-q", "origin", "feature"]);
        git(&dir, &["branch", "-d", "feature"]);
        git(&dir, &["fetch", "-q"]);
        let names = |bs: &[Branch]| {
            bs.iter()
                .map(|b| (b.name.clone(), b.remote))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            names(&branches(&dir).await.unwrap()),
            [("main".into(), false), ("origin/feature".into(), true)]
        );

        checkout(&dir, "origin/feature", true).await.unwrap();
        let now = branches(&dir).await.unwrap();
        assert_eq!(
            names(&now),
            [("feature".into(), false), ("main".into(), false)],
            "the tracked remote branch is not listed twice"
        );
        assert!(now[0].current && now[0].upstream.as_deref() == Some("origin/feature"));

        create_branch(&dir, "topic", Some(("main", false)))
            .await
            .unwrap();
        assert_eq!(status(&dir).await.unwrap().branch.as_deref(), Some("topic"));
        for bad in ["--force", "has space", "a..b", "", "topic", "x~1"] {
            assert!(create_branch(&dir, bad, None).await.is_err(), "{bad}");
        }

        write(&dir, "b.txt", "2\n");
        git(&dir, &["add", "."]);
        git(&dir, &["commit", "-qm", "topic work"]);
        checkout(&dir, "main", false).await.unwrap();
        assert!(
            delete_branch(&dir, "topic", false)
                .await
                .unwrap_err()
                .1
                .contains("not merged")
        );
        delete_branch(&dir, "topic", true).await.unwrap();
        assert!(
            delete_branch(&dir, "main", false)
                .await
                .unwrap_err()
                .1
                .contains("switch to another")
        );

        rename_branch(&dir, "feature", "feature-2").await.unwrap();
        assert!(
            branches(&dir)
                .await
                .unwrap()
                .iter()
                .any(|b| b.name == "feature-2")
        );
        assert!(rename_branch(&dir, "feature-2", "main").await.is_err());
        assert!(checkout(&dir, "missing", false).await.is_err());
        assert!(checkout(&dir, "--detach", false).await.is_err());
        fs::remove_dir_all(&dir).unwrap();
        fs::remove_dir_all(&remote).unwrap();
    }

    #[tokio::test]
    async fn a_switch_that_would_lose_local_changes_is_refused_by_git_not_forced() {
        let dir = repo("br-dirty");
        write(&dir, "a.txt", "1\n");
        git(&dir, &["add", "."]);
        git(&dir, &["commit", "-qm", "base"]);
        git(&dir, &["switch", "-qc", "other"]);
        write(&dir, "a.txt", "other\n");
        git(&dir, &["commit", "-qam", "other change"]);
        git(&dir, &["switch", "-q", "main"]);
        write(&dir, "a.txt", "local edit\n");
        let error = checkout(&dir, "other", false).await.unwrap_err();
        assert!(
            error.1.contains("overwritten") || error.1.contains("local changes"),
            "{}",
            error.1
        );
        assert_eq!(status(&dir).await.unwrap().branch.as_deref(), Some("main"));
        assert_eq!(
            fs::read_to_string(dir.join("a.txt")).unwrap(),
            "local edit\n"
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[tokio::test]
    async fn undo_keeps_the_work_staged_or_unstaged_and_refuses_pushed_history() {
        let remote = repo("undo-remote");
        git(&remote, &["config", "receive.denyCurrentBranch", "ignore"]);
        let dir = repo("undo");
        git(
            &dir,
            &["remote", "add", "origin", &remote.to_string_lossy()],
        );
        write(&dir, "a.txt", "1\n");
        git(&dir, &["add", "."]);
        git(&dir, &["commit", "-qm", "one"]);
        git(&dir, &["push", "-qu", "origin", "main"]);
        write(&dir, "b.txt", "2\n");
        git(&dir, &["add", "."]);
        git(&dir, &["commit", "-qm", "two"]);
        write(&dir, "c.txt", "3\n");
        git(&dir, &["add", "."]);
        git(&dir, &["commit", "-qm", "three"]);
        let st = status(&dir).await.unwrap();
        assert_eq!(st.unpushed.len(), 2);
        let pushed = String::from_utf8(
            must(&dir, &["rev-parse", "origin/main"], READ_TIMEOUT)
                .await
                .unwrap(),
        )
        .unwrap();
        assert!(undo_commits(&dir, pushed.trim(), true).await.is_err());
        // Undo "two" and "three" but keep their files staged.
        let two = st.unpushed[1].id.clone();
        undo_commits(&dir, &two, true).await.unwrap();
        let st = status(&dir).await.unwrap();
        assert!(st.unpushed.is_empty());
        assert!(st.changes.iter().all(|c| c.staged) && st.changes.len() == 2);
        assert!(dir.join("b.txt").exists() && dir.join("c.txt").exists());
        // Mixed leaves them as plain new files.
        git(&dir, &["commit", "-qm", "again"]);
        let head = String::from_utf8(
            must(&dir, &["rev-parse", "HEAD"], READ_TIMEOUT)
                .await
                .unwrap(),
        )
        .unwrap();
        undo_commits(&dir, head.trim(), false).await.unwrap();
        let st = status(&dir).await.unwrap();
        assert!(
            st.changes
                .iter()
                .all(|c| !c.staged && c.kind == Kind::Untracked)
        );
    }

    #[tokio::test]
    async fn ignoring_adds_one_escaped_line_for_untracked_files_only() {
        let dir = repo("ignore");
        write(&dir, "kept.txt", "x\n");
        git(&dir, &["add", "."]);
        git(&dir, &["commit", "-qm", "init"]);
        write(&dir, "build/out [1].js", "y\n");
        write(&dir, "notes.txt", "z\n");
        assert_eq!(
            ignore(&dir, "build/out [1].js", IgnoreScope::File)
                .await
                .unwrap(),
            "/build/out \\[1].js"
        );
        assert_eq!(
            ignore(&dir, "notes.txt", IgnoreScope::File).await.unwrap(),
            "/notes.txt"
        );
        let st = status(&dir).await.unwrap();
        // Only the new .gitignore remains; both files are hidden now.
        assert_eq!(
            st.changes
                .iter()
                .map(|c| c.path.as_str())
                .collect::<Vec<_>>(),
            [".gitignore"]
        );
        assert!(ignore(&dir, "kept.txt", IgnoreScope::File).await.is_err());
        write(&dir, "tmp/a.log", "1\n");
        assert_eq!(
            ignore(&dir, "tmp/a.log", IgnoreScope::Folder)
                .await
                .unwrap(),
            "/tmp/"
        );
        ignore(&dir, "tmp/a.log", IgnoreScope::Folder).await.ok();
        let text = fs::read_to_string(dir.join(".gitignore")).unwrap();
        assert_eq!(text.lines().filter(|l| *l == "/tmp/").count(), 1);
    }
}
