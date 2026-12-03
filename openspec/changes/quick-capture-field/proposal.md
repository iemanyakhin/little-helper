## Why

UX research H19 (backlog P1-4, prototype `inbox.html`): a thought can be captured only from the chat (`/capture`) or Telegram; the Inbox itself has no field, and ⌘K offers nothing when the search finds nothing.

## What Changes

- The Inbox screen gets a field «Записать мысль…» at the top: Enter stores the text as is (`inbox_capture`, no model), the list reloads, and a toast «Записано во «Входящие»» offers «Открыть» and «Отменить» (10 s; deletes the fresh item).
- ⌘K offers «Записать: «<текст>»» for any query of two or more characters, next to the document search; it captures the same way.
- New app command `inbox_delete` (`DELETE /v1/inbox/{id}`); toasts can carry two actions.

## Capabilities

### Modified Capabilities
- `desktop-shell`: capture field and ⌘K capture.

## Impact

`apps/desktop/ui/src/lib/capture.ts`, `pages/inbox-page.tsx`, `app/palette.tsx`, `components/ui/toast.tsx`, `apps/desktop/src-tauri` (`inbox_delete`).
