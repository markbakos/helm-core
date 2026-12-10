# Helm Core

A lightweight local hub for running and watching coding-agent sessions (Codex CLI, Claude Code) across many projects and profiles, with terminals in the browser, attention alerts, a shared skills bank and, later, a git workbench.

**Status:** early design. There is no code, build or installer yet, and nothing here is usable.

## Planned

- Saved projects and profiles; start or resume a session in one click.
- One overview of every running session, with the ones that need you first.
- A single small native binary that starts at boot; no containers.
- Linux first, cross-platform by design.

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
