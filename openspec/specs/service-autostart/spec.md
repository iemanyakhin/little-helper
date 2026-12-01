# service-autostart Specification

## Purpose
Keeps the Little Helper daemon running for the logged-in user without manual start, on macOS and Linux.

## Requirements

### Requirement: Install the service
`lh service install` SHALL register a per-user service that runs the `lhd` binary (the `lhd` next to `lh`, or `--lhd <path>`) at login, restarts it after a crash with at least 10 s between restarts, and starts it immediately. Installing again SHALL update the definition and restart the service.

#### Scenario: Install on macOS
- **WHEN** the user runs `lh service install` on macOS
- **THEN** the plist exists with `RunAtLoad` and `KeepAlive` set, `launchctl print gui/<uid>/dev.littlehelper.lhd` shows it running, and `lh status` reports the daemon

### Requirement: OS service mechanisms
On macOS the service SHALL be `~/Library/LaunchAgents/dev.littlehelper.lhd.plist` loaded with `launchctl bootstrap gui/<uid>`; on Linux `~/.config/systemd/user/little-helper.service` enabled with `systemctl --user enable --now`.

#### Scenario: Reinstall updates
- **WHEN** the service is installed and `lh service install` runs again with a different `--lhd`
- **THEN** the definition points to the new binary and the service is restarted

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

### Requirement: Status, restart and logs
`lh service status` SHALL print whether the service is installed, running (with PID) and the binary path; `lh service restart` SHALL restart it; `lh service logs [-f]` SHALL print the last 200 lines of the daemon log (and follow with `-f`). The daemon log SHALL rotate at 10 MiB keeping 3 old files.

#### Scenario: Not installed
- **WHEN** the service is not installed and the user runs `lh service status`
- **THEN** the output says "not installed" and suggests `lh service install`

#### Scenario: Log rotation
- **WHEN** the daemon log exceeds 10 MiB
- **THEN** it is renamed to `lhd.log.1`, older files shift, and at most 3 old files remain

### Requirement: Doctor service check
`lh doctor` SHALL include a `service` check: `ok` when installed and running, `warn` when not installed or not running, with the command to fix it.

#### Scenario: Doctor without service
- **WHEN** the service is not installed
- **THEN** `lh doctor --json` has a `service` check with status `warn`
