## Why

Memory is only trustworthy if it survives a lost laptop and can be inspected outside the app (concept §5.4 "Бэкап в git", scenario 6). A deterministic export committed to a private git repository gives history, diffs and a one-command restore.

## What Changes

- Deterministic export of memory (current facts with history, entities; candidates excluded) and settings to a local git repository in the data directory: one JSONL file per kind, sorted by id, stable formatting.
- Automatic commit after changes (debounced, default 5 minutes) with a generated summary message ("+3 facts, ~1 edited, -1 forgotten"); optional push to a user-configured remote.
- Private facts are excluded from the export by default; including them requires an explicit setting.
- `lh backup status|now|remote set <url>|remote clear` and `lh restore <git-url-or-path>` that rebuilds the memory store and indexes on a fresh machine.
- A CI test exports, restores into an empty data dir and compares the stores.

Out of scope: encryption of private facts (age) — later; thread journal export; skills (L3) export; project memory (Ф4).

## Capabilities

### New Capabilities
- `git-backup`: export format, auto-commit, push, restore and their CLI.

### Modified Capabilities
None.

## Impact

`lh-memory` gains export/import; `lhd` a debounced backup task; git via the `git` CLI (already required by `lh doctor`); credentials for push come from the user's git setup (Keychain helper), never stored by Little Helper.
