# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[Semantic Versioning](https://semver.org/).

## [Unreleased]

## [1.0.0] - 2026-12-15

### Fixed

- A command with several steps now starts all of them even when an earlier one finishes by itself with success (such as `docker compose up -d`). A step that fails, or pressing Stop, holds back the ones still waiting.
- Start and Stop are separate buttons that are always there. Stop runs the stop commands, or sends Ctrl+C to what is running, whether or not Helm Core sees the start command still running.

### Added

- Project colours show everywhere: a tinted tile and bar for projects and sections, a coloured bar on each session in the Sessions list, and a coloured frame and header on each terminal. A project without its own colour uses its section's.
- The folder picker has a path box (type or paste, then Enter), a "Jump to" row with Home, the folders your projects live in and recently chosen folders, and it opens where you last browsed.

### Changed

- Helm Core remembers where you were and what you were doing, across tab switches and reloads: the open view and focused terminal, the chosen project and profile with their tabs, the open diff and commit, ticked files, the amend box, branch search and open folders, a half-written commit message, unsaved command edits, unsaved AGENTS.md/CLAUDE.md edits, the add-project, new-profile, MCP and new-session forms, and whether hidden folders are shown in the picker.
- In Setup the add-project form is at the top, above the project list.

## [0.6.1] - 2026-12-15

### Fixed

- Stop now runs a command's stop command even when its start command has already exited (for example `docker compose up -d`), and the Stop button stays available for commands that have one.

## [0.6.0] - 2026-12-14

### Added

- Agents tab: manage your Codex and Claude Code profiles. Create a brand-new profile (its folder is made for you, for example `~/.codex-profiles/work`) and use **Sign in** to log in to it in a terminal; add the ones found on this computer; edit each profile's `AGENTS.md` / `CLAUDE.md` (a change made elsewhere meanwhile is not overwritten); list, add and remove its MCP servers; open its folder in your file manager; open a terminal set up for that profile.
- Projects get **Open folder** and **Terminal** buttons too.

### Changed

- Profiles moved from Setup to the Agents tab.

## [0.5.1] - 2026-12-14

### Added

- Colours for projects and sections: click the dot next to a project or section to choose from ten fresh colours (two rows of five, ordered by hue, different every time it opens, with a Shuffle button), or type any hex code or use the colour input. A project's colour shows as a stripe in the list.

### Fixed

- A file name starting with a dot (such as `.gitignore`) was shown as `gitignore.` in the changes list.

## [0.5.0] - 2026-12-14

### Added

- Projects tab: a project now has **Git** and **Commands** tabs. Commands moved here from Setup.
- Sections for the project list: create your own (for example "Work"), drag a project onto one, collapse them, or choose the section from the project's header.
- Branches are grouped by the text before each slash, like WebStorm (`feature/…`, `fix/…`), with a search box and a **Back to main** button.
- Unpushed commits: **Copy ID**, and **Undo** back before a commit while keeping its work, either staged or as plain changes. Only commits that are not pushed can be undone this way.
- Untracked files can be added to `.gitignore` (the file, or its folder) from the changes list.
- `helm-core script add NAME -c COMMAND [-s STOP] [-w SECONDS] ...` saves commands for the project you are in, so an agent can add them for you; `helm-core script list` shows them.

### Changed

- Setup no longer lists commands.

## [0.4.1] - 2026-12-14

### Added

- Each project in Setup now has its own Commands section too, so a command for any project (an update script, a deploy, a dev server) can be saved, named and run from there as well as from the Projects tab.

## [0.4.0] - 2026-12-14

### Added

- Commands in the Projects tab: save what you type to run a project (for example `npm run start:dev`), then start it with one click and stop it with another. A set of commands can hold several, started in order with an optional wait between them (for example the database, then the backend); each runs in its own terminal. Stop sends Ctrl+C, or runs a stop command you choose per command, and ends whatever is still running afterwards. Commands run in your own login shell, so `npm`, `nvm` and similar resolve as in your terminal. They work for any project, with or without git.

## [0.3.0] - 2026-12-11

### Added

- Branches in the Projects tab: switch branch (a remote branch gets a local branch that tracks it), create a branch from the current one or any other, rename, and delete (an unmerged branch needs a second confirmation). Git's own refusal is shown when a switch would overwrite local changes; nothing is forced.

## [0.2.0] - 2026-12-11

### Added

- Projects tab: every project's branch and changes at a glance; open one for a commit window like JetBrains' (staged, unstaged and new files in one list with checkboxes, a message box, Commit and Commit and Push, amend), file diffs, unpushed commits with their files, branch list, and Fetch, Pull (fast-forward only) and Push. Discard a file's changes with a patch saved first. Each project in the list shows its branch, changed files, commits to push, commits to pull, or "no remote".

## [0.1.1] - 2026-12-11

### Fixed

- Resuming after a restart or reboot reopened the most recent conversation for every session in the same project, merging them into one. Each session now remembers its own conversation and Resume reopens exactly that one. Sessions saved by earlier versions have no remembered conversation, so Resume opens the tool's picker for them.

## [0.1.0] - 2026-12-11

### Added

- Projects and profiles stored in an editable `config.toml`; profiles are any folder plus a tool (Claude Code or Codex), discovered from usual locations or added by path.
- Agent sessions in daemon-owned terminals: start new, continue the last, or open the tool's own session picker; output replay for reattaching; sessions are remembered across daemon restarts and shown as stopped until resumed.
- Session state (working, needs you, done, idle, stopped) from per-launch Claude Code hooks and Codex notify, plus a quiet-terminal guess for Codex approvals; sub-agent tracking for Claude Code.
- Web UI: session list with a "needs you" queue, terminals in the browser in a scrolling grid that keeps each terminal a usable size (hide without stopping), sub-agent counts that expand to a list, new-session dialog (continue, pick, fresh), setup for profiles, projects and notifications, and the tab title shows how many sessions need you.
- Session list opens from a Sessions button in the top bar instead of a fixed sidebar (remembered, with a needs-you count on the button).
- Terminals can be rearranged by dragging their title bar or with move buttons; open terminals and their order are remembered in the browser.
- Sessions can be renamed (double-click, right-click or F2 on the name, in the list or on the terminal); unnamed ones show as "Unnamed Session". Names survive restarts and Resume.
- Folder picker for choosing project and profile folders: browse, jump up or to any parent, show hidden folders, with git repositories and tool profile folders marked.
- Install script and systemd user unit (`contrib/`), and a tag-triggered release workflow that builds Linux and macOS archives with checksums.
- Desktop notifications (Linux `notify-send`, macOS `osascript`) with a global switch and per-project mute.

- Daemon skeleton: loopback-only server, `/health` endpoint, and the web UI embedded in release binaries.
- Separate default port and data directory for development (debug) and release builds.
- Placeholder React/TypeScript UI that reports daemon status and whether the browser is signed in.
- Access control: per-install token (owner-only file), `Host` and `Origin` checks against DNS rebinding and foreign pages, token required on `/api`, and `helm-core url` to print the login link.
