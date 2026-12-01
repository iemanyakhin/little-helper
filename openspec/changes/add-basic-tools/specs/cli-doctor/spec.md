## MODIFIED Requirements

### Requirement: Doctor check set
The doctor SHALL check: `os` (OS and architecture, always `ok`); `data_dir` writable (`fail` if not); `git` on PATH (`fail` if missing); `local_model` server at `LH_OLLAMA_URL` or `http://127.0.0.1:11434` (`warn` if unreachable, lists models when reachable); `office` — LibreOffice `soffice` found (`warn` if missing); `sandbox` — the OS sandbox for `shell_run` works (`ok` with the mechanism name, `warn` with what to install or fix); `daemon` reachable (`warn` if not).

#### Scenario: Models listed
- **WHEN** the local model server is reachable and has models installed
- **THEN** the `local_model` line is `ok` and names the installed models

#### Scenario: Sandbox check
- **WHEN** the user runs `lh doctor --json`
- **THEN** the checks include `sandbox`, after `office` and before `daemon`
