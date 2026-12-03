## Why

UX research H7/T3 (`docs/design/ux-research-2026-12.md`, backlog P0-5): approval cards and activity lines show raw tool ids for `reminder_add`, `interaction_add`, `project_create`, `goal_checkin`, `goal_reflect` and others (the app's `toolDoing` table covered only some tools), and Telegram always asks «Разрешить «{tool}»?» with the internal id.

## What Changes

- A catalog of display names in `lh-core` (`tool_names.rs`): for every built-in tool id a Russian and English name (past tense for tools that only read, imperative for tools that change something) and a one-line description. MCP tools `mcp__<server>__<tool>` are named «<server> · <tool>»; an unknown id stays as it is.
- An lhd test fails when a tool registered in the production registry has no catalog entry.
- The desktop app reads the generated copy (`catalog.gen.json`, kept in sync by an lh-core test) for approval card titles, collapsed tool lines, the activity summary, the quick ask approval line, the composer tool chip and the Permissions screen (name, with the id in small monospace); the old `toolDoing` table is removed.
- Telegram approval messages use the display name in `ui.language`.

## Capabilities

### New Capabilities
- `tool-display-names`

## Impact

`lh-core` (`tool_names`), `lhd` (`telegram::chat::approval_text`, test `every_registered_tool_has_a_display_name`), desktop UI (`lib/tools.ts`, `view-models.ts`, chat page, quick ask, composer, permissions page, `strings.ts`).
