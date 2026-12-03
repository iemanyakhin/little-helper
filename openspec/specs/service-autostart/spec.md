# service-autostart Specification

## Purpose
Keeps the Little Helper daemon running for the logged-in user without manual start, on macOS and Linux.

## Requirements

### Requirement: Install the service
`lh service install` SHALL copy the `lhd` binary (the `lhd` next to `lh`, or `--lhd <path>`) to the pinned path (see "Pinned service binary") and register a per-user service that runs the pinned copy at login, restarts it after a crash with at least 10 s between restarts, and starts it immediately. Installing again SHALL replace the copy, update the definition and restart the service.

#### Scenario: Install on macOS
- **WHEN** the user runs `lh service install` on macOS
- **THEN** the plist exists with `RunAtLoad` and `KeepAlive` set and runs `~/Library/Application Support/Little Helper/bin/lhd`, `launchctl print gui/<uid>/dev.littlehelper.lhd` shows it running, and `lh status` reports the daemon

### Requirement: OS service mechanisms
On macOS the service SHALL be `~/Library/LaunchAgents/dev.littlehelper.lhd.plist` loaded with `launchctl bootstrap gui/<uid>`; on Linux `~/.config/systemd/user/little-helper.service` enabled with `systemctl --user enable --now`.

#### Scenario: Reinstall updates
- **WHEN** the service is installed and `lh service install` runs again with a different `--lhd`
- **THEN** the pinned copy has the new binary's bytes, the definition still points to the pinned copy, and the service is restarted

#### Scenario: Missing lhd binary
- **WHEN** no `lhd` binary is found next to `lh` and `--lhd` is not given
- **THEN** the command fails with a message naming the searched path and nothing is written

### Requirement: Service definition contents
The generated definition SHALL pass no secrets, set `LH_LOG` level and the log file path, and set the working directory to the user's home. Generation SHALL be a pure function testable on any OS.

#### Scenario: Linux unit text
- **WHEN** the unit for `/opt/lh/lhd` is generated
- **THEN** it contains `ExecStart=/opt/lh/lhd --log-file`, `Restart=on-failure`, `RestartSec=10` and `WantedBy=default.target`

### Requirement: Remove the service
`lh service uninstall` SHALL stop the service, unregister it and delete the definition file; user data SHALL be kept.

#### Scenario: Uninstall keeps data
- **WHEN** the user uninstalls the service
- **THEN** the definition file is gone, the daemon is not running, and `lh.db` still exists

### Requirement: Status and restart
`lh service status` SHALL print whether the service is installed, running (with PID), the binary path, and the version and code hash of that binary; it SHALL warn when the binary is not the pinned copy (with the fix `lh service install`) and name a newer build next to `lh` (modified later than the running binary and with another code hash) with the hint `lh service update`. `lh service restart` SHALL restart it;

#### Scenario: Not installed
- **WHEN** the service is not installed and the user runs `lh service status`
- **THEN** the output says "not installed" and suggests `lh service install`

#### Scenario: Status shows a newer build
- **GIVEN** the service runs the pinned copy
- **WHEN** the build next to `lh` has the same bytes, and then after it is rebuilt
- **THEN** status shows the version and code hash and no newer build at first, and after the rebuild names the build path with `lh service update`

### Requirement: Service logs
`lh service logs [-f]` SHALL print the last 200 lines of the daemon log (and follow with `-f`). The daemon log SHALL rotate at 10 MiB keeping 3 old files.

#### Scenario: Log rotation
- **WHEN** the daemon log exceeds 10 MiB
- **THEN** it is renamed to `lhd.log.1`, older files shift, and at most 3 old files remain

### Requirement: Doctor service check
`lh doctor` SHALL include a `service` check: `ok` when installed and running, `warn` when not installed or not running, with the command to fix it. When running, the message SHALL include the binary path, version and code hash; the check SHALL be `warn` when the binary is not the pinned copy (fix: `lh service install`) and mention a newer build with `lh service update`.

#### Scenario: Doctor without service
- **WHEN** the service is not installed
- **THEN** `lh doctor --json` has a `service` check with status `warn`

#### Scenario: Doctor shows the service binary
- **WHEN** the service runs the pinned copy, then a newer build exists, then the service runs an unpinned path
- **THEN** the check is `ok` with the version and code hash, then `ok` naming the newer build and `lh service update`, then `warn` naming `lh service install`

### Requirement: Pinned service binary
The service SHALL run a pinned copy of `lhd` at `<data>/bin/lhd` (macOS: `~/Library/Application Support/Little Helper/bin/lhd`; Linux: `$XDG_DATA_HOME/little-helper/bin/lhd`, fallback `~/.local/share/...`; `$LH_HOME/data/bin/lhd` with `LH_HOME`), never a build output path. Only `lh service install`, `lh service update` and the desktop app's service install SHALL write it, by copying to a temporary file and renaming it over the old copy.

#### Scenario: Pinned binary location
- **WHEN** the pinned path is resolved for macOS with home `/Users/u`, for Linux with home `/home/u` (with and without `XDG_DATA_HOME=/xdg`), and with `LH_HOME=/tmp/h1`
- **THEN** it is `/Users/u/Library/Application Support/Little Helper/bin/lhd`, `/home/u/.local/share/little-helper/bin/lhd` (`/xdg/little-helper/bin/lhd`), and `/tmp/h1/data/bin/lhd`

#### Scenario: Install pins a copy
- **WHEN** the user runs `lh service install` with `lhd` built next to `lh`, and `lhd` is rebuilt afterwards
- **THEN** the definition runs `<data>/bin/lhd` with mode `0755` and the same bytes as the build at install time, and the rebuild does not change the pinned copy

### Requirement: Refuse unstable builds on macOS
On macOS installing or updating the pinned copy from a source that is ad-hoc signed, unsigned or whose signature cannot be read SHALL sign a temporary copy with the «Little Helper Dev» identity (identifier `dev.littlehelper.lhd`, hardened runtime, `lhd` entitlements; as `scripts/dev-sign.sh`) and pin that copy, leaving the source unchanged. Linux SHALL NOT check signatures.

#### Scenario: Sign ad-hoc builds on update
- **GIVEN** the service is installed and the identity exists
- **WHEN** `lh service update` runs with an ad-hoc build, then again with the same build, then with another ad-hoc build while the identity is missing
- **THEN** the first run pins a signed copy (codesign gets the identity hash, identifier, runtime and entitlements), leaves the build unchanged and restarts the service; the second replaces and restarts nothing; the third fails naming `scripts/dev-cert.sh` and `--allow-unsigned` and leaves the copy unchanged

### Requirement: Unsigned builds without a signer
On macOS, when the «Little Helper Dev» identity does not exist or signing fails, installing or updating the pinned copy from an ad-hoc signed, unsigned or unreadable source SHALL fail with a message naming `scripts/build-dev.sh`, `scripts/dev-cert.sh` and `--allow-unsigned`, and nothing SHALL be written; `--allow-unsigned` SHALL accept the source as it is.

#### Scenario: Ad-hoc build refused on macOS
- **WHEN** on macOS `lh service install` runs with an ad-hoc signed `lhd` and without `--allow-unsigned`, and no signer is available
- **THEN** it fails naming `scripts/build-dev.sh` and `--allow-unsigned`, no copy and no definition are written and the service manager is not called; with `--allow-unsigned` the install succeeds; on Linux the same binary installs without the flag

### Requirement: Update the service binary
`lh service update [--lhd <path>] [--allow-unsigned]` SHALL replace the pinned copy with the given build (default: the `lhd` next to `lh`) and restart the service only when the bytes differ; with the same bytes it SHALL say so and neither replace nor restart. It SHALL print the old and new version and code hash (`cdhash:<hex>` on macOS, `content:<hex>` elsewhere) and, on macOS when the copy changed, warn that macOS asks once per Keychain item for the new build.

#### Scenario: Update replaces the copy only on request
- **GIVEN** the service is installed from a dev-signed build
- **WHEN** the user runs `lh service update` without rebuilding, then rebuilds and runs it again, then runs it with an ad-hoc build
- **THEN** the first run replaces nothing and restarts nothing, the second replaces the copy, restarts the service and prints both code hashes, the version and the Keychain note, and the third is refused and leaves the copy unchanged

### Requirement: Update preconditions
`lh service update` SHALL fail with a hint to `lh service install` when the service is not installed, writing nothing. When the installed definition runs another path than the pinned copy, `update` SHALL rewrite the definition to the pinned copy.

#### Scenario: Update migrates an unpinned service
- **GIVEN** an installed definition runs `target/debug/lhd` directly
- **WHEN** the user runs `lh service update`
- **THEN** the definition runs `<data>/bin/lhd`
