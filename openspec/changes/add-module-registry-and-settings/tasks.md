# Tasks

## 1. Settings core

- [x] 1.1 `Settings` shared handle; `SettingsFile` Serialize; `modules` and `nudges` sections with defaults; key check, semantic validation, merge patch, line-preserving YAML editor with verified fallback; broadcast events with key diff; restart-required keys
- [x] 1.2 Unit tests (`crates/lhd/src/settings.rs`, `settings/edit.rs`): `defaults_filled_in`, `nudge_defaults`, `unknown_key_rejected`, `invalid_value_rejected`, `invalid_quiet_hours_rejected`, `reset_to_default`, `comments_kept`, `editor_fallback_rewrites_data`, `events_for_file_edits_and_api`, editor cases

## 2. Settings API

- [x] 2.1 `GET`/`PATCH /v1/settings` (merge patch, `values`, `restart_required`), `GET /v1/settings/events` (SSE); `lh-proto` types; `lh-client` `patch_settings`, `modules`
- [x] 2.2 HTTP tests (`crates/lhd/tests/settings.rs`): `enable_a_module_over_the_api`, `unknown_key_rejected`, `invalid_value_rejected`, `invalid_quiet_hours_rejected`, `reset_to_default`, `comments_kept`, `event_after_a_change_over_the_api`, `event_after_a_file_edit`, `restart_required_key_reported`, `defaults_filled_in`; daemon-models tests unchanged and green

## 3. Module registry

- [x] 3.1 `ModuleRegistry` with the `productivity` declaration, `Active` from settings, `GET /v1/modules`; tool scopes in `Registry` (`with_in`, `specs_for`, `check_in`, `execute_in`); runner filters per model call
- [x] 3.2 Tests: `modules_listed`, `fresh_install`, `tools_hidden_when_off_then_enabled_on_the_fly`, `call_to_an_inactive_tool_fails`, `goals_off`, `disable_keeps_data` (+ unit `active_follows_flags`)

## 4. Settings by a phrase

- [x] 4.1 `settings_get`, `settings_change` (always ask, old → new description, module effects, protected prefixes); `Tool::always_ask`
- [x] 4.2 Tests (fake model): `phrase_enables_the_module_after_confirmation`, `denied_change_not_applied`, `protected_key_refused`, `thread_wide_allow_does_not_skip_confirmation`, `settings_get_reads_values`

## 5. CLI

- [x] 5.1 `lh settings get|set|reset`, `lh module list|enable|disable [--part]`
- [x] 5.2 Tests (`crates/lh-cli/tests/settings.rs`): `set_and_get`, `invalid_value_reported`, `enable_from_the_cli`, `disable_a_part`

## 6. Verification

- [x] 6.1 fmt, clippy, tests, `openspec validate --all --strict`
- [x] 6.2 Live check with the user (morning; needs the real daemon and a model). Steps:
  1. `scripts/build-dev.sh`, then `lh service restart` (the running daemon must have the new code).
  2. `lh module list` → `productivity  off`, screens/jobs `(inactive)`. `lh settings get nudges` shows the defaults.
  3. `lh chat "включи модуль продуктивности"` → the model calls `settings_change`; the approval shows `modules.productivity.enabled: false → true` and the screens/jobs. Approve with `lh approve <thread> <call> allow`. Check: `lh module list` → `on`; `settings.yaml` has `modules:\n  productivity:\n    enabled: true` and your comments are intact.
  4. `lh chat "напоминай реже"` → expect a `settings_change` proposal for `nudges.stalled_frequency` (or similar); deny it, check the file is unchanged.
  5. `lh chat "разреши шеллу сеть"` → the call must fail without an approval card (protected key).
  6. `lh module disable productivity`; `lh settings get modules` → enabled false. Optional: edit `settings.yaml` by hand and watch `curl -N -H "Authorization: Bearer $(cat ~/Library/Application\ Support/Little\ Helper/api-token)" http://127.0.0.1:38470/v1/settings/events` print `settings_changed` with source `file`.
  7. Desktop app: the default-model picker still works (settings endpoint is additive).

  Result 2026-12-02 (MacBook Pro, signed dev build, chatgpt/gpt-6-luna): steps 1–6 pass.
  3: approval `modules.productivity.enabled: false → true` with screens/jobs; after allow the module is on and `settings.yaml` gained only the `modules:` block. 4: "напоминай реже" — the model saw `stalled_frequency` already at the rarest value (`review_only`) and answered that nothing needs changing (no card); a separate phrase "в напоминаниях используй поддерживающий тон" showed `nudges.tone: neutral → supportive`, denied → tone stays `neutral`. 5: `tools.shell.network` refused without a card. 6: CLI disable → `settings_changed` source `api`; a hand edit → source `file`. Found and fixed: the approval said "Tools for the assistant: none yet" because the settings tools snapshotted the module tools before they were registered (now filled after the registry is built; asserted in `phrase_enables_the_module_after_confirmation`). Step 7 (desktop app) left for the UI branch check.

## 7. Review fixes (2026-12-01, docs/reviews/2026-12-01-night.md)

- [x] 7.1 `settings_change` checks every path of the patch: a parent key (`memory: {engine: …}`, `tools: null`) cannot reach a protected key (`protected_key_behind_a_parent_refused`)
- [x] 7.2 Module state read for each tool call of a batch (`module_turned_off_in_the_same_batch_stops_its_tools`)
- [x] 7.3 Free-form objects (`time.prefs`) merged per RFC 7396 (`free_form_object_is_merged`)
- [x] 7.4 A broken edit keeps the last good settings (`broken_edit_keeps_the_last_good_settings`)
- [x] 7.5 Settings and module routes need the token (`settings_routes_require_the_token`)

Open after archive (2026-12-02, see docs/acceptance/2026-12-02.md «Открыто после архивации»): 6.2 step 7 — default-model picker in the desktop app with the live daemon.
