## 1. Catalog

- [x] 1.1 `lh_core::errors` (codes, aliases, `human`, `app_text`); unit tests `known_aliased_and_unknown_codes` («Known, aliased and unknown codes»), `texts_have_no_raw_codes_and_app_hints_no_commands`, `catalog_is_sorted_unique_and_aliases_point_to_entries`
- [x] 1.2 Generated `apps/desktop/ui/src/lib/catalog.gen.json`; test `ui_catalog_is_up_to_date` («Desktop copy in sync»)

## 2. App

- [x] 2.1 `lib/errors.ts` (`humanError`, `describeError`), `commandError`/`errorText` return human text; vitest `src/lib/tools.test.ts` «human error texts», `format.test.ts`, `compat.test.tsx` («Command errors»)
- [x] 2.2 `ErrorNotice`/`ErrorDetails` (Extended only) in chat turn errors; service screen raw reason in Extended details; vitest `chat-page.test.tsx` «errors are shown in human words…», «Extended mode shows the error class under details» («A failed answer in Simple and Extended mode»)

## 3. CLI and Telegram

- [x] 3.1 `lang::error_lines` in `chat::report`, turn failures, `lh ask`, clarify; unit test `errors_are_human_with_details_last`; CLI test `failed_turn_exits_1` («Failed turn in the terminal»), `chatgpt.rs` updated
- [x] 3.2 `telegram::chat::failure_text` → `errors::app_text`; bot texts without commands and logs; lhd test `model_unavailable` («Network failure in Telegram»), `telegram.rs` module-off test
