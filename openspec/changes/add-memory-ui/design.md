## Context

Desktop app (ADR 0005, `add-desktop-shell`): plain HTML/JS UI, Rust commands proxy the daemon, node tests for pure logic. Memory API from `add-memory-facts`, `memory_context` event from `add-memory-retrieval`.

## Decisions

1. New view `memory.js` (pure state/reducer functions tested with `node --test`) and `memory.html` section in the main window; commands `memory_list`, `memory_get`, `memory_update`, `memory_forget`, `memory_erase`, `memory_candidates`, `memory_accept`, `memory_reject`.
2. Pending-candidates badge polls `/v1/memory/candidates?count` every 30 s and after each finished turn event.
3. "Использованы факты" resolves ids via `memory_get` lazily on expand.
4. Erase confirmation is a modal with the fact text and a red button; no keyboard default.

## Risks / Trade-offs

- [No UI e2e automation] → reducer tests + live checklist, as in `add-desktop-shell`.
