## Context

First code in the repo. Single developer, macOS arm64 primary (8 GB RAM), Linux x86_64 must build and test from day one. The concept (docs/concept.md §5.2) lists ~15 crates; creating them all now would add empty scaffolding to maintain, so only crates with behavior in this change are created.

## Goals / Non-Goals

**Goals:** a workspace layout later changes extend without moving code; one place for OS differences; a daemon/CLI pair with a versioned HTTP API; CI on both OSes.

**Non-Goals:** autostart, auth, persistence, UI, models.

## Decisions

1. **Crates now:** `hearth-core` (version, error type, shared ids later), `hearth-platform` (paths; later secrets, sandbox, OCR…), `hearth-proto` (API DTOs shared by daemon and clients), `hearthd` (bin + lib for tests), `hearth-cli` (bin `hearth`). Alternative — one crate with modules — rejected: the daemon/client split and platform isolation are the main architectural seams and are cheap to establish now.
2. **Paths:** `directories::ProjectDirs` gives macOS `Application Support`/`Caches` and Linux XDG. A pure function `resolve(env, base_dirs) -> Paths` takes the environment as input so both OS behaviors are unit-testable on either OS. `HEARTH_HOME` override for tests and portable installs.
3. **HTTP stack:** tokio + axum for the daemon; blocking-free `reqwest` (rustls, no OpenSSL — avoids Linux system deps) for the CLI. JSON error body `{ "error": { "code", "message" } }` from day one so later endpoints stay consistent.
4. **Port 38470**, loopback only. Non-loopback refused until the remote-access change adds auth (pairing over iroh, Ф7).
5. **Doctor checks are independent** and run concurrently with a 2 s timeout each; the result model (`Check { id, status, message }`) lives in `hearth-proto` so the desktop app can show the same diagnostics later via the daemon.
6. **Testing:** daemon tests start the router on an ephemeral port in-process; CLI tests use `assert_cmd` with `HEARTH_HOME` in a temp dir and a fake PATH where needed.
7. **Toolchain:** stable Rust, edition 2024, MSRV = whatever CI's stable is (no pin yet); `rust-toolchain.toml` pins `stable` channel with rustfmt and clippy components.

## Risks / Trade-offs

- [Homebrew Rust on the dev Mac vs rustup in CI may differ in version] → CI uses stable via `dtolnay/rust-toolchain`; local `cargo --version` reported in doctor later if it matters.
- [Port collision with other apps] → configurable via `--listen` / `HEARTH_LISTEN`; clear error on bind failure.

## Open Questions

None that change what gets built.
