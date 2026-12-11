# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- Projects and profiles stored in an editable `config.toml`; profiles are any folder plus a tool (Claude Code or Codex), discovered from usual locations or added by path.
- Agent sessions in daemon-owned terminals: start new, continue the last, or open the tool's own session picker; output replay for reattaching; sessions are remembered across daemon restarts and shown as stopped until resumed.
- Session state (working, needs you, done, idle, stopped) from per-launch Claude Code hooks and Codex notify, plus a quiet-terminal guess for Codex approvals; sub-agent tracking for Claude Code.
- Web UI: session list with a "needs you" queue, terminals in the browser in a scrolling grid that keeps each terminal a usable size (hide without stopping), sub-agent counts that expand to a list, new-session dialog (continue, pick, fresh), setup for profiles, projects and notifications, and the tab title shows how many sessions need you.
- Folder picker for choosing project and profile folders: browse, jump up or to any parent, show hidden folders, with git repositories and tool profile folders marked.
- Install script and systemd user unit (`contrib/`), and a tag-triggered release workflow that builds Linux and macOS archives with checksums.
- Desktop notifications (Linux `notify-send`, macOS `osascript`) with a global switch and per-project mute.

- Daemon skeleton: loopback-only server, `/health` endpoint, and the web UI embedded in release binaries.
- Separate default port and data directory for development (debug) and release builds.
- Placeholder React/TypeScript UI that reports daemon status and whether the browser is signed in.
- Access control: per-install token (owner-only file), `Host` and `Origin` checks against DNS rebinding and foreign pages, token required on `/api`, and `helm-core url` to print the login link.
