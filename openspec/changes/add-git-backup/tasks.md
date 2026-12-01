# Tasks

## 1. Export and commit

- [ ] 1.1 Deterministic export (facts with history, entities, settings copy, README), private exclusion
- [ ] 1.2 Backup repo init, debounced auto-commit with summary message, push with status/retry
- [ ] 1.3 Tests: stable output, private facts excluded, commit message summary, push failure (unreachable remote)

## 2. CLI and restore

- [ ] 2.1 `lh backup status|now|remote set|remote clear` with public-remote warning
- [ ] 2.2 `lh restore <url|path> [--replace]`
- [ ] 2.3 Tests: public remote warning (mock API), round trip, existing memory protected

## 3. Verification

- [ ] 3.1 fmt, clippy, tests, `openspec validate --all --strict`
- [ ] 3.2 Live with the user: create a private GitHub repo for memory, `lh backup remote set`, see commits appear; restore into a temporary LH_HOME and compare
