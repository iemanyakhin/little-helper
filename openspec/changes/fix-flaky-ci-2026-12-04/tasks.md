## 1. File index

- [x] 1.1 `lh-index` `apply`: rows after commit + reload; test `counted_files_are_searchable_during_a_sync` («Counted files are searchable during a sync»; fails without the fix: «status counts 64 files, search finds 0»)
- [x] 1.2 `scripts/e2e-smoke.sh` `wait_index_ready` on `lh index status --json` (idle + count)

## 2. Calendar

- [x] 2.1 `calendar_live::run`: `poll_due` before `start_watch`; `calendar::missed_notification_caught_by_the_fallback` 20× under load

## 3. Desktop

- [x] 3.1 `MermaidDiagram`: SVG in `useLayoutEffect`; `mermaid-diagram.test.tsx` 20× under load
