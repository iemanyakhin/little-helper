## MODIFIED Requirements

### Requirement: Sandbox policy
The platform layer SHALL run a command under a policy with: readable paths (default: whole filesystem minus deny-listed secret paths; read-limited mode: only OS system folders, the working folder, the temp dir and listed paths, metadata elsewhere), writable paths (explicit list; the working folder unless read-only), denied secret paths and secret file names, network allowed or denied, optional CPU-seconds and file-size limits applied without re-quoting the command, and an explicit environment from which secrets such as `*_API_KEY` and `*_TOKEN` are removed.

#### Scenario: Environment scrubbed
- **WHEN** the daemon environment has `OPENROUTER_API_KEY` set and a sandboxed command prints its environment
- **THEN** the output does not contain `OPENROUTER_API_KEY`

#### Scenario: Read-only mode reads the working folder and writes only the temp dir
- **WHEN** a read-limited policy with a read-only working folder runs `cat doc.txt`, writes to `$TMPDIR`, reads a file of the home outside the readable paths and touches files inside and outside
- **THEN** the document and the temp file are read, the outside file is not, and no file is created

#### Scenario: Read-only mode denies network and secrets
- **WHEN** a read-limited policy runs `cat` on a denied folder and on a `.env` file inside the working folder and connects to a local listener
- **THEN** no secret is printed and no connection reaches the host

#### Scenario: Limits wrapper keeps the command text
- **WHEN** a policy with CPU and file limits runs `echo "a b" '$HOME' && ulimit -t`
- **THEN** the output is `a b $HOME` and the CPU limit
