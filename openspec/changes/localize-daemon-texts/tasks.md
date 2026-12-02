# Tasks

## 1. Catalog and setting

- [x] 1.1 `lh-core::i18n`: `Lang` (from `lh-time`, re-exported there), catalog `(key, ru, en)`, `t`/`tf`/`fill`, `tr!`, `ru_plural`; tests `catalog_keys_are_unique_and_both_languages_are_filled`, `russian_texts_are_russian`, `fill_replaces_named_placeholders`, `language_parse_detect_and_serde`, `tr_macro_formats`
- [x] 1.2 Setting `ui.language` (`UiSettings`, `Settings::lang`), in the schema for PATCH

## 2. Daemon texts

- [x] 2.1 `ToolCtx.lang`; approvals of `settings_change`, `inbox_add`, `inbox_process`, `task_add`, `task_update`, `goal_checkin`, `goal_reflect`, `memory_remember`, `memory_forget` in the UI language (`prepare_in`)
- [x] 2.2 Module registry: titles/descriptions as catalog keys; `view`, `describe`, `off_hints` take the language; test `module_texts_in_russian_and_english`
- [x] 2.3 `lh-time`: `Ambiguous.question_key`, `Resolution::question(lang)`; test `ambiguity_questions_in_both_languages`
- [x] 2.4 Error hints layer (`hints.rs`) for `module_disabled`/`no_model`; chat «no model» and «projects module off» errors from the catalog; test `error_hints_follow_the_language` (lhd/tests/lists.rs)
- [x] 2.5 Telegram replies and status errors from the catalog (`capture_reply`, `inbox_reply`, `help` take the language); `capture_reply_texts` covers ru and en
- [x] 2.6 Plain brief `render(data, lang)`, goals brief line, brief prompt language; tests in `brief.rs`/`goals.rs`
- [x] 2.7 Test `approval_texts_follow_the_language` (lhd/tests/lists.rs); existing tests that asserted English approval texts now assert the Russian default

## 3. CLI

- [x] 3.1 `lang.rs` (`LH_LANG`, else `ui.language` from the daemon, else ru); capture/inbox, actions/projects/waiting/someday/done, brief, module/settings, telegram, goals messages from the catalog; `--json` unchanged
- [x] 3.2 Tests: `cli_output_follows_the_language` (settings), `capture_text` (ru + `LH_LANG=en`), `stalled_project_marked` (ru + en); other CLI tests updated to the Russian default

## 4. Checks

- [x] 4.1 `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `openspec validate --all --strict`
- [x] 4.2 `scripts/build-dev.sh` built the binaries; the service was NOT restarted (the user is away and a new binary triggers Keychain dialogs). The service runs a pinned copy of `lhd`, so the new texts arrive when the user switches it to this build and restarts (`target/debug/lh service update`, which may ask once per Keychain item).
- [ ] 4.3 Live check (with the user, after `lh service update`): Settings → Modules shows «Продуктивность и цели»; an approval card in chat («добавь задачу …») is Russian; `lh settings set ui.language en` switches cards, `lh module list` and bot replies to English; set it back to `ru`.

Open after archive (2026-12-02, see docs/acceptance/2026-12-02.md «Открыто после архивации»): 4.3 Russian module texts and approval cards with the live service; switching `ui.language` to `en` and back.
