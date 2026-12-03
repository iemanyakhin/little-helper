## Why

The acceptance notes of 2026-12-02 (`docs/acceptance/2026-12-02.md`, «Известные проблемы») and the change notes left six known issues:

1. On Linux `shell_read`/`shell_run` masked secret file names (`.env`, `*.pem`, `id_*`…) only inside the working folder, while macOS Seatbelt denies them everywhere; and the sandbox tests silently skipped when the sandbox was unusable, so CI could not prove they ran on Linux.
2. Installed skills live in `<data>/skills`, inside the data folder that the shell sandbox denies, so a skill's `scripts/` could not be run (add-skills-registry task 5.3).
3. EventKit change notifications: `lhd` ran everything on tokio threads; the main thread never served its run loop / main dispatch queue, through which Apple frameworks may deliver work. There was no way to see whether notifications arrive at all.
4. `lh service update` now signs a plain `cargo build` (keychain-single-item-vault), but `lh doctor`, README and AGENTS.md still sent the user to `scripts/build-dev.sh`; no test ran the real `codesign` arguments on a real binary.
5. Scanned PDFs and pictures gave no text (OCR was "a later change").
6. Flaky tests under load: `lhd` `kill_after_write` (a 10 s health poll, which another test's daemon on a reused port could also answer) and `lh-cli` `ad_hoc_daemon_as_a_service` (another agent signing `target/debug/lh` with the dev certificate at the same time).

## What Changes

- **platform-sandbox**: bwrap masks secret file names in the working folder, every readable root, writable paths and read exceptions (one shared scan budget of 50 000 entries, working folder first, each folder once; a warning in the log when the budget cuts the scan). New `Policy.read_exceptions`: folders inside denied paths that stay readable and executable, never writable, with secret names still denied (Seatbelt: allow after the deny, before the name deny; bwrap: read-only bind after the mask). Sandbox tests fail instead of skipping when `LH_REQUIRE_SANDBOX=1`, which CI sets on macOS and Linux.
- **shell-tool**: `shell_read` and `shell_run` get the installed skills folder as a read exception, so skill scripts run by their absolute path (what `skill_read` shows); descriptions say so.
- **calendar-read**: on macOS `lhd` runs the daemon on a worker thread and serves the main run loop on the main thread; the EventKit observer counts notifications and logs «calendar change notification received»; `GET /v1/calendar/watch` returns `{watching, notifications, last_notification}`.
- **cli-calendar**: `lh calendar watch [--test] [--timeout N]` prints that status; `--test` waits for a new notification while the user edits an event in Calendar.app (exit 0) or times out (exit 1, with the fallback explained).
- **dev-signing**: the doctor `signing` fix is `lh service update` (it signs the service's copy; once `scripts/dev-cert.sh`); `scripts/build-dev.sh`, README, AGENTS.md and the secret-store timeout message say the same.
- **office-read**: pictures (`png`, `jpg`, `jpeg`, `tif`, `tiff`, `heic`, `bmp`, `gif`, `webp`) are a new format read through OCR; PDF pages without a text layer are recognized; such blocks have the locator `OcrPage` («стр. N (OCR)», key `page N`). Engines: Apple Vision through `osascript` JXA on macOS, else Tesseract (+ `pdftoppm` for PDFs). The file index does not index pictures.
- **Tests**: `kill_after_write` waits for its own daemon's «lhd listening» log line (60 s); `ad_hoc_daemon_as_a_service` re-signs its private copy ad hoc.

## Capabilities

### Modified Capabilities
- `platform-sandbox`, `shell-tool`, `calendar-read`, `cli-calendar`, `dev-signing`, `office-read`

## Impact

`lh-platform` (`sandbox`, `calendar` main run loop, `secrets` message), `lhd` (`main`, `tools::shell`, `calendar_live`, `calendar_api`), `lh-proto` (`CalendarWatchStatus`, additive), `lh-cli` (`calendar watch`, doctor text), `lh-client` (refusal text), `lh-office` (`ocr`, `Format::Image`, `Locator::OcrPage`), `lh-index` (skips pictures), CI (`LH_REQUIRE_SANDBOX`), README, AGENTS.md, `scripts/build-dev.sh`.
