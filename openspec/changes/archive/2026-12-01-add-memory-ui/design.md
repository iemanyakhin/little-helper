## Context

Desktop app (ADR 0005, `add-desktop-shell`): plain HTML/JS UI, Rust commands proxy the daemon, node tests for pure logic. Memory API from `add-memory-facts`, `memory_context` event from `add-memory-retrieval`.

## Decisions

1. New view `memory.js` (pure state/reducer functions tested with `node --test`) and `memory.html` section in the main window; commands `memory_list`, `memory_get`, `memory_update`, `memory_forget`, `memory_erase`, `memory_candidates`, `memory_accept`, `memory_reject`.
2. Pending-candidates badge polls `/v1/memory/candidates?count` every 30 s and after each finished turn event.
3. "Использованы факты" resolves ids via `memory_get` lazily on expand.
4. Erase confirmation is a modal with the fact text and a red button; no keyboard default.

## Risks / Trade-offs

- [No UI e2e automation] → reducer tests + live checklist, as in `add-desktop-shell`.

## Implementation notes and deviations

- **Commands (§1).** As listed, plus `create_thread` (task 1.6). `memory_update` takes `{text?, kind?, pinned?, private?}`: text/kind make a new version (`PATCH`), pinned/private change flags in place (`/pin`, `/private`), so there are no separate pin/private commands. `memory_get` returns `{fact, history}` so the History action and "Использованы факты" need one command. Ids are checked to be `[A-Za-z0-9_-]` before they go into a URL path.
- **Badge (§2).** The API has no `?count`; the badge counts the `memory_candidates` list (the queue is small and expires). Extraction runs after `turn_finished`, so besides the 30 s poll the badge is re-read 0.5 s and 4 s after a turn ends.
- **Search and kind filter** run in the window over the current list (instant while typing; the list is one person's memory). The daemon's `text`/`kind` query parameters stay available.
- **Source link** opens the thread and highlights/scrolls to the message at the source seq (the last message with seq ≤ that seq).
- **"Использованы факты" (§3)** is the union, in first-use order, of all `memory_context` events of the turn, shown under the turn's last answer. Texts are resolved through `memory_get` on first expand and cached; an erased fact shows "факт стёрт", a superseded one is marked "уже не актуален". Each text links to the fact on the Memory screen.
- **Erase modal (§4).** Both buttons are `type=button` and focus starts on "Отмена", so Enter never erases; Esc closes the dialog.
- **`memory_remember` card** shows "Запомнить факт", the text and the kind label instead of the raw details.
- **Task 1.6 (create → follow → send).** Following used to return before the SSE connection existed, and the daemon subscribed to the thread's live channel inside a spawned task, so a fast first answer could lose its deltas. Now `lhd` subscribes before it returns the stream response, `lh_client::Daemon::follow_connected` returns once the response headers arrived, and the `follow` command awaits it (an unknown thread fails at once). Both windows create the thread, follow it, then send. `quick_question` asserts a delta before the answer again; `new_thread_streams_from_the_first_delta` repeats the flow 20 times.
- **Tests.** UI scenarios are `node --test` tests (`tests/memory.test.js`, named after the scenarios) against a fake command layer with the daemon's versioning rules; the same scenarios also have command-level tests in `src-tauri/tests/commands.rs` against an in-process `lhd`. For those, the test model (`lhd::testing::EchoModel`) answers an extraction call for a turn `remember:<text>` with one candidate replacing the first known fact.
