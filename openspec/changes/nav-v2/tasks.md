## 1. Navigation

- [x] 1.1 Sidebar v2 in `App.tsx` (six items, «Система» in Extended), `isCurrent` for pages without an item, ⌘1…⌘7
- [x] 1.2 `#/system` route and `SystemTabs` (`pages/system-page.tsx`) around the six Extended screens
- [x] 1.3 «Люди» as a Memory tab (`#/people`), `#/memory/proposed`
- [x] 1.4 Today: «Все дела →», card «Итоги недели»
- [x] 1.5 ⌘K: group «Система», «Система» command

## 2. Chat

- [x] 2.1 Header chip = `ProjectPicker chip` (workspaces with outcomes); composer picker removed
- [x] 2.2 `newChatFrom` inherits the project of the open chat (⌘N, ⌘K «Новый чат»)

## 3. Tests

- [x] 3.1 Vitest: `nav_v2_extended`, `nav_v2_simple` (App.test), `section only in Extended mode` (ui-modes), `new_chat_inherits_project`, `composer_has_no_project_picker`, `today_links` (ux-p1.test)
- [x] 3.2 Playwright: navigation snapshots in both themes with axe (`e2e/nav-v2.spec.ts`)
- [ ] 3.3 Usability check with people (P1-11)
