## Context

`add-design-system` added the Simple/Extended switch (local storage, `lh.mode`); `redesign-desktop-shell` built the shell, chat, memory and settings on it. docs/design/ui-research.md §5 lists what Extended adds and five Extended-only screens; the prototypes (`docs/design/prototypes`: activity, models, permissions, mcplog, memdebug, today, inbox, next) give their look. The daemon already journals every turn (`turn_started` with the model, `turn_finished` with token usage, tool calls, approvals) and has `/v1/mcp/log`, `/v1/memory/search` (fused scores), `/v1/inbox*` and `/v1/tasks`. Lists and "what now" (`add-tasks-lists`) are specified but not on main.

## Goals / Non-Goals

Goals: the mode in the daemon settings; the five Extended screens and Today/Inbox/Actions working against real endpoints; the minimal daemon endpoints the screens need, folded from the journal; every scenario tested against the fake bridge, plus WebKit smoke with axe in both themes.

Non-goals: background-job activity (no journal yet), limits and alerts, routing rules, autonomy profiles, editing tool policies, the lists API, Goals and weekly review screens.

## Decisions

1. **Mode in settings, local copy as cache.** `ui.mode` is a typed enum in `settings.yaml`; the app reads `values.ui.mode` from `get_settings` (already loaded at start) and applies it; a subscription on the mode store writes changes with `set_ui_mode` (a narrow command, like `set_module`: the webview gets no general settings write). The local store stays so the first paint has the last mode. The daemon value wins when it differs.
2. **Usage from the journal, prices in settings.** `GET /v1/usage` reads `turn_finished` events since the start of the first local day of the window and the model of the turn's `turn_started` (SQL `json_extract` on the journal; no new table, no migration). Days are local dates in `time.tz`. Prices are `usage.prices` (free-form map, validated: `<provider>/<model>` → `{input, output}` USD per million tokens); cost is `null` when unpriced — the ChatGPT plan and local models have no per-token price. Alternatives: a usage table written at turn end (duplicates the journal, needs a migration and backfill); provider price catalogs (network, stale).
3. **Activity = turn summaries; trace = the journal.** `GET /v1/activity` picks the newest N `turn_started` events and folds each turn's end, tool calls and approval requests. The trace in the UI is `get_events` filtered by `turn_id` — no new trace API.
4. **Revocation is a journal event.** Grants were already rebuilt from the journal (`thread_grants`); `grant_revoked {tool}` (no turn id) removes a grant in order, so a later `allow_thread` grants again and restarts keep the state. `POST /v1/threads/{id}/grants/{tool}/revoke` answers 404 when nothing is granted. The model history ignores the event; `lh thread show` prints it.
5. **Permissions view is read-only.** `GET /v1/permissions` lists registry tools (risk, always-ask, module scope, active now) and grants in force across threads (one SQL pass over `approval_resolved`/`grant_revoked`). The UI derives the policy: read → runs, write/external → asks, always-ask → always asks.
6. **Today without the lists API.** Today shows overdue and due-today next actions (due dates computed by the daemon; the window only compares them with the local date), waiting items and the Inbox count, and says the selection is preliminary until `GET /v1/now` exists. Actions groups `GET /v1/tasks?status=next` by first context.
7. **Screens are lazy in data, not in code.** Each screen loads on mount (`useLoad`), errors become an inline alert; no polling (the screens have a «Обновить» button where data changes often).

## Risks / Trade-offs

- Usage scans `events` by type (no index on `type`): fine for a personal journal; an index or a summary table can come later without API change.
- `json_extract` needs SQLite JSON functions (bundled SQLite ≥ 3.38 has them).
- Merging `add-tasks-lists` later: Today should switch to `/v1/now`; the preliminary note marks it.
