## 1. Platform and Tauri

- [x] 1.1 `lh_platform::open::file_command_for` / `open_file`; test `file_open_and_reveal_commands`
- [x] 1.2 Commands `search_query`, `index_status`, `index_add_root`, `index_remove_root`, `index_rebuild`, `search_open` (allowlist through the daemon), capability; test `search_commands_and_allowlisted_opener`

## 2. Screen

- [x] 2.1 `src/lib/search.ts` (wire types, highlight split, texts), `search-page.tsx`, `search.css`, route `#/search[/<query>]`, sidebar «Поиск», ⌘K «Поиск по документам»
- [x] 2.2 ⌘K search mode («Искать «…» в документах»)
- [x] 2.3 Extended index panel
- [x] 2.4 Fake bridge (`files`, `index` options), fixtures; Vitest `search-page.test.tsx` (sidebar entry, grouped results with locators, filters, open/reveal, nothing found, ⌘K search mode, index panel in Extended only, highlight split); existing shell tests updated for the new sidebar entry and the palette item
- [x] 2.5 WebKit e2e `e2e/search.spec.ts`: ⌘K → results, filters, Extended panel, axe in both themes

## 3. Checks

- [x] 3.1 `npm run lint`, `npm test` (190), `npm run build`, `npm run test:e2e` (37 incl. search in both themes); Rust checks; `openspec validate --all --strict`
- [x] 3.2 Preview app rebuilt from 160b3a5 (clean worktree, `cargo build -p lh-desktop`) and copied to `~/Applications/LittleHelperPreview/lh-desktop`; `scripts/build-dev.sh` run
