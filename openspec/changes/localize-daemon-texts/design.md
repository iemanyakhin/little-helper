## Context

The user reads Russian; the daemon and CLI were written with English texts. The UI language must be a setting, cheap to read and change, with Russian the default. No i18n crate is needed for two languages and a few hundred strings.

## Decisions

1. **Catalog in `lh-core`.** One static slice `(key, ru, en)` in `lh-core/src/i18n/catalog.rs`, looked up linearly (a few hundred entries, called a handful of times per request). Placeholders are `{name}`, filled by `tf`/`tr!`. A missing key is a bug: `debug_assert!` in tests, the key itself in release. Unit tests check unique keys, both languages present, identical placeholders, and that Russian texts are Cyrillic.
2. **`Lang` lives in `lh-core`.** `lh-time` already had `Lang { Ru, En }` for date display; it now re-exports the `lh-core` type so the setting, the catalog and the time engine share one type.
3. **Where the language comes from.** The daemon reads `ui.language` from the live settings at every use (`Settings::lang`). Tools get it through `ToolCtx.lang` (filled per call by the agent loop), so `prepare_in` builds approvals in the current language; `prepare` without a context uses the default (Russian). The module registry takes the language from the settings document it already receives (`view`) or as an argument (`describe`, `off_hints`).
4. **Model-facing text stays English.** Tool descriptions, tool results, errors returned to the model and system-prompt instructions are for the model. Only parts the user will see quoted (module title, enabling phrase) are localized inside the off-module prompt line.
5. **Clarify questions as keys.** `Resolution::Ambiguous` keeps `question_key: &'static str`; `to_json(lang)` and `question(lang)` render it. Inbox suggestions keep using the language of the captured text, as date display already did (a Russian item gets a Russian question).
6. **Error hints by a response layer.** `module_disabled` and `no_model` are produced by several services whose error types have a plain `Display` used in logs. Instead of threading the language into every error, an axum middleware (`hints::localize`) rewrites the `message` of those two codes in error bodies (≤ 64 KiB, JSON `ApiError`) using the live settings. Codes and all other errors are untouched.
7. **CLI language.** `LH_LANG` wins (tests, scripts); otherwise one `GET /v1/settings` per run (cached in a `OnceLock`); Russian if the daemon is unreachable. `lh settings set ui.language …` prints its restart notice in the new language. `--json` never changes.
8. **Brief.** `render(data, lang)` writes the plain brief in the UI language (dates: «1 декабря» / «December 1»); the phrasing prompt asks for that language.

## Risks / Trade-offs

- Mixed language in user content (titles, model output) is expected and not translated.
- The middleware buffers error bodies only (success responses and SSE streams pass through untouched).
- Existing English test expectations were rewritten to the Russian default; English is covered by dedicated tests.
