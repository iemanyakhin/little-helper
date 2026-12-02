# dev-signing Specification

## Purpose
Keeps macOS Keychain access approvals valid across rebuilds of development binaries, so the daemon can run as a service without repeated prompts.

## Requirements

### Requirement: Local signing identity
`scripts/dev-cert.sh` SHALL create, once, a self-signed code-signing certificate and private key named "Little Helper Dev" in the user's login keychain, valid for 10 years, and SHALL do nothing (exit 0) if it already exists. The script SHALL explain each system prompt it triggers.

#### Scenario: Idempotent
- **WHEN** the identity already exists and the script runs again
- **THEN** it reports that the identity exists and changes nothing

### Requirement: Stable signature for dev builds
`scripts/dev-sign.sh` SHALL sign `target/debug/lh` and `target/debug/lhd` (or given paths) with the "Little Helper Dev" identity and fixed identifiers `dev.littlehelper.lh` and `dev.littlehelper.lhd`; `scripts/build-dev.sh` SHALL run `cargo build` and then the signing, SHALL NOT change what the service runs, and SHALL print the hint `lh service update`. Two consecutive builds SHALL produce binaries with the same designated requirement.

#### Scenario: Same designated requirement after rebuild
- **WHEN** `lhd` is built and signed, then changed, rebuilt and signed again
- **THEN** `codesign -d -r-` prints the same designated requirement for both builds

#### Scenario: Identity missing
- **WHEN** `dev-sign.sh` runs without the identity
- **THEN** it exits non-zero and tells the user to run `scripts/dev-cert.sh`

### Requirement: Doctor signing check
On macOS `lh doctor` SHALL include a `signing` check: `ok` when `lhd` has a non-ad-hoc signature, `warn` when it is ad-hoc signed and the service is installed (with the fix: `scripts/build-dev.sh`, which runs `scripts/dev-sign.sh`, then `lh service update`), `ok` with a note otherwise. On Linux the check SHALL be `ok` with "not applicable".

#### Scenario: Ad-hoc daemon as a service
- **WHEN** the service is installed and `lhd` is ad-hoc signed
- **THEN** `lh doctor --json` has a `signing` check with status `warn` mentioning `scripts/dev-sign.sh`
