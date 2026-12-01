## Why

Phase 3 track A (docs/plans/phase-3.md, item A4; docs/design/ui-research.md §5): the app needs a Simple mode for everyday use and an Extended mode that adds the agent's mechanics — what ran, which model, how many tokens and how much it cost, which tools may act without asking, what external clients asked the memory, and why memory search returned what it did. The mode switch exists (`add-design-system`) but lives only in the window's local storage, and none of the Extended screens exist. The productivity screens (Today, Inbox, Actions) are also missing although the daemon already has the Inbox, clarify and task APIs.

## What Changes

- **Mode in settings**: `ui.mode` (`simple` | `extended`, default `simple`) in `settings.yaml`; the app reads it at start and writes it with a narrow `set_ui_mode` command; the local copy only avoids a flash before the daemon answers.
- **Extended-only screens** (sidebar section «Расширенный», ⌘K in both modes, rule 3 of §5): Активность (turns of all threads with status, model, tools, tokens, cost; a trace of the selected turn from its journal), Модели и расход (providers and key states, tokens and cost per model and per day), Разрешения (tool risk and approval policy, read-only; thread-wide approvals with «Отозвать»), Журнал MCP (`/v1/mcp/log`), Отладка памяти (search with fused scores, current/past, reindex).
- **Simple screens**: Сегодня (Inbox count, due and overdue actions, waiting), Входящие (items, clarify suggestion cards with accept / reject, Extended adds model, reason and the resolved date), Действия (next actions grouped by context; Extended adds a table). Lists come from `GET /v1/tasks` and `/v1/inbox*` (on main). The "what now" ranking and stalled projects of `add-tasks-lists` are not on main yet: Today picks due/overdue items in the window and says so («предварительно»).
- **Daemon**: `GET /v1/usage?days=` (tokens and cost per model and per local day, aggregated from `turn_finished` events and the turn's model; cost from `usage.prices`, USD per million tokens, `null` when unpriced), `GET /v1/activity?limit=` (recent turns summarised from the journal), `GET /v1/permissions` (tools with risk, always-ask, module scope; current thread-wide approvals), `POST /v1/threads/{id}/grants/{tool}/revoke` (journals `grant_revoked`; the tool asks again).
- **App commands** (narrow, as `set_module`): `set_ui_mode`, `usage`, `activity`, `permissions`, `revoke_grant`, `mcp_log`, `memory_search`, `memory_reindex`, `inbox_list`, `inbox_suggestions`, `inbox_clarify`, `inbox_accept`, `inbox_reject`, `tasks_list`, `tasks_now`.
- **Tests**: Rust tests for the endpoints and the journal fold; Vitest scenarios against the fake bridge (extended with the new commands); Playwright WebKit smoke of every new screen in light and dark with axe.

Out of scope: background jobs in Activity (scheduler, Telegram, backup — they have no journal yet), spending limits and alerts, routing rules, autonomy profiles and deny lists (no backend), editing tool policies, the lists API itself (`add-tasks-lists`), Goals and weekly review screens, per-answer cost in the chat.

## Capabilities

### New Capabilities
- `ui-modes`: the persisted Simple/Extended mode, the Extended-only screens and the Today/Inbox/Actions screens in the desktop app.
- `daemon-insights`: usage and cost report, activity summary, permissions view (daemon API and settings `usage.prices`).

### Modified Capabilities
- `agent-loop`: a thread-wide approval can be revoked (`grant_revoked` event).

## Impact

`lh-proto` (insight types, `EventKind::GrantRevoked`), `lhd` (`insights.rs`, `insights_api.rs`, `store/insights.rs`, settings `ui` and `usage`, `thread_grants` honours revocations), `apps/desktop/src-tauri` (commands, capability), `apps/desktop/ui` (screens, fake bridge, tests, e2e). No new dependencies.
