# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- Daemon skeleton: loopback-only server, `/health` endpoint, and the web UI embedded in release binaries.
- Separate default port and data directory for development (debug) and release builds.
- Placeholder React/TypeScript UI that reports daemon status and whether the browser is signed in.
- Access control: per-install token (owner-only file), `Host` and `Origin` checks against DNS rebinding and foreign pages, token required on `/api`, and `helm-core url` to print the login link.
