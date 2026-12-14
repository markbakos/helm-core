# Helm Core

A lightweight local hub for running and watching coding-agent sessions (Codex CLI, Claude Code) across many projects and profiles, with terminals in the browser and attention alerts. A shared skills bank and a git workbench are planned.

**Status:** early (0.1). It works for Claude Code and Codex on Linux; macOS should work but is untested; Windows is not supported yet.

## What it does

- Keeps a list of your **projects** (folders) and **profiles** (a tool's settings folder, for example a second Codex or Claude Code account). Profiles are found next to the tools' usual folders or added by browsing to them or typing a path; nothing is tied to particular names. Projects are chosen with a folder browser that marks git repositories.
- Starts a session for a project and profile in one click: continue the last conversation, pick a previous one with the tool's own list, or start fresh. Terminals run inside the app, can sit side by side, and keep running when you hide them or close the tab.
- Shows what every session is doing: **working**, **needs you**, **done**, **ready** or **stopped**, with the sessions that need you at the top, in the tab title and, if you want, as a desktop notification (mutable per project).
- For Claude Code, shows how many sub-agents a session has running and what kind. Sessions you had open when the daemon restarted come back as stopped, with a Resume button.
- Runs your **project commands**: save what you type (`npm run db`, `npm run start:dev`), start them in order with one click from the Projects tab, stop them with Ctrl+C or your own stop command. Each runs in its own terminal.
- Sorts projects into **sections** you name (drag a project onto one) and gives each a **Git** and a **Commands** tab: branches grouped like WebStorm with search and "back to main", unpushed commits you can copy or undo (soft or mixed), and untracked files you can send to `.gitignore`.
- Saves commands from the terminal too: `helm-core script add "Dev" -c "npm run db" -w 3 -c "npm run start:dev"` in a project folder (an agent can run it for you).
- Manages your **agent profiles** in an Agents tab: create a new Codex or Claude Code profile for a new account and sign in to it from a terminal, edit its `AGENTS.md` / `CLAUDE.md`, manage its MCP servers (through the tool's own `mcp add` / `mcp remove`), and open its folder, or any project's, in your file manager.

How "needs you" is known: Claude Code reports it through hooks that are passed to each launch only. Codex does not report approvals, so for Codex it is a guess from the terminal going quiet after you send something. It can be wrong.

Your tools' own configuration is never edited, and credentials are never read.

## Install

Requires Rust, Node.js and, for start-at-login, systemd (Linux).

```sh
./contrib/install.sh      # builds, installs to ~/.local/bin, starts at login
helm-core url             # prints the link that signs this browser in (needed once per browser)
```

Run the same script again to update. Restarting stops running sessions; they come back as stopped and can be resumed.

The app listens on `http://127.0.0.1:7777` only. Without systemd, run `helm-core` yourself. Settings live in `config.toml` in the data directory (`~/.local/share/helm-core` on Linux) and can be edited by hand. `HELM_CORE_CLAUDE_BIN` and `HELM_CORE_CODEX_BIN` point to a tool that is not on `PATH`.

## License

MIT, see [LICENSE](LICENSE).

## Development

Requires Rust (stable) and Node.js.

```sh
# UI (first time, and after UI changes)
cd ui && npm install && npm run build && cd ..

# Run the daemon (debug build: http://127.0.0.1:7778, data in helm-core-dev)
cargo run

# Checks
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test

# Release build (http://127.0.0.1:7777, data in helm-core); embeds ui/dist
cargo build --release
```

Debug and release builds use different ports and data directories, so a development build can run next to an installed release. Override with `HELM_CORE_PORT` and `HELM_CORE_DATA_DIR`. For UI development run `npm run dev` in `ui/` while the debug daemon is running.
