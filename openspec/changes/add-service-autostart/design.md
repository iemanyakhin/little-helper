## Context

`lhd` handles SIGTERM gracefully (installed before binding). Paths come from `lh-platform::paths`. ADR 0005: the desktop app is a thin client and later ships `lhd` inside the `.app`; this change covers the CLI-installed binary.

## Decisions

1. `lh-platform::autostart` with `Os`-parameterized pure generators (`launchd_plist(cfg) -> String`, `systemd_unit(cfg) -> String`) and a `ServiceManager` trait whose real implementations shell out to `launchctl` / `systemctl --user`; tests use a fake manager recording commands.
2. Label `dev.littlehelper.lhd` (reverse-DNS, no owned domain implied; can change before release).
3. launchd: `bootstrap gui/$UID <plist>` / `bootout gui/$UID/<label>` / `kickstart -k` for restart; `KeepAlive {SuccessfulExit=false}` + `ThrottleInterval 10`.
4. Logs: `lhd --log-file <logs dir>/lhd.log` with simple size-based rotation in the daemon (tracing-appender rolls by time only, so a small custom writer). Logs dir: macOS `~/Library/Logs/Little Helper`, Linux `$XDG_STATE_HOME/little-helper` (`~/.local/state/little-helper`) — added to `lh-platform::paths`.
5. Live test only on macOS dev machine (install → status → restart → uninstall); Linux path covered by unit tests of generated text and fake manager; real systemd check deferred (no Linux desktop available).

## Risks / Trade-offs

- [Two daemons: one from service, one started by hand] → bind failure on port with a clear message (existing behavior); `lh service status` mentions it.
