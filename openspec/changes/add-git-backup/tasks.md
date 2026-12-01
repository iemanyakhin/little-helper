# Tasks

## 1. Export and commit

- [x] 1.1 Deterministic export (facts with history, entities, settings copy, README), private exclusion
- [x] 1.2 Backup repo init, debounced auto-commit with summary message, push with status/retry
- [x] 1.3 Tests: stable output, private facts excluded, commit message summary, push failure (unreachable remote) — `lhd/tests/backup.rs` (`stable_output`, `private_facts_excluded`, `commit_message_summary`), `lh-cli/tests/backup.rs` (`push_failure`, incl. retry after the remote appears)

## 2. CLI and restore

- [x] 2.1 `lh backup status|now|remote set|remote clear` with public-remote warning
- [x] 2.2 `lh restore <url|path> [--replace]`
- [x] 2.3 Tests: public remote warning (mock API), round trip, existing memory protected — `lh-cli/tests/backup.rs` (`public_remote_warning`, `existing_memory_protected`), `lhd/tests/backup.rs` (`round_trip`), contract `import_keeps_everything` on both engines

## 3. Verification

- [x] 3.1 fmt, clippy, tests, `openspec validate --all --strict` (2026-12-01: 422 tests passed, 0 failed)
- [x] 3.2 Live with the user: create a private GitHub repo for memory, `lh backup remote set`, see commits appear; restore into a temporary LH_HOME and compare
  - 2026-12-01 (agent, real data dir, no remote): service rebuilt (`scripts/build-dev.sh`, `lh service restart`); `lh backup status` → no commit, pending; `lh backup now` → 1 commit `memory: 1 added, 1 edited` (2 facts exported, 1 private fact excluded, author `Little Helper <lh@localhost>`), files only in `<data>/backup/`, no remote; second `lh backup now` → nothing changed, status pending none. Remote + restore steps remain for the user.
  - 2026-12-01 live: user created private repo iemanyakhin/little-helper-memory; `lh backup remote set` + `lh backup now` pushed commit b0b301c (status: up to date, private facts not exported). Restore from that GitHub URL into a temp LH_HOME with a separate lhd: 2 facts (1 current) restored with history, index rebuilt, settings restored, remote kept; current non-private facts identical to the live store. Temp dir removed.
