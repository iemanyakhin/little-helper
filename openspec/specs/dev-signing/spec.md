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
`scripts/dev-sign.sh` SHALL sign `target/debug/lh` and `target/debug/lhd` (or given paths) with the "Little Helper Dev" identity and fixed identifiers `dev.littlehelper.lh` and `dev.littlehelper.lhd`. Two consecutive builds SHALL produce binaries with the same designated requirement.

#### Scenario: Same designated requirement after rebuild
- **WHEN** `lhd` is built and signed, then changed, rebuilt and signed again
- **THEN** `codesign -d -r-` prints the same designated requirement for both builds

#### Scenario: Identity missing
- **WHEN** `dev-sign.sh` runs without the identity
- **THEN** it exits non-zero and tells the user to run `scripts/dev-cert.sh`

### Requirement: Dev build script
`scripts/build-dev.sh` SHALL run `cargo build` and then the signing, SHALL NOT change what the service runs, and SHALL print the hint `lh service update` (which signs the service's own copy, so a plain `cargo build` is enough for the service).

#### Scenario: Dev build leaves the service alone
- **WHEN** `scripts/build-dev.sh` runs while the service is installed
- **THEN** `target/debug/lh` and `target/debug/lhd` are built and signed, the service keeps running its pinned copy, and the script prints the hint `lh service update`

### Requirement: Doctor signing check
On macOS `lh doctor` SHALL include a `signing` check: `ok` when `lhd` has a non-ad-hoc signature, `warn` when it is ad-hoc signed and the service is installed (with the fix: `lh service update`, which signs the service's copy with the «Little Helper Dev» identity, created once with `scripts/dev-cert.sh`), `ok` with a note otherwise. On Linux the check SHALL be `ok` with "not applicable".

#### Scenario: Ad-hoc daemon as a service
- **WHEN** the service is installed and `lhd` is ad-hoc signed
- **THEN** `lh doctor --json` has a `signing` check with status `warn` mentioning `lh service update` and `scripts/dev-cert.sh`

#### Scenario: Plain cargo build is signed on update
- **WHEN** on macOS the service is installed and `lh service update` gets a real ad-hoc (linker-signed) build, with the real signature probe and `codesign` run with the arguments `lh` builds
- **THEN** the pinned copy carries identifier `dev.littlehelper.lhd`, the hardened runtime and the `lhd` entitlements, the build is unchanged, the service is restarted, and the same build again changes nothing
