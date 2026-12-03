## Context

All model calls in lhd go through one `Arc<dyn ModelClient>` (threads, temporal fallback, clarify, brief, goals, review, memory extraction). Usage cost is computed from the journal (`TurnFinished.usage` × `usage.prices`) for `/v1/usage`. Projects have `policy.privacy` (`normal|local-only`) and `policy.default_model` (`auto` or a model) in `.lh/project.yaml`, unused so far. `lh_models::Client` knows providers: `local`, `siwc` (ChatGPT plan), base URL, key status.

## Decisions

### 1. Route at the client, decide in a pure function

`Routed` wraps the real client: `stream(req)` asks the `Router` for a decision and calls the inner client with the chosen model, or returns a single error event with the notice. Wrapping the client (instead of changing ~8 call sites) guarantees that no caller bypasses privacy, key terms or budget. `decide(requested, inputs)` is pure, so the rules are covered by one table test; `Router` gathers the inputs.

### 2. Origin travels as a task-local

`tokio::task_local! ROUTE: RouteCtx {origin, task, workspace}`. The agent loop wraps its `stream` call in `ROUTE.sync_scope(interactive, "chat", workspace)`; code tasks will use `agent`. A call without a scope is `background` — the strictest terms — so a forgotten marking can never put a subscription key into background work.

### 3. Rules (order)

1. Requested: explicit model; `auto` → project default model if it names one, else the task class; `class:<c>`.
2. Candidates: explicit model or the class chain; a class without a chain uses `default_model` (for `private` only if local) — so users without `policy.yaml` keep today's behaviour.
3. Filters per candidate: provider known → privacy → key terms → key present → budget.
4. Fallback: an explicit model first falls back to its task's class, then cheaper classes `deep → default → fast → private`. A fallback is `downgraded` with a Russian notice. With `on_exceeded: block`, nothing replaces a model rejected by the budget.

Key terms: `keys:` by provider id, then by subscription kind, then built-in: `kimi-code` (provider whose base URL is `api.kimi.com/coding`) → `interactive`; everything else → `any`. The ChatGPT plan (`siwc`) defaults to `any` because concept §5.8 lists it as allowed for background work of local apps and the user's scheduled brief uses it today; a user who wants it limited sets `keys: {chatgpt: agent}` or `interactive`. Decision recorded for the user to confirm (acceptance).

### 4. Budget

Spend = cost of finished turns today and in the current month (local days), from the same `insights::usage` as `/v1/usage`; cached 30 s and invalidated when a turn finishes. A model is *priced* when `usage.prices` gives it a non-zero price; unpriced models (local, subscription) are free for the budget. When `daily_usd` or `monthly_usd` is reached, priced candidates are rejected (`budget` step). Background calls carry no usage in the journal yet, so they are not counted (documented limit).

### 5. Turn model and `auto`

New turn model: message → thread → project `policy.default_model` (not `auto`) → `default_model` → `auto` if `policy.yaml` exists → error as before. `auto`/`class:` are resolved at turn start (interactive), so `TurnStarted.model` is a real address and usage stays priced. The stream-time router still enforces the rules on that model (e.g. a privacy change in between).

### 6. API and recent decisions

`GET /v1/routing`: file, configured, policy, effective task classes, effective key terms, spend, last 50 decisions (newest first; explain is not recorded). `PUT /v1/routing` validates and writes `policy.yaml` (keys sorted, comment header) — used by the desktop budget form. `POST /v1/route/explain {task, origin?, workspace?, model?}`: `task` is a kind or free text classified by keywords (code words → `code`, date words → `temporal`, analysis or > 400 characters → `class:deep`, else `chat`).

## Risks

- Fallback hides a missing key behind another model: the notice says why, and `lh route status` shows the last decision.
- A wrong `policy.yaml` is ignored with a warning (the old behaviour applies) rather than breaking every call; `PUT` refuses invalid policies.
