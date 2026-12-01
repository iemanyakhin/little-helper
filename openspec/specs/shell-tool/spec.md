# shell-tool Specification

## Purpose
Lets the agent run commands when needed, always inside an OS sandbox and only with the user's approval.

## Requirements

### Requirement: Sandboxed command execution
`shell_run` (risk `external`) SHALL run a command line with `/bin/sh -c` in a working folder that must be inside `tools.fs.roots`, inside the platform sandbox: file writes allowed only in the working folder and a per-call temp directory, reads of deny-listed secret paths refused, network denied unless `tools.shell.network: true`. The approval request SHALL show the exact command, working folder and network setting.

#### Scenario: Write outside the working folder
- **WHEN** an approved command runs `touch ~/outside.txt` with working folder `~/Projects/app`
- **THEN** the command fails with a permission error and the file is not created

#### Scenario: Network denied by default
- **WHEN** an approved command runs `curl https://example.com` with default settings
- **THEN** the command fails to connect

#### Scenario: Secret not readable
- **WHEN** an approved command runs `cat ~/.ssh/id_ed25519`
- **THEN** the read is denied by the sandbox

### Requirement: Limits and result
The command SHALL be killed (with its process group) after 120 s by default (`timeout_s` argument up to 600). The result SHALL contain the exit code, whether it timed out, and stdout and stderr each limited to 16 KiB (keeping the beginning and the end).

#### Scenario: Timeout
- **WHEN** an approved command runs `sleep 1000` with `timeout_s: 1`
- **THEN** the result reports a timeout and no process from it remains

### Requirement: No sandbox, no shell
If the platform sandbox is unavailable, `shell_run` SHALL refuse to run and explain what to install (e.g. `bubblewrap` on Linux); it SHALL never run commands unsandboxed.

#### Scenario: Linux without bubblewrap
- **WHEN** `shell_run` is called on Linux without `bwrap` installed
- **THEN** the result is an error naming `bubblewrap` and no command is executed
