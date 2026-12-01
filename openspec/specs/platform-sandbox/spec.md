# platform-sandbox Specification

## Purpose
One way to run a child process under OS-level restrictions on both macOS and Linux, so tools never depend on the model behaving well.

## Requirements

### Requirement: Sandbox policy
The platform layer SHALL run a command under a policy with: readable paths (default: whole filesystem minus deny-listed secret paths), writable paths (explicit list), network allowed or denied, and an explicit environment from which secrets such as `*_API_KEY` and `*_TOKEN` are removed.

#### Scenario: Environment scrubbed
- **WHEN** the daemon environment has `OPENROUTER_API_KEY` set and a sandboxed command prints its environment
- **THEN** the output does not contain `OPENROUTER_API_KEY`

### Requirement: OS mechanisms
macOS SHALL use a generated Seatbelt profile via `sandbox-exec`. Linux SHALL use `bwrap` with a read-only bind of `/`, writable binds for the listed paths, masked secret paths and `--unshare-net` when network is denied.

#### Scenario: Availability probe
- **WHEN** the daemon starts
- **THEN** `lh doctor` reports a `sandbox` check: `ok` with the mechanism name, or `warn` with what to install
