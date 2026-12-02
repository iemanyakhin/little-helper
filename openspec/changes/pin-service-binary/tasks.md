# Tasks

## 1. Platform

- [x] 1.1 `paths::service_binary` (`<data>/bin/lhd`) — test `pinned_binary_location`
- [x] 1.2 `signing::{inspect_full, parse_cdhash, content_hash, describe, BinaryInfo}` — tests `parses_codesign_output`, `content_hash_identifies_bytes`, `inspects_a_real_binary` (macOS)

## 2. Service

- [x] 2.1 `lh-client::service`: `Ctx::probe`, `check_source`, `pin` (copy + rename, skip same bytes), `install(ctx, lhd, allow_unsigned)`, `update`
- [x] 2.2 `lh service install --allow-unsigned`, new `lh service update [--lhd] [--allow-unsigned]` with old/new version + code hash and the macOS Keychain note
- [x] 2.3 `lh service status` and `lh doctor`: build, unpinned warning, newer build with the `lh service update` hint
- [x] 2.4 Desktop `install_service` pins too (`allow_unsigned = false`)
- [x] 2.5 Tests (`crates/lh-cli/src/service.rs`, `doctor.rs`): `install_pins_a_copy`, `reinstall_updates`, `adhoc_build_refused_on_macos`, `update_replaces_the_copy_only_on_request`, `update_migrates_an_unpinned_service`, `status_shows_a_newer_build`, `doctor_shows_the_service_binary`; plist/unit generation for the pinned path in `install_on_macos` and `lh-platform` autostart tests; desktop `daemon_down_then_installed`

## 3. Scripts and docs

- [x] 3.1 `scripts/build-dev.sh` prints the `lh service update` hint and does not touch the service
- [x] 3.2 `AGENTS.md`: the service runs a pinned copy; agents never run `lh service install|update` against the real service

## 4. Checks

- [x] 4.1 rustfmt and `cargo clippy --all-targets --no-deps -D warnings` on `lh-platform`, `lh-client`, `lh-cli`, `lh-desktop`; tests of `lh-platform`, `lh-client`, `lh-cli` service/doctor and `lh-desktop --test commands` pass; `openspec validate --all --strict` passes. Workspace-wide fmt/clippy/test were red on 2026-12-02 only from another change in flight (i18n of `lhd`/`lh-cli`: Russian output in telegram/goals/tasks/capture/settings/brief CLI tests, clippy in `lhd/src/telegram_api.rs`) — re-run when it lands
- [ ] 4.2 Live check (with the user, not by an agent: real LaunchAgent and Keychain):
  1. `scripts/build-dev.sh`; `codesign -dv target/debug/lhd` shows `Identifier=dev.littlehelper.lhd`.
  2. `target/debug/lh service status` before the switch: `warning: the service runs a build path, not a pinned copy`.
  3. `target/debug/lh service update` → prints old/new `lhd 0.0.1, cdhash:…`, the Keychain note, `service restarted`, `lhd … is up`. Approve each Keychain dialog for `lhd` once («Always Allow»).
  4. `lh service status` → `binary: ~/Library/Application Support/Little Helper/bin/lhd`, no warning; `plutil -p ~/Library/LaunchAgents/dev.littlehelper.lhd.plist` shows the same path.
  5. `cargo build -p lhd` (ad-hoc), then `lh service restart` → no Keychain dialog (the pinned copy did not change); `lh service status` / `lh doctor` show the newer build with the `lh service update` hint.
  6. `lh service update` with that ad-hoc build → refused, mentions `scripts/build-dev.sh` and `--allow-unsigned`; the copy is unchanged.
  7. `lh service update` right after a successful update → "already this build; not replaced", no restart.

Open after archive (2026-12-02, see docs/acceptance/2026-12-02.md «Открыто после архивации»): 4.2 all steps (switch the service to the pinned copy, Keychain «Always Allow», repeated update, ad-hoc build refused).
