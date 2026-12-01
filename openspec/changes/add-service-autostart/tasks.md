# Tasks

## 1. Platform

- [ ] 1.1 `lh-platform::paths` logs directory (macOS `~/Library/Logs/Little Helper`, Linux XDG state) with tests
- [ ] 1.2 `lh-platform::autostart`: pure plist/unit generators, `ServiceManager` trait, launchctl/systemctl implementations, fake for tests
- [ ] 1.3 Tests: Linux unit text, macOS plist keys (RunAtLoad, KeepAlive, ThrottleInterval, no secrets)

## 2. Daemon logs

- [ ] 2.1 `lhd --log-file` with size rotation (10 MiB, 3 files)
- [ ] 2.2 Test: log rotation

## 3. CLI

- [ ] 3.1 `lh service install|uninstall|status|restart|logs [-f]`, `--lhd` override, lhd discovery next to `lh`
- [ ] 3.2 `lh doctor` `service` check
- [ ] 3.3 Tests (fake manager): install on macOS (commands + file), reinstall updates, missing lhd binary, uninstall keeps data, not installed status, doctor without service

## 4. Verification

- [ ] 4.1 fmt, clippy, tests, `openspec validate --all --strict`
- [ ] 4.2 Live on macOS: `lh service install` → `lh status` → `lh chat` works → `lh service restart` → `lh service logs` → `lh service uninstall`
