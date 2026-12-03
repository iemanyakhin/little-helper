## 1. Router

- [x] 1.1 `lh-proto::routing`; feature `routing`
- [x] 1.2 `lhd::routing`: policy file and validation, task classes, classify, key terms, pure `decide` with fallback and notices; unit tests `routing_decisions_table` (scenario «Routing decisions (table)»), `classify_tasks`, `policy_validation_and_file`
- [x] 1.3 `Router` (project policy from the manifest, spend from `insights::usage` cached and invalidated per finished turn, recent decisions), `Routed` client wrapping every model call; `ModelClient::facts` (lh_models: local, key present, `chatgpt`/`kimi-code` subscription)
- [x] 1.4 `threads.rs`: turn model (project default, `auto`, resolution at turn start), interactive scope around model calls

## 2. API and CLI

- [x] 2.1 `routing_api.rs` (`/v1/routing`, `/v1/route/explain`); tests `budget_enforcement_after_the_daily_limit`, `project_privacy_and_default_model` (scenarios «A local-only project never reaches a cloud model», «Project default model»), `key_terms_by_origin_and_the_api` («Subscription key terms by origin», «Explain and policy API»), `no_policy_keeps_the_old_behaviour`
- [x] 2.2 `lh route explain|status`; test `route_explain_and_status`

## 3. Desktop

- [x] 3.1 Tauri commands `routing_view`, `routing_save` (explain stays in the CLI)
- [x] 3.2 «Маршрутизация и бюджет» section; Vitest «Routing section», e2e axe both themes

## 4. Checks and live check

- [x] 4.1 fmt, clippy -D warnings, `cargo test --workspace`, `openspec validate --all --strict`
- [x] 4.2 Decision for the user: ChatGPT plan default `any` (concept §5.8) vs `agent` (no scheduled jobs on the plan); Kimi Code detection by base URL `api.kimi.com/coding` — confirm the user's provider entry
  - Result (2026-12-03, user, checklist §9): ChatGPT in background jobs stays everywhere → plan default `any`.
- [x] 4.3 Live check (user, after `lh service update`): write `~/Library/Application Support/Little Helper/config/policy.yaml` (or `lh` config dir) with `classes: {fast: [ollama/qwen3.5:4b], default: [chatgpt/<model>], deep: [chatgpt/<codex model>]}` and `budget: {daily_usd: 1}` plus `usage.prices` for any API-key model; `lh route status`; `lh route explain "почини тест" --origin agent`; `lh chat` without `--model` → the turn's model in `lh thread` is the default chain's; set a project `policy.privacy: local-only` and check `lh route explain chat --project <p>` names the local model
  - Result (2026-12-03, user, checklist §6): `lh route explain "утренняя сводка"` gives a clear reason; Extended → «Расширения» shows routing with the budget.

Open after archive (2026-12-03, see docs/acceptance/checklist-2026-12-03.md «Открыто после архивации»): 4.2 Kimi Code detection by base URL `api.kimi.com/coding` not confirmed; 4.3 `policy.privacy: local-only` → local model (local models live on the Pro).
