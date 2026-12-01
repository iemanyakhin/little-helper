## Why

On macOS every rebuilt `lh`/`lhd` is ad-hoc signed and looks like a new app to the Keychain, so each build asks again for access to the stored keys and OAuth tokens. When `lhd` runs as a background service (`add-service-autostart`), that prompt blocks requests silently: the live check of the service hung for 90 s on a `SecurityAgent` dialog. Developers need a stable signature, and the daemon must never hang on the secret store.

## What Changes

- `scripts/dev-cert.sh`: one-time creation of a local code-signing identity "Little Helper Dev" in the login keychain (user confirms with their password).
- `scripts/dev-sign.sh` and `scripts/build-dev.sh`: sign `lh` and `lhd` with that identity after each build, with a stable identifier, so "Always Allow" survives rebuilds.
- Secret-store access with a timeout in `lh-platform::secrets` (default 30 s): a read that waits longer fails with a clear "waiting for Keychain approval" error instead of hanging.
- `lh doctor` `signing` check on macOS: warns when `lhd` is only ad-hoc signed and the service is installed.

Out of scope: Developer ID signing and notarization of release builds (desktop packaging change), Linux (Secret Service does not bind access to binaries).

## Capabilities

### New Capabilities
- `dev-signing`: local signing identity and signing scripts for development builds, doctor check.

### Modified Capabilities
- `platform-secrets`: secret-store access times out with a specific error.

## Impact

New `scripts/`; `lh-platform::secrets` gets a timeout wrapper (blocking call on a helper thread); `lh-cli` doctor gains a check. No change to stored data.
