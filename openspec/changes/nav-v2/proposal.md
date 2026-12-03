## Why

UX research (`docs/design/ux-research-2026-12.md` §2.2–2.3, backlog P1-1, prototypes v2 `today.html`): the sidebar had 16 items in Extended mode and mixed everyday screens with service ones. People need six places; the service screens belong under one item. The chat-organization review (3 Dec) also asked for one project picker per chat and for ⌘N to stay in the current project.

## What Changes

- Sidebar in Simple mode: Сегодня, Входящие (productivity module on), Чат, Проекты, Цели (goals part on), Память; Настройки at the bottom. Extended mode adds one item «Система».
- «Система» shows the six Extended screens as tabs (Журнал работы, Модели и расход, Разрешения, Навыки и подключения, Доступ других ассистентов, Поиск по памяти: отладка); the old routes stay and open their tab.
- «Люди» becomes a tab of «Память» (`#/people`); «Дела» are reached from Today («Все дела →») and ⌘K; the weekly review from a «Итоги недели» card on Today and ⌘K; the document search from ⌘K. ⌘1…⌘7 follow the new order.
- The chat has one project picker, the header chip; outcomes are chosen inside it. The composer's duplicate picker is removed.
- ⌘N in a chat that belongs to a project starts the new chat in that project.

## Capabilities

### Modified Capabilities
- `desktop-shell`: sidebar v2, Today links, one project picker, ⌘N in a project.
- `ui-modes`: «Система» with tabs instead of the Extended section.

## Impact

`apps/desktop/ui/src/app/{App.tsx,route.ts,commands.ts}`, `pages/{system-page,today-page,chat-page,composer,memory-page,people-page}.tsx`, Vitest and Playwright tests.
