## Why

UX research H5, H6, H24 and cognitive walk 5 (`docs/design/ux-research-2026-12.md`, backlog P0-4 and P0-7): ⌘K searches only commands and offers a document search; typing «Иван» lists «Скрыть или показать боковую панель» (a subsequence match) and never the person «Иван Петров», nor facts, conversations or tasks. axe reported a critical `aria-valid-attr-value` on the open palette (cmdk + Radix ids).

## What Changes

- Daemon: `GET /v1/search/all?q=&limit=` (feature `search_all`) aggregates people (names and aliases, with the people resolver's «part of a name» matching from fix-acceptance-2026-12-03), current memory facts, conversation titles, open tasks, active outcomes and goals (productivity module on), workspace projects, and indexed documents (the file index's own search). Everything except documents matches by word starts only (`lh_memory::people::text_match`: whole word, case form or prefix of two letters or more; one-letter words only whole); groups in a fixed order with `total`, best first.
- App command `search_all`.
- ⌘K: one keyboard-first search. Typing shows the found people, facts, conversations, tasks, outcomes, goals, projects and documents (grouped, at most five each, «ещё N»), then commands matched by word starts (either keyboard layout), then «Искать «…» в документах». A query in the wrong layout that finds nothing is retried in the other layout («Раскладка: ищу «иван»»). Choosing a result opens it. An older service without `search_all` keeps commands and the document search.
- The palette is a plain ARIA combobox and listbox inside the dialog: `aria-controls` names the always-rendered listbox and `aria-activedescendant` an option rendered in the same pass; a WebKit e2e runs axe on every screen in both modes and on the open palette.

## Capabilities

### New Capabilities
- `unified-search`

## Impact

`lh-memory` (`people::text_match`), `lh-proto` (`search`, `compat::SEARCH_ALL`), `lhd` (`search_all`), desktop Tauri (`search_all` command and capability), desktop UI (`app/palette.tsx`, `lib/fuzzy.ts` `wordStartScore`/`commandScore`, `lib/search.ts` types, fake bridge, `e2e/a11y.spec.ts`).
