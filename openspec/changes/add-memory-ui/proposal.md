## Why

Memory must be transparent (concept principle 5, §4 "Прозрачная память"): the user sees every fact, where it came from and since when, can fix or forget it, and decides on extracted candidates — in the desktop app, not only the CLI.

## What Changes

- Desktop "Память" screen: searchable list of current facts (text, kind, source link to the thread, valid since, private/pinned badges), actions edit / forget / pin / private / erase (with confirmation), history per fact.
- Review queue in the same screen with accept (optionally edited) / reject, and a badge with the number of pending candidates in the sidebar.
- In chat: answers that used memory show a "Использованы факты (N)" line listing them; the `memory_remember` approval card shows the fact text and kind.
- CLI parity: `lh memory show <id>` with history and source.

Out of scope: graph visualization, as-of browsing UI, project scopes.

## Capabilities

### New Capabilities
- `memory-ui`: desktop memory screen, review queue, memory usage in chat.
- `cli-memory`: `lh memory show`.

### Modified Capabilities
None.

## Impact

`apps/desktop` gains a screen and commands proxying `/v1/memory/*`; node tests for the UI logic.
