# git-backup Specification

## Purpose
Keeps a readable, versioned backup of the user's memory in git and restores it on a new machine with one command.

## Requirements

### Requirement: Deterministic export
The daemon SHALL export memory to `backup/` in the data directory (a git repository it initializes): `facts.jsonl` (all facts incl. superseded, one JSON object per line, keys in fixed order, sorted by id), `entities.jsonl`, `settings.yaml` copy, and `README.md` explaining the format. Exporting the same store twice SHALL produce byte-identical files. Secrets SHALL never be exported.

#### Scenario: Stable output
- **WHEN** the export runs twice without memory changes
- **THEN** git sees no changes

#### Scenario: Private facts excluded
- **WHEN** a private fact exists and `backup.include_private` is not set
- **THEN** the exported files do not contain its text

### Requirement: Automatic commits
After memory changes the daemon SHALL export and commit after a quiet period (`backup.debounce_s`, default 300) with a message summarizing added, edited, forgotten and erased facts. With a remote configured it SHALL push after committing; push failures SHALL be reported in `lh backup status` and retried later without blocking the daemon.

#### Scenario: Commit message summary
- **WHEN** two facts are added and one is forgotten, then the quiet period passes
- **THEN** a new commit exists whose message reports 2 added and 1 forgotten

#### Scenario: Push failure
- **WHEN** the remote is unreachable
- **THEN** the commit is kept locally and `lh backup status` shows the push error and the number of unpushed commits

### Requirement: Backup CLI
`lh backup status` SHALL show the last commit, pending changes, remote and push state; `lh backup now` SHALL export and commit immediately; `lh backup remote set <url>` / `remote clear` SHALL configure the remote. The CLI SHALL warn when the remote is a public GitHub repository.

#### Scenario: Public remote warning
- **WHEN** the user sets a remote that is a public GitHub repository
- **THEN** the CLI warns that memory would be public and asks for confirmation

### Requirement: Restore
`lh restore <git-url-or-path>` SHALL, on a data directory without memory, clone the backup, rebuild the memory store and search index from it and keep the repository as the new backup with the same remote. It SHALL refuse to run if memory already exists unless `--replace` is given (which keeps a copy of the old store).

#### Scenario: Round trip
- **WHEN** a store with facts and history is exported, and restored into an empty data directory
- **THEN** the restored store has the same current facts, histories and flags

#### Scenario: Existing memory protected
- **WHEN** the user runs `lh restore` on a machine that already has memory
- **THEN** nothing changes and the command explains `--replace`

### Requirement: People in the backup
The export SHALL add `nodes.jsonl` (typed entities) and `interactions.jsonl`, sorted by id; private entities, private interactions and interactions naming a left-out entity SHALL be left out unless `backup.include_private`. Restore SHALL read both files when present.

#### Scenario: People export leaves private out
- **WHEN** a private person, a non-private org and three interactions (one with the person, one private) are exported without private data
- **THEN** only the org and its non-private interaction are written, and with private data everything round-trips
