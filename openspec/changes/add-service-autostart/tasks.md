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
- [ ] 4.2 Live on macOS: `lh service install` → `lh status` → `lh chat` works → `lh service restart` → `lh service logs` → `lh service uninstall`
