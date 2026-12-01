## Why

Phase 0 of the plan (docs/concept.md §8) needs a buildable foundation before any feature work: a Rust workspace that compiles and tests on macOS and Linux, a daemon that clients can talk to, and a CLI that tells the user whether the machine is ready (local model, LibreOffice, git, data directory). Without this, every later change would re-decide layout, paths and CI.

## What Changes

- Cargo workspace with the first crates: `lh-core`, `lh-platform`, `lh-proto`, `lhd`, `lh-cli` (binary `lh`). Further crates are added by the changes that need them.
- Per-OS data/config/cache directories with a single override (`LH_HOME`).
- `lhd` daemon: HTTP server bound to loopback by default, `GET /v1/health`.
- `lh` CLI: `--version`, `doctor` (human and `--json` output), `status` (queries the daemon health endpoint).
- CI workflow (GitHub Actions) building and testing on macOS arm64 and Linux x86_64, plus `openspec validate`.
- Repository conventions: `AGENTS.md`, `rustfmt`/`clippy` settings, ADR folder.

Out of scope: agent loop, model providers, memory, GTD, Tauri app, daemon autostart (launchd/systemd), authentication of remote clients (the daemon only listens on loopback in this change).

## Capabilities

### New Capabilities
- `platform-paths`: where Little Helper keeps data, config and cache on each OS, and how to override it.
- `daemon-health`: the daemon's network exposure and health endpoint.
- `cli-doctor`: the `lh` CLI version, environment diagnostics and daemon status commands.

### Modified Capabilities
None.

## Impact

New repository code only. Adds crates.io dependencies (tokio, axum, clap, serde, directories, reqwest). CI needs a GitHub remote to run; the workflow file is ready before the remote exists.
