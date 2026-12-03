# shell-tool Specification

## Purpose
Lets the agent run commands when needed, always inside an OS sandbox and only with the user's approval.

## Requirements

### Requirement: Sandboxed command execution
`shell_run` (risk `external`) SHALL run a command line with `/bin/sh -c` in a working folder that must be inside `tools.fs.roots`, inside the platform sandbox: file writes allowed only in the working folder and a per-call temp directory, reads of deny-listed secret paths and secret file names refused, network denied unless `tools.shell.network: true` and the project policy does not turn it off.

#### Scenario: Write outside the working folder
- **WHEN** an approved command runs `touch ~/outside.txt` with working folder `~/Projects/app`
- **THEN** the command fails with a permission error and the file is not created

#### Scenario: Network denied by default
- **WHEN** an approved command runs `curl https://example.com` with default settings
- **THEN** the command fails to connect

#### Scenario: Secret not readable
- **WHEN** an approved command runs `cat ~/.ssh/id_ed25519`
- **THEN** the read is denied by the sandbox

### Requirement: Shell run approval and description
The `shell_run` approval request SHALL show the exact command, working folder and network setting. The tool description SHALL direct inspection of files to `shell_read`.

#### Scenario: Approval shows the command
- **WHEN** the model calls `shell_run` with `curl https://example.com` in `~/Projects/app`
- **THEN** the approval request details contain the exact command, the working folder and whether network is allowed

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

### Requirement: Read-only commands
`shell_read` (risk `read`, untrusted output) SHALL run a command line with `/bin/sh -c` in a working folder inside `tools.fs.roots`, in the platform sandbox's read-limited mode: readable only OS system folders, the roots and its temp dir (minus secret folders and file names), writable only a per-call temp dir, no network, at most 20 s wall clock and 20 s CPU, files at most 64 MiB, 16 KiB per stream. It SHALL run without approval, also after untrusted content.

#### Scenario: shell_read denies writes, network and secrets
- **WHEN** `shell_read` runs `cat budget.csv`, writes to `$TMPDIR`, and then tries `cat .env`, `cat ~/.ssh/id_ed25519`, reading a file outside the roots, `touch` in the working folder and outside, `rm`, and connecting to a local listener
- **THEN** the CSV and the temp write work; every secret and outside read, write, delete and connection fails

#### Scenario: No approval after untrusted content
- **WHEN** in one turn `shell_run` was allowed for the thread, then the model calls `shell_read` twice (untrusted results), then `shell_read` and `shell_run` again
- **THEN** no `shell_read` call asks; the second `shell_run` asks with a reason saying that after reading a file every external action is confirmed

### Requirement: Read-only command helpers
`PATH` of `shell_read` SHALL include `/usr/bin`, `/usr/local/bin` and `/opt/homebrew/bin`; its description SHALL name which of `textutil`, `unzip`, `pdftotext`, `python3` exist and direct changes and network use to `shell_run`. Without a sandbox it SHALL refuse like `shell_run`.

#### Scenario: shell_read is a read tool
- **WHEN** the standard registry is built
- **THEN** `shell_read` has risk `read`, untrusted output, and its description points to `shell_run` for changes (and `shell_run`'s to `shell_read` for inspection)

### Requirement: Project shell policies
The `policy` section of the `.lh/project.yaml` nearest to the working folder (inside the root that contains it) SHALL be respected: `shell_read: ask` (default `allow`) makes every `shell_read` call there ask for approval with a reason naming the policy; `shell_run_network: false` keeps network off for `shell_run` even when `tools.shell.network` is on.

#### Scenario: Project policy ask
- **WHEN** the project of `app/` has `policy.shell_read: ask` and the model calls `shell_read` in `app/docs`
- **THEN** `approval_requested` is journaled with the command, `(read-only)` working folder and a reason naming `policy.shell_read: ask`, and after "allow" the command runs

#### Scenario: Project turns shell_run network off
- **WHEN** `tools.shell.network` is `true` and the project has `policy.shell_run_network: false`
- **THEN** the `shell_run` approval details say `network: denied`

### Requirement: Project policies only tighten
Project shell policies SHALL only tighten (`shell_run_network: true` never turns network on); defaults SHALL not be written to the file; other `shell_read` values SHALL be invalid; an invalid manifest SHALL fail closed (ask, no network).

#### Scenario: Shell policies in the manifest
- **WHEN** manifests with default, `ask`/`false`, invalid and `shell_run_network: true` policies are written, found from a subfolder and parsed
- **THEN** defaults are not written, the policy is found from the subfolder but not above the stop folder, `never` is invalid, and `true` does not turn network on when the global setting is off

### Requirement: Skill scripts in the sandbox
`shell_read` and `shell_run` SHALL pass the installed skills folder (`<data>/skills`, when it exists) as a read exception, so a skill's scripts can be read and run by their absolute path while the rest of the data folder stays unreadable and the skills cannot be changed. Both tool descriptions SHALL say that installed skills are readable.

#### Scenario: Skill scripts run from the installed skills folder
- **WHEN** an installed skill has `scripts/hello.sh` and the model runs it by its absolute path (directly and with `sh`) through `shell_read` and through `shell_run`, also reading `<data>/vault.json` and appending to the script
- **THEN** both runs print the script's output twice, the vault is not printed and the script is unchanged
