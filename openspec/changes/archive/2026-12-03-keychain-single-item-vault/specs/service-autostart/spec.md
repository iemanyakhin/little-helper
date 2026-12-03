## MODIFIED Requirements

### Requirement: Refuse unstable builds on macOS
On macOS installing or updating the pinned copy from a source that is ad-hoc signed, unsigned or whose signature cannot be read SHALL sign a temporary copy with the «Little Helper Dev» identity (identifier `dev.littlehelper.lhd`, hardened runtime, `lhd` entitlements; as `scripts/dev-sign.sh`) and pin that copy, leaving the source unchanged. When the identity does not exist or signing fails it SHALL fail with a message naming `scripts/build-dev.sh`, `scripts/dev-cert.sh` and `--allow-unsigned`, and nothing SHALL be written; `--allow-unsigned` SHALL accept the source as it is. Linux SHALL NOT check signatures.

#### Scenario: Ad-hoc build refused on macOS
- **WHEN** on macOS `lh service install` runs with an ad-hoc signed `lhd` and without `--allow-unsigned`, and no signer is available
- **THEN** it fails naming `scripts/build-dev.sh` and `--allow-unsigned`, no copy and no definition are written and the service manager is not called; with `--allow-unsigned` the install succeeds; on Linux the same binary installs without the flag

#### Scenario: Sign ad-hoc builds on update
- **GIVEN** the service is installed and the identity exists
- **WHEN** `lh service update` runs with an ad-hoc build, then again with the same build, then with another ad-hoc build while the identity is missing
- **THEN** the first run pins a signed copy (codesign gets the identity hash, identifier, runtime and entitlements), leaves the build unchanged and restarts the service; the second replaces and restarts nothing; the third fails naming `scripts/dev-cert.sh` and `--allow-unsigned` and leaves the copy unchanged
