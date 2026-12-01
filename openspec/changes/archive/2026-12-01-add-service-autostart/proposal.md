## Why

The daemon must run whenever the user is logged in — for the desktop app (ADR 0005: `lhd` is a separate process), the phone and scheduled work — without the user starting it in a terminal. Concept §5.12: launchd on macOS, `systemd --user` on Linux.

## What Changes

- `lh service install|uninstall|status|restart|logs` manages a per-user service for `lhd`: a LaunchAgent on macOS, a `systemd --user` unit on Linux.
- The service starts at login, restarts on crash (with backoff), stops gracefully (SIGTERM, already handled), writes logs to the Little Helper log directory with rotation.
- `lh doctor` shows the service state.
- `lh-platform::autostart` hides the OS differences; unit/plist generation is pure and unit-tested on both OSes.

Out of scope: packaging the binary into the `.app` (desktop change), system-wide services, Windows.

## Capabilities

### New Capabilities
- `service-autostart`: install, remove, inspect and restart the per-user daemon service; logs.

### Modified Capabilities
None (the doctor `service` check is specified in `service-autostart`).

## Impact

`lh-platform` gains `autostart`; `lh-cli` gains `lh service`; `lhd` gains a `--log-file` option with size-based rotation. Touches the user's `~/Library/LaunchAgents` or `~/.config/systemd/user` only on explicit `lh service install`.
