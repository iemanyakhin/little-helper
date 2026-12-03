## 1. Catalog

- [x] 1.1 `lh_core::tool_names` (`TOOLS`, `title`, `about`, MCP fallback); unit tests `titles_of_built_in_mcp_and_unknown_tools` («Built-in, MCP and unknown tools»), `catalog_is_sorted_unique_and_complete`
- [x] 1.2 lhd test `every_registered_tool_has_a_display_name` («Every registered tool has a display name»)

## 2. Surfaces

- [x] 2.1 Desktop: `lib/tools.ts` from `catalog.gen.json`; view models, chat activity, quick ask, composer chip, Permissions; `toolDoing` removed; vitest `src/lib/tools.test.ts` («Approval card and collapsed line»)
- [x] 2.2 Telegram `approval_text` uses `tool_names::title`; unit test in `telegram::chat`, lhd test `telegram_chat.rs` approval («Telegram approval»)
