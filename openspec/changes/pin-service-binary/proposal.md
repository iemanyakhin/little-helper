## Why

The service runs `target/debug/lhd` directly. Any `cargo build`/`cargo test` by any agent replaces that file — sometimes with an ad-hoc build — and the next start of the service (crash restart, login, `lh service restart`) runs a new binary. On macOS every new self-signed or ad-hoc build has a new cdhash in the login keychain's partition list, so it costs one Keychain dialog per item (add-daemon-secret-writes design.md §3), and requests wait for dialogs nobody answers.

## What Changes

- `lh service install` copies `lhd` to a pinned path in the data directory (`<data>/bin/lhd`: `~/Library/Application Support/Little Helper/bin/lhd` on macOS, `~/.local/share/little-helper/bin/lhd` on Linux) and points the LaunchAgent / systemd unit at the copy. The desktop app's "Start service" does the same.
- On macOS an ad-hoc signed or unsigned source is refused unless `--allow-unsigned`; nothing is written then.
- New `lh service update [--lhd <path>] [--allow-unsigned]`: replaces the copy and restarts the service only when the build differs; prints old and new version and code hash, and on macOS warns that one Keychain approval per item follows. A service that still runs a build path is rewritten to the pinned copy.
- `lh service status` and `lh doctor` show the build the service runs (version, code hash), warn when it is not a pinned copy, and point out a newer build next to `lh` (e.g. `target/debug/lhd`) with the `lh service update` hint.
- `scripts/build-dev.sh` no longer changes what the service runs (it never restarted it, but the service ran its output); it prints the `lh service update` hint.

## Capabilities

### Modified Capabilities
- `service-autostart`: pinned service binary, `lh service update`, binary details in status and doctor.
- `dev-signing`: `build-dev.sh` hint; the doctor fix names `lh service update`.

## Impact

`lh-platform`: `paths::service_binary`, `signing::{inspect_full, parse_cdhash, BinaryInfo, describe, content_hash}`. `lh-client::service`: `Ctx::probe`, `pin`, `check_source`, `install(ctx, lhd, allow_unsigned)`, `update`. `lh-cli`: `lh service update`, `--allow-unsigned`, status/doctor binary report. Desktop: `install_service` passes `allow_unsigned = false`. `scripts/build-dev.sh`, `AGENTS.md`. No new dependencies. The user's installed service keeps running `target/debug/lhd` until they run `lh service update` (or `install`) once.
