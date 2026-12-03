## Why

Phase 4 (concept §4, §5.9.2; scenario 8 «Где мы обсуждали тариф для Альфы?» → `Тарифы.xlsx › Лист2 › C14`): the user needs to find a place in their documents without asking the agent — type words, see the files with the exact cell, slide or page, open the file or show it in Finder. `add-file-index` provides the index and the API; this change is the desktop screen.

## What Changes

- **Screen «Поиск»** (`#/search[/<query>]`, a sidebar entry after «Память», ⌘K «Поиск по документам»): a search field (live after a pause, Enter/«Найти»), type filter (Все, Таблицы, Документы, Презентации, PDF, Текст), project filter (workspace projects), results grouped by file — name, folder (`~/…`), project badges, up to three hits with the locator label (`Лист1!A4`, `слайд 2 › «Содержимое»`, `стр. 2`) and the snippet with matched words marked, «ещё N»; «Открыть» and «Показать в Finder» per file; status «Найдено в N файлах · X мс», «Ничего не нашлось…», «Индекс ещё строится…».
- **⌘K search mode**: with two or more typed characters the palette offers «Искать «…» в документах», which opens the screen with that query.
- **Extended mode**: an «Индекс» section — state (готов / индексирую N из M / выключен), files, chunks, size, watcher; folders with their source (project or added) and file counts, remove an added folder, add a folder, «Перестроить», files that failed to read.
- **Tauri commands** `search_query`, `index_status`, `index_add_root`, `index_remove_root`, `index_rebuild`, `search_open` (allowlisted opener: opens or reveals only a path the daemon confirms as an indexed file, through `lh_platform::open::open_file`; relative paths and `..` are refused before asking).
- **`lh-platform::open`**: `file_command_for(os, reveal, path)` (`open`, `open -R`; Linux `xdg-open` of the file or its folder) and `open_file`.
- Russian texts; tests: Vitest scenarios on the fake bridge, WebKit e2e in both themes with axe, a Rust test of the commands against an in-process daemon.

## Capabilities

### New Capabilities
- `desktop-search`: the Search screen, ⌘K search mode, the index panel, the allowlisted opener.

### Modified Capabilities
None.

## Impact

- `apps/desktop/ui`: `src/pages/search-page.tsx`, `src/lib/search.ts`, `src/styles/search.css`, route, sidebar, palette, commands, fake bridge, fixtures, tests, `e2e/search.spec.ts`.
- `apps/desktop/src-tauri`: `src/search_cmd.rs`, `src/core/search.rs`, command list and capability, `tests/search.rs`.
- `crates/lh-platform/src/open.rs`.
