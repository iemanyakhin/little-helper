## Why

UX research H9, H10 (backlog P1-5, prototype `memory.html`): each fact had seven equal buttons, including the irreversible «Стереть» next to «Забыть»; people lived on a separate screen.

## What Changes

- Memory has the tabs «Факты · Люди · Предложено запомнить» (`#/memory`, `#/people`, `#/memory/proposed`).
- A fact has one button «Исправить» and a menu «…»: Закрепить, Только для моделей на этом Mac, История, Больше не учитывать, Удалить навсегда… (with confirmation). «Больше не учитывать» confirms with a toast.
- «Запомнил: … · Отменить» after «запомни» in the chat comes from `action_done` (change undoable-actions).

## Capabilities

### Modified Capabilities
- `memory-ui`: tabs, one button with a menu.

## Impact

`apps/desktop/ui/src/pages/memory-page.tsx`, its tests.
