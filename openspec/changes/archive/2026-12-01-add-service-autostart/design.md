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

## Deviations (implementation, 2026-12-01)

- **`LH_HOME`**: with `LH_HOME` set, the definition goes to `$LH_HOME/service` and logs to `$LH_HOME/logs` (`paths::service_dir`, `Paths::logs`), and the definition passes `LH_HOME` to `lhd`. Reason: tests and portable installs must never touch `~/Library/LaunchAgents` / `~/.config/systemd/user`. Such a definition is loaded now but not at the next login (launchd/systemd only scan their own directories), and it uses the same label/unit name as a real install. To keep an `LH_HOME` run from stopping the real service, `uninstall`, `status` and `lh doctor` do not call `launchctl`/`systemctl` at all when no definition file exists in the service directory.
- **Fake at the command level**: `Launchd`/`Systemd` implement `ServiceManager` over a `Runner` trait; tests use `autostart::fake::FakeRunner`, which simulates `launchctl`/`systemctl --user` for one service and records every command. This checks the exact command lines (decision 1 asked for a fake manager recording commands; this records them one level lower, so the real managers' code is covered too).
- **Reinstall** is unload + load (`bootout` + `bootstrap`; `disable --now` + `daemon-reload` + `enable --now`) rather than `kickstart -k`, so launchd/systemd re-read the changed definition. `bootout` returns before the job is gone, so `unload` polls `launchctl print` (≤ 10 s) and `bootstrap` is retried up to 5 times (launchd answers "Input/output error" right after a bootout). `restart` uses `kickstart -k` / `systemctl --user restart` (or loads the definition if it is installed but not loaded).
- **stderr on macOS**: the plist sets `StandardErrorPath` to `<logs>/lhd.stderr.log` so panics and start-up errors (before logging starts) are not lost; it is not rotated (only written on crashes, which launchd throttles to one per 10 s). Start-up errors are also written to `lhd.log` via tracing. systemd sends stderr to the journal.
- **Install waits for the daemon**: `lh service install` and `lh service restart` wait up to 15 s for `/v1/health` and exit 1 with a pointer to `lh service logs` if it does not answer.
- **"Install on macOS" scenario**: the automated test (`service::tests::install_on_macos`) checks the plist, the `launchctl` commands and the running state through the fake; `launchctl print` against the real launchd and `lh status` are verified by the live check (tasks 4.2), since CI must not install LaunchAgents.
- **`lh service status`** exits 0 in all non-error cases and adds a `daemon:` line (health check), or a note when a daemon not managed by the service answers on the port (risk "two daemons").
