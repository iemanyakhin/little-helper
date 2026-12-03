# platform-sandbox Specification

## Purpose
One way to run a child process under OS-level restrictions on both macOS and Linux, so tools never depend on the model behaving well.

## Requirements

### Requirement: Sandbox policy
The platform layer SHALL run a command under a policy with: readable paths (default: whole filesystem minus deny-listed secret paths; read-limited mode: only OS system folders, the working folder, the temp dir and listed paths, metadata elsewhere), writable paths (explicit list; the working folder unless read-only), denied secret paths and secret file names, network allowed or denied, and optional CPU-seconds and file-size limits applied without re-quoting the command.

#### Scenario: Read-only mode reads the working folder and writes only the temp dir
- **WHEN** a read-limited policy with a read-only working folder runs `cat doc.txt`, writes to `$TMPDIR`, reads a file of the home outside the readable paths and touches files inside and outside
- **THEN** the document and the temp file are read, the outside file is not, and no file is created

#### Scenario: Read-only mode denies network and secrets
- **WHEN** a read-limited policy runs `cat` on a denied folder and on a `.env` file inside the working folder and connects to a local listener
- **THEN** no secret is printed and no connection reaches the host

#### Scenario: Limits wrapper keeps the command text
- **WHEN** a policy with CPU and file limits runs `echo "a b" '$HOME' && ulimit -t`
- **THEN** the output is `a b $HOME` and the CPU limit

### Requirement: Scrubbed environment
The platform layer SHALL run a sandboxed command with an explicit environment from which secrets such as `*_API_KEY` and `*_TOKEN` are removed.

#### Scenario: Environment scrubbed
- **WHEN** the daemon environment has `OPENROUTER_API_KEY` set and a sandboxed command prints its environment
- **THEN** the output does not contain `OPENROUTER_API_KEY`

### Requirement: OS mechanisms
macOS SHALL use a generated Seatbelt profile via `sandbox-exec`. Linux SHALL use `bwrap` with a read-only bind of `/`, writable binds for the listed paths, masked secret paths and `--unshare-net` when network is denied.

#### Scenario: Availability probe
- **WHEN** the daemon starts
- **THEN** `lh doctor` reports a `sandbox` check: `ok` with the mechanism name, or `warn` with what to install

### Requirement: Secret file names on Linux
On Linux the sandbox SHALL mask files whose names match the secret file names in the working folder, every readable path, every writable path and every read exception, scanning at most 50 000 directory entries per call over all of them (the working folder first, each folder once) and logging a warning when the limit cuts the scan. The sandbox tests SHALL fail instead of skipping when `LH_REQUIRE_SANDBOX=1`, and CI SHALL set it on macOS and Linux.

#### Scenario: Secret file names are masked in every readable folder on Linux
- **WHEN** a read-limited policy has the working folder inside one root, a second root elsewhere and a nested root, with `.env`, `server.pem` and `id_ed25519` files spread over them
- **THEN** the bwrap arguments mask each of these files exactly once, the nested root is not scanned separately and ordinary files are not masked

#### Scenario: Secret names denied in other readable roots
- **WHEN** a read-limited command reads `readme.txt`, `conf/.env` and `server.pem` in a readable root outside the working folder
- **THEN** the readme is printed and neither secret is

### Requirement: Read exceptions inside denied folders
A policy SHALL accept read exceptions: folders inside denied paths that commands may read and execute but never write. Secret file names inside them SHALL stay unreadable. Seatbelt SHALL allow reading them after the denied paths and before the secret-name deny; bwrap SHALL bind them read-only after masking the denied folder.

#### Scenario: Installed skills are readable
- **WHEN** a policy denies a data folder and has its `skills` subfolder as a read exception, and a command runs a script there, reads another file of the data folder, reads a `.env` inside the skill and appends to the script
- **THEN** the script runs, the other data file and the `.env` are not printed and the script is unchanged, both in read-limited and in full-read mode
