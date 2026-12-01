# Tasks

## 1. Platform

- [x] 1.1 `lh-platform::paths` logs directory (macOS `~/Library/Logs/Little Helper`, Linux XDG state) with tests
- [x] 1.2 `lh-platform::autostart`: pure plist/unit generators, `ServiceManager` trait, launchctl/systemctl implementations, fake for tests
- [x] 1.3 Tests: Linux unit text, macOS plist keys (RunAtLoad, KeepAlive, ThrottleInterval, no secrets)

## 2. Daemon logs

- [x] 2.1 `lhd --log-file` with size rotation (10 MiB, 3 files)
- [x] 2.2 Test: log rotation

## 3. CLI

- [x] 3.1 `lh service install|uninstall|status|restart|logs [-f]`, `--lhd` override, lhd discovery next to `lh`
- [x] 3.2 `lh doctor` `service` check
- [x] 3.3 Tests (fake manager): install on macOS (commands + file), reinstall updates, missing lhd binary, uninstall keeps data, not installed status, doctor without service

## 4. Verification

- [x] 4.1 fmt, clippy, tests, `openspec validate --all --strict`
- [x] 4.2 Live on macOS: `lh service install` → `lh status` → `lh chat` works → `lh service restart` → `lh service logs` → `lh service uninstall`
  - Results (2026-12-01, MacBook Air M3, debug `target/debug/lhd`, real data dirs):
    - `install`: plist written to `~/Library/LaunchAgents/dev.littlehelper.lhd.plist`; `launchctl print gui/<uid>/dev.littlehelper.lhd` showed `state = running`, the right `program` and a pid; health answered within 1 s. `lh status`, `lh service status` and `lh doctor` (`daemon` and `service` both `ok`) reported it.
    - `lh chat -m chatgpt/gpt-6-luna` (1 request): **not verified**. The thread was created, but no answer came within 90 s. A macOS `SecurityAgent` process started right after the request, so this was most likely a Keychain access prompt for the rebuilt (re-signed ad-hoc) debug `lhd` when it read the ChatGPT tokens (inferred, not seen on screen). The user did not answer it within ~3 min. Not a service bug, but a real usability issue: every rebuilt or updated `lhd` binary prompts again. Follow-up: signed release builds, or a stable Keychain ACL, in the packaging change.
    - `restart`: `kickstart -k` → the old process shut down gracefully (log: `lhd shutting down`), the new one marked the hung turn as interrupted and listened again; health back in ~6 s.
    - `logs`: printed `lhd.log` (no ANSI codes); `lhd.stderr.log` stayed empty.
    - `uninstall`: plist removed, `launchctl print` reports not loaded, no `lhd` process left, `lh.db` kept, `lh service status` says "not installed".

  - 2026-12-01 live with the user: dev identity created, lh/lhd signed (DR `identifier "dev.littlehelper.lhd" and certificate leaf = H"7780d65f…"`), service installed, `lh chat` via the service answered; after a real recompile of lhd + re-sign + `lh service restart`, `lh chat` answered in 7 s with no Keychain prompt; `lh doctor`: service ok, signing ok. Service uninstalled afterwards.
