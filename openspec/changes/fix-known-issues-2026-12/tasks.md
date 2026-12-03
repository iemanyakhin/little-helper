## 1. Sandbox (secret names on Linux, CI)

- [x] 1.1 `name_scan_dirs` + shared-budget `files_named` (50 000 entries, warning when cut); bwrap masks names in working folder, readable, writable and exception paths; unit tests `secret_names_masked_in_every_readable_root` («Secret file names are masked in every readable folder on Linux»), `secret_names_are_denied`
- [x] 1.2 Host test `secret_names_denied_in_other_readable_roots` («Secret names denied in other readable roots»; Seatbelt locally, bwrap in Linux CI)
- [x] 1.3 `LH_REQUIRE_SANDBOX=1` makes the sandbox tests fail instead of skipping (`lh-platform/tests/sandbox.rs`, `lhd/tests/basic_tools.rs`); CI sets it on the test step

## 2. Skill scripts

- [x] 2.1 `Policy.read_exceptions` (Seatbelt allow after deny, before names; bwrap ro-bind after mask); unit test `read_exceptions_shapes`, host test `skill_scripts_readable_inside_denied_data_folder` («Installed skills are readable»)
- [x] 2.2 `shell_read`/`shell_run` pass `<data>/skills`; descriptions; test `skill_scripts_run_from_installed_skills` («Skill scripts run from the installed skills folder»); add-skills-registry 5.3 resolved by this

## 3. EventKit notifications

- [x] 3.1 `lh_platform::calendar::run_with_main_run_loop`: daemon on a worker thread, main run loop served on macOS; `lhd` `main` uses it; existing tests `sigterm_shuts_down_gracefully` («Daemon starts and stops with the main run loop»), `log_file_option_writes_log`
- [x] 3.2 `WatchStats` (count, last time, log line), `GET /v1/calendar/watch`; tests `notification_refreshes_after_the_debounce` («Watch self-test»), `watch_stats_count_notifications`, `debounce_waits_for_quiet_time_at_most_max`
- [x] 3.3 `lh calendar watch [--test] [--timeout]`; test `watch_self_test_without_eventkit` («Watch self-test without EventKit», «Test mode with the observer off»)
- [x] 3.4 User step: `lh service update`, then `lh calendar watch --test` and change an event in Calendar.app within 2 min; expect «calendar change notification received» (or the log line in `lh service logs`)
  - Result (2026-12-03, user, checklist §3): `lh calendar watch --test` + event moved in Calendar.app → change arrived within seconds.

## 4. Service update signing

- [x] 4.1 Test `plain_cargo_build_is_signed_on_update` (real Mach-O, real probe, real `codesign` with `lh`'s arguments, ad hoc)
- [x] 4.2 Doctor `signing` fix → `lh service update` (+ `scripts/dev-cert.sh`); refusal text, secret-store timeout text, `scripts/build-dev.sh`, README, AGENTS.md; tests `signing_check_states`, `ad_hoc_daemon_as_a_service`, `timeout_message_names_program_and_approval`

## 5. OCR

- [x] 5.1 `lh_office::ocr`: Vision via `osascript` JXA (PDFKit renders pages), Tesseract (+`pdftoppm`), `LH_OCR`; test `engine_choice` («Engine choice»)
- [x] 5.2 `Format::Image`, `Locator::OcrPage`, OCR of pages without text; index skips pictures; tests `ocr_reads_images_and_scanned_pdfs` («Scanned pages and images are read through OCR»; skipped without an engine), `image_format_and_no_engine_hint`

## 6. Flaky tests

- [x] 6.1 `kill_after_write` waits for its own «lhd listening» log line (60 s)
- [x] 6.2 `ad_hoc_daemon_as_a_service` re-signs its private copy ad hoc (retrying a torn copy)
