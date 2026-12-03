## Why

Concept §5.8 and the Ф5 row («политики и бюджеты»): the user has a ChatGPT plan (Sign in with ChatGPT), API keys (OpenAI, Kimi, OpenRouter), possibly a Kimi Code subscription key, and a local model. Today every call uses one `default_model` (or a per-feature model), nothing stops a `local-only` project from reaching a cloud model, nothing enforces that a Kimi Code subscription key is used only in interactive turns (ADR 0006 §5), and there is no budget: `/v1/usage` shows spending but nothing acts on it.

## What Changes

- **Policy file** `<config>/policy.yaml`: `classes` (model chains for `fast`, `default`, `deep` — alias `strong` — and `private`), `tasks` (class per task kind: chat, code, brief, clarify, extract, temporal, review, goals, background; built-in defaults), `budget` (`daily_usd`, `monthly_usd`, `on_exceeded: downgrade|block`), `keys` (use terms per provider or subscription kind: `interactive`, `agent`, `any`).
- **Router** (`lhd::routing`) wrapping the daemon's model client, so every model call is routed: requested model / `auto` / `class:<c>` → candidates → privacy (project `local-only` → local only) → key terms by origin (Kimi Code subscription: interactive only; ChatGPT plan: any, per concept §5.8) → availability (provider configured, key or sign-in present) → budget (priced models skipped once a limit is reached, spend counted from the journal exactly like `/v1/usage`) → fallback to cheaper classes with a notice; `block` refuses instead.
- **Origins**: thread turns (app, CLI, Telegram) are `interactive`; code tasks are `agent` (add-codex-executor); everything else is `background` unless marked.
- **Per-project policy**: `.lh/project.yaml` `policy.privacy: local-only` is enforced; `policy.default_model` is used for turns that name no model.
- **`auto`**: without `default_model`, a policy file makes new turns use `auto`; `auto` is resolved when the turn starts, so the journal and `/v1/usage` name the real model.
- **API** `GET|PUT /v1/routing` (policy, effective task classes and key terms, spend, last 50 decisions), `POST /v1/route/explain`; feature `routing`.
- **CLI** `lh route explain <task> [--origin] [--project] [--model]`, `lh route status`.
- **Desktop**: section «Маршрутизация и бюджет» of «Расширения» (classes, budget editing, spend, recent decisions).

Out of scope: offline detection and queueing (rule 2 of §5.8; later), vision class, spend of calls outside thread turns (background calls are not journaled with usage yet), automatic task classification by a model.

## Capabilities

### New Capabilities
- `model-routing`: policy, decision rules, budgets, key terms, project policy, API.
- `cli-routing`: `lh route …`.

### Modified Capabilities
- `desktop-extensions`: routing section.

## Impact

`lh-proto::routing`, `compat::ROUTING`; `lhd::routing` (pure `decide` + `Router` + `Routed` client), `routing_api`; `ModelClient::facts` (provider, local, key present, subscription kind); `threads.rs` (turn model, interactive scope, spend invalidation); `lh-cli/src/route.rs`.
