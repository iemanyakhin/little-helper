# Little Helper — instructions for coding agents

Hybrid personal AI agent in Rust. Concept, architecture and phased plan: `docs/concept.md` (Russian).
Decisions: `docs/adr/`. Behavior contracts: `openspec/specs/` (current) and `openspec/changes/` (in flight).

## Workflow (spec-driven, OpenSpec)

1. No feature work without a change in `openspec/changes/<name>/` (proposal, specs delta, design, tasks).
2. Every `#### Scenario` maps to at least one automated test; name tests after the scenario.
3. Implement task by task, tick `- [x]` in `tasks.md` as you go.
4. Before finishing: `openspec validate --all --strict` and the checks below must pass.
5. Archive (`openspec archive <name>`) only after CI is green on macOS and Linux.

## Build and check

```sh
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
openspec validate --all --strict
```

The default features of `lhd` build whisper.cpp and libopus from C/C++ sources: CMake and a C++ compiler must be installed (Command Line Tools on macOS). Rust ≥ 1.99 (Relate).

Desktop UI (`apps/desktop/ui`, React; see its README): `npm ci && npm run lint && npm test && npm run build` there; `npm run test:e2e` needs `npx playwright install webkit`. Tokens come only from `docs/design/tokens/tokens.json` (`npm run tokens`).

Integration tests of `lhd` and `lh-cli` live in one binary per crate: add a new file as a module under `crates/<crate>/tests/it/` (`use crate::common;`, list it in `it/main.rs`), not as `tests/<name>.rs` — each extra test binary links the whole crate again (~250 MB in debug). Only a test that needs its own process (installs a global tracing subscriber, mutates env vars or the cwd) stays a separate `tests/<name>.rs`. Run one file with `cargo test -p lhd --test it <file>::`.

On macOS build binaries you will run with `scripts/build-dev.sh` (cargo build + `scripts/dev-sign.sh`): ad-hoc signed builds trigger a Keychain dialog after every rebuild, which blocks `lhd` running as a service. One-time setup by the user: `scripts/dev-cert.sh`, then "Always Allow" once per Keychain item. Never run `dev-cert.sh` or trigger Keychain dialogs from an agent. `LH_TEST_TEMP_KEYCHAIN=1 cargo test -p lh-cli --test it dev_signing::` exercises the scripts in a throwaway keychain (no dialogs). The service runs a pinned copy of `lhd` (`<data dir>/bin/lhd`, see `paths::service_binary`), so builds never change what it runs; only `lh service install|update` replace it (they sign the copy with the dev identity, so a plain `cargo build` is enough for the service), and on macOS each new build then costs one Keychain approval — agents never run them against the user's real service.

On the 8 GB MacBook Air (test box; the main machine is a 16 GB MacBook Pro) keep parallel builds low when other heavy work runs: `CARGO_BUILD_JOBS=4`.

## Lessons for agents (2026-12)

Several agents often work in this repo at once, on the user's real Macs. These rules come from things that went wrong.

- **One git worktree per parallel task** (`git worktree add ../lh-wt-<task> -b <branch> origin/main`). Never share a checkout with another agent: files another agent left staged end up in your commit.
- **Stage explicit paths only** (`git add <path>…`, never `git add -A` / `.`), and check `git diff --cached --name-only` right before every commit. Never rewrite pushed history.
- **One build dir per worktree:** `export CARGO_TARGET_DIR="$PWD/target"` from your worktree root, plus `CARGO_PROFILE_DEV_DEBUG=0` to save disk; delete it when your PR is merged. Do NOT share a target dir (or a global `build-dir`) between worktrees: cargo reuses a workspace crate built from another worktree (same metadata; the fingerprint checks the other tree's sources) and builds fail with fields/symbols from someone else's branch (seen 2026-12-03/04). The main checkout keeps `~/Projects/little-helper/target`. Free space with `scripts/clean-target.sh` (incremental caches; `--all` for the whole dir). Never delete individual build-hash dirs: cargo still treats them as fresh and linking fails.
- **Do not run `lh service update` or `lh service install`** against the user's real service, and do not trigger Keychain dialogs: each new build costs the user an approval, so the user decides when. Build, test and tell the user what to run.
- **MacBook Air 8 GB:** one cargo job at a time (no parallel `cargo test` from two agents), `CARGO_BUILD_JOBS=4`, `CARGO_PROFILE_DEV_DEBUG=0`; on low disk also `CARGO_INCREMENTAL=0`. Avoid release builds unless asked.
- **macOS privacy permissions (TCC) follow the binary path.** `lhd` is a bare executable, so its Calendars and Microphone grants are keyed by path plus its code requirement. Helpers it spawns (osascript) are attributed to it. Moving the service binary, as `pin-service-binary` did on 2026-12-02, silently turns the grant into `not_determined`, even though System Settings still shows lhd as on (that entry is the old path). The daemon never asks on its own; the user re-grants with `lh calendar connect eventkit`. Read TCC state from the tccd log (`/usr/bin/log show --predicate 'process == "tccd"'`; in zsh `log` is a builtin), never by editing TCC.db. ADR 0008, amendment 2026-12-04.
- **Private research stays outside git** (`~/Documents/little-helper-private/`, on the Air in iCloud Drive `Documents/little-helper-private/`): market research, promo drafts, corporate tracks. The repo only references them by name.

## Rules

- macOS is primary, Linux must build and pass tests. OS-specific code only in `crates/lh-platform`, behind functions/traits that take inputs explicitly so both OS paths are unit-testable on either OS.
- No hard-coded `~/Library/...` or `~/.config/...` paths outside `lh-platform::paths`.
- Dates and times are computed by code (jiff), never by a language model.
- The daemon listens on loopback only until remote access with authentication exists.
- API wire types live in `crates/lh-proto`; error bodies are `{ "error": { "code", "message" } }`.
- Secrets never go to git or logs. Tests use `LH_HOME=<tempdir>`.
- Spec artifacts in English; user-facing docs in Russian.
- `spikes/` holds throwaway experiments (standalone cargo projects, not workspace members). Do not depend on them.

## Layout

```
crates/lh-core           shared types, version, errors
crates/lh-platform       OS differences (paths, secrets vault, autostart, sandbox, code signatures, EventKit via JXA, OCR, speech engines and players)
crates/lh-models         model providers: one streaming chat contract over 3 wire protocols
crates/lh-memory         memory graph contract + SQLite engine, people
crates/lh-memory-relate  Relate engine (default, ADR 0002)
crates/lh-time           date engine (jiff)
crates/lh-calendar       EventKit / CalDAV
crates/lh-projects       workspace projects and templates
crates/lh-index          file index (tantivy)
crates/lh-office         office read / edit / preview
crates/lh-skills         SKILL.md registry
crates/lh-voice          audio decoding, whisper.cpp (Transcriber), energy VAD, Ogg/Opus encoding
crates/lh-proto          HTTP API types
crates/lh-client         API client
crates/lhd               daemon (lib + bin)
crates/lh-cli            `lh` CLI
apps/desktop             Tauri app (src-tauri) + React UI (ui)
openspec/                specs and changes
docs/                    concept, ADRs (docs/adr/README.md), plans, acceptance, design
spikes/                  Ф0 experiments
scripts/                 dev-cert.sh, dev-sign.sh, build-dev.sh, build-dmg.sh, clean-target.sh,
                         e2e-smoke.sh (CLI smoke on a scratch daemon), e2e-demo-data.sh
```
