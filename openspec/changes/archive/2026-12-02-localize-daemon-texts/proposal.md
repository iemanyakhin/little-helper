## Why

The desktop UI is Russian, but many texts the daemon and the CLI write for people are English: approval cards («Change settings», «Turns on: …», «Add to Inbox», «Add task», «Complete task», «Process Inbox item», goal check-ins), clarifying questions from `lh-time` («Morning or evening?»), module, part, screen and job titles in the module registry («Productivity and goals»), error hints (module off, no model), some Telegram replies and the CLI output read every day. A person sees a mix of languages on one screen.

## What Changes

- **Setting `ui.language: ru | en`** (default `ru`) in `settings.yaml`, in the schema so `PATCH /v1/settings`, `lh settings set ui.language en` and the settings UI can change it; read at every use (no restart).
- **Message catalog** in `lh-core::i18n`: `Lang` (moved from `lh-time`, which re-exports it), `(key, ru, en)` entries with `{name}` placeholders, `t`/`tf` and a `tr!` macro. No new dependencies.
- **Daemon texts** from the catalog in `ui.language`: approval descriptions of `settings_change`, `inbox_add`, `inbox_process`, `task_add`, `task_update`, `goal_checkin`, `goal_reflect`, `memory_remember`, `memory_forget` (the language travels in `ToolCtx`); module registry titles and descriptions (`GET /v1/modules`, the `settings_change` card); the module name and enabling phrase in the off-module prompt line; `lh-time` ambiguity questions (stored as catalog keys, rendered in the requested language); the plain morning brief (and the language the model is asked to write in); Telegram bot replies and status errors; the chat «no model» error.
- **Error hints**: a response layer rewrites the message of `module_disabled` and `no_model` errors in `ui.language`; the code and all other errors stay as they are.
- **CLI**: `lh capture`, `lh inbox list|show|rm`, `lh actions|projects|waiting|someday|done`, `lh brief`, `lh module`, `lh settings set` (restart notice), `lh telegram`, `lh goals` print their human messages in the language from the daemon's settings (`LH_LANG=ru|en` overrides); `--json` output is unchanged.
- Machine-readable things stay English: ids, error codes, JSON keys, list ids, log lines, tool results and tool descriptions for the model.

Out of scope: the desktop UI strings (already Russian), reasons in the «what now» ranking (shared with the agent), `lh inbox clarify` card labels, `lh goals show` details in English (already Russian), plural forms beyond the helper.

## Capabilities

### New Capabilities
- `localization`: UI language setting, message catalog, localized approvals, questions, module texts, error hints, bot replies, brief text, CLI output.

### Modified Capabilities
None in `openspec/specs` (the affected behaviors live in open changes; their English example texts are now the `en` variants).

## Impact

`lh-core`: `i18n` module and catalog (+`serde`). `lh-time`: `Lang` re-exported from `lh-core`; `Resolution::Ambiguous.question_key` and `Resolution::question(lang)`. `lhd`: `settings.ui.language`, `Settings::lang`, `ToolCtx.lang`, `hints.rs` layer, edits in tools, modules, clarify, goals, brief, telegram, threads. `lh-cli`: `lang.rs`, edits in capture, tasks, brief, settings, telegram, goals. Tests asserting English strings now assert Russian (default) and English is covered by dedicated tests.
