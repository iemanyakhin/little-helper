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

Desktop UI (`apps/desktop/ui`, React; see its README): `npm ci && npm run lint && npm test && npm run build` there; `npm run test:e2e` needs `npx playwright install webkit`. Tokens come only from `docs/design/tokens/tokens.json` (`npm run tokens`).

On macOS build binaries you will run with `scripts/build-dev.sh` (cargo build + `scripts/dev-sign.sh`): ad-hoc signed builds trigger a Keychain dialog after every rebuild, which blocks `lhd` running as a service. One-time setup by the user: `scripts/dev-cert.sh`, then "Always Allow" once per Keychain item. Never run `dev-cert.sh` or trigger Keychain dialogs from an agent. `LH_TEST_TEMP_KEYCHAIN=1 cargo test -p lh-cli --test it dev_signing::` exercises the scripts in a throwaway keychain (no dialogs). The service runs a pinned copy of `lhd` (`<data dir>/bin/lhd`, see `paths::service_binary`), so builds never change what it runs; only `lh service install|update` replace it (they sign the copy with the dev identity, so a plain `cargo build` is enough for the service), and on macOS each new build then costs one Keychain approval — agents never run them against the user's real service.

On the 8 GB dev Mac keep parallel builds low when other heavy work runs: `CARGO_BUILD_JOBS=4`.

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
crates/lh-core      shared types, version, errors
crates/lh-platform  OS differences (paths, secrets, autostart, sandbox, code signatures; OCR later)
crates/lh-models    model providers: one streaming chat contract over 3 wire protocols
crates/lh-proto     HTTP API types
crates/lhd          daemon (lib + bin)
crates/lh-cli       `lh` CLI
openspec/               specs and changes
docs/                   concept and ADRs
spikes/                 Ф0 experiments
scripts/                dev-cert.sh, dev-sign.sh, build-dev.sh (macOS dev signing)
```
