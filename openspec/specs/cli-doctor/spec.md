# cli-doctor Specification

## Purpose
Defines the first `lh` CLI commands: version, environment diagnostics that tell a user whether the machine is ready for Little Helper, and daemon status.

## Requirements

### Requirement: Version
`lh --version` SHALL print `lh <semver>` and exit with status 0.

#### Scenario: Print version
- **WHEN** the user runs `lh --version`
- **THEN** the output is `lh ` followed by the package version and the exit status is 0

### Requirement: Doctor diagnostics
`lh doctor` SHALL run independent checks and print one line per check with a status of `ok`, `warn` or `fail` and a short explanation. Each network check SHALL time out within 2 seconds. The exit status SHALL be 1 if any check is `fail`, otherwise 0.

#### Scenario: Healthy machine
- **WHEN** all checks pass
- **THEN** every line shows `ok` and the exit status is 0

#### Scenario: Missing local model server
- **WHEN** nothing listens on the local model URL
- **THEN** that check shows `warn` with a hint to start Ollama
- **AND** the exit status is 0 if no check failed

#### Scenario: Missing git
- **WHEN** `git` is not on PATH
- **THEN** that check shows `fail` and the exit status is 1

### Requirement: Doctor check set
The doctor SHALL check: `os` (OS and architecture, always `ok`); `data_dir` writable (`fail` if not); `git` on PATH (`fail` if missing); `local_model` server at `LH_OLLAMA_URL` or `http://127.0.0.1:11434` (`warn` if unreachable, lists models when reachable); `office` — LibreOffice `soffice` found (`warn` if missing); `sandbox` — the OS sandbox for `shell_run` works (`ok` with the mechanism name, `warn` with what to install or fix); `daemon` reachable (`warn` if not).

#### Scenario: Models listed
- **WHEN** the local model server is reachable and has models installed
- **THEN** the `local_model` line is `ok` and names the installed models

#### Scenario: Sandbox check
- **WHEN** the user runs `lh doctor --json`
- **THEN** the checks include `sandbox`, after `office` and before `daemon`

### Requirement: Machine-readable doctor output
`lh doctor --json` SHALL print a single JSON object `{ "checks": [ { "id", "status", "message" } ], "ok": bool }` and nothing else on stdout.

#### Scenario: JSON output
- **WHEN** the user runs `lh doctor --json`
- **THEN** stdout parses as JSON with a `checks` array whose ids include `os`, `data_dir`, `git`, `local_model`, `office`, `daemon`

### Requirement: Daemon status
`lh status` SHALL query the daemon health endpoint and print its version, API version and uptime; if the daemon is not reachable it SHALL print a message telling how to start it and exit with status 2.

#### Scenario: Daemon running
- **WHEN** the daemon is running and the user runs `lh status`
- **THEN** the output contains the daemon version and uptime and the exit status is 0

#### Scenario: Daemon not running
- **WHEN** no daemon is reachable
- **THEN** the output says the daemon is not running, suggests `lhd`, and the exit status is 2

### Requirement: Doctor warns about an outdated service
The `daemon` check of `lh doctor` SHALL compare the running daemon's health with this build: when the API level is lower or feature groups are missing it SHALL be `warn`, name the missing groups and suggest `lh service update`.

#### Scenario: Doctor warns about an outdated service
- **WHEN** the running daemon lists every feature group but `goals` and `workspaces`
- **THEN** the `daemon` check is `warn`, its message names `goals, workspaces` and `lh service update`
- **AND** with a daemon of the current build the check is `ok`

### Requirement: Doctor secret vault check
`lh doctor` SHALL include a `secrets` check built from the daemon's `GET /v1/secret-store` (never by reading the OS store from `lh`), listed last after `signing`: `ok` with the number of secrets in the one vault item and which old per-secret items were migrated (or that none were); `warn` when the vault could not be read or old items are left; `ok` with "unknown" and the reason when the daemon is not running or predates the vault.

#### Scenario: Doctor shows the secret vault
- **WHEN** the daemon reports a vault with 3 secrets migrated from `chatgpt:app`, `openrouter` and `telegram`, then one with a leftover `telegram` item, then a read error, then no daemon
- **THEN** the check is `ok` naming 3 secrets in `little-helper`/`vault` and the migrated accounts, then `warn` naming the leftover, then `warn`, then `ok` with "unknown"
