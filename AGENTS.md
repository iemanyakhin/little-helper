# Hearth — instructions for coding agents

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

On the 8 GB dev Mac keep parallel builds low when other heavy work runs: `CARGO_BUILD_JOBS=4`.

## Rules

- macOS is primary, Linux must build and pass tests. OS-specific code only in `crates/hearth-platform`, behind functions/traits that take inputs explicitly so both OS paths are unit-testable on either OS.
- No hard-coded `~/Library/...` or `~/.config/...` paths outside `hearth-platform::paths`.
- Dates and times are computed by code (jiff), never by a language model.
- The daemon listens on loopback only until remote access with authentication exists.
- API wire types live in `crates/hearth-proto`; error bodies are `{ "error": { "code", "message" } }`.
- Secrets never go to git or logs. Tests use `HEARTH_HOME=<tempdir>`.
- Spec artifacts in English; user-facing docs in Russian.
- `spikes/` holds throwaway experiments (standalone cargo projects, not workspace members). Do not depend on them.

## Layout

```
crates/hearth-core      shared types, version, errors
crates/hearth-platform  OS differences (paths now; secrets, sandbox, OCR later)
crates/hearth-proto     HTTP API types
crates/hearthd          daemon (lib + bin)
crates/hearth-cli       `hearth` CLI
openspec/               specs and changes
docs/                   concept and ADRs
spikes/                 Ф0 experiments
```
