# model-routing Specification

## Purpose
Choosing the model for each turn and job: the routing policy file, model classes, key use terms, budgets, project privacy policy, and the routing API.

## Requirements

### Requirement: Routing policy file
`<config>/policy.yaml` SHALL hold `classes` (chains for `fast`, `default`, `deep` — alias `strong` — and `private`), `tasks` (class per task kind), `budget` (`daily_usd`, `monthly_usd` ≥ 0, `on_exceeded: downgrade|block`) and `keys` (`interactive`, `agent` or `any` per provider or subscription kind). Unknown keys, classes, terms and non-address models SHALL be refused; an invalid file SHALL be ignored with a warning.

#### Scenario: Policy validation and file
- **WHEN** policies with an unknown class, a model without a provider, an unknown key term, a negative budget, an unknown `on_exceeded` and `strong` as a task class are validated, and files are read
- **THEN** only the last is valid (`strong` means `deep`), built-in task classes apply to other kinds, a missing file is not configured and an unknown key fails

### Requirement: Routing decisions
Every model call of the daemon SHALL be routed: an explicit model, `auto` (the project's default model, else the task's class) or `class:<c>` gives candidates; each candidate SHALL pass privacy, key terms by origin, availability and budget; when none passes, the task's class and then cheaper classes SHALL be tried and the decision marked downgraded with a notice; with nothing left the call SHALL fail with the notice.

#### Scenario: Routing decisions (table)
- **WHEN** decisions are computed for interactive, agent and background calls, explicit, `auto` and `class:` requests, local-only projects, project defaults, missing keys, unknown providers, over-budget with `downgrade` and `block`, key term overrides and policies without classes
- **THEN** each table row gets its expected model, downgrade flag and rule step, and refused or downgraded decisions carry a notice

### Requirement: Key use terms
A Kimi Code subscription key SHALL be used only in interactive calls by default; the ChatGPT plan SHALL default to `any`; `keys:` SHALL override by provider id first, then by subscription kind. Thread turns SHALL be interactive, code tasks agent, other calls background unless marked.

#### Scenario: Subscription key terms by origin
- **WHEN** a provider is limited to `interactive`, a thread turn uses it, and a background brief and an agent code task are explained with it
- **THEN** the turn uses it, the brief falls back to the fast class with a `terms` step, and the code task falls back to a class that has an allowed model

### Requirement: Budgets
When a daily or monthly limit is set, the router SHALL count the cost of finished turns today and this month as `/v1/usage` does, and once a limit is reached SHALL skip models with a price (`downgrade`) or refuse them (`block`).

#### Scenario: Budget enforcement after the daily limit
- **WHEN** a priced model answers a turn whose cost reaches the daily limit, another turn starts, and then `block` is set and the priced model is asked explicitly
- **THEN** the spend shows the cost and the limit reached, the second turn uses the free model with a `budget` step, and the third fails with the limit notice

### Requirement: Project routing policy
A project with `policy.privacy: local-only` SHALL reach only local models; a project's `policy.default_model` other than `auto` SHALL be used by turns that name no model.

#### Scenario: A local-only project never reaches a cloud model
- **WHEN** a thread of a local-only project asks a cloud model without a local model configured, then with `private: [local/q]`
- **THEN** the first turn fails naming local-only and no model is called, the second uses `local/q`

#### Scenario: Project default model
- **WHEN** a project sets `default_model: fake/proj` and a linked thread sends a message without a model, and the route is explained for that project
- **THEN** the turn and the explanation use `fake/proj` with a `project` step

### Requirement: Automatic model for turns
Without `default_model`, a routing policy file SHALL make new turns use `auto`, resolved when the turn starts so the journal names the real model; without both, a turn SHALL be refused as before.

#### Scenario: No policy keeps the old behaviour
- **WHEN** a message is sent without a model, default model or policy, and again after a policy with `default: [fake/a]` is written
- **THEN** the first is refused with 400 and the second runs on `fake/a`

### Requirement: Routing API
The daemon SHALL serve `GET|PUT /v1/routing` (policy, effective task classes and key terms, spend, last 50 decisions) and `POST /v1/route/explain {task, origin?, workspace?, model?}` without calling a model, and list the feature `routing`. Bad origins, empty tasks and invalid policies SHALL answer 400, unknown projects 404.

#### Scenario: Explain and policy API
- **WHEN** a free-text code task is explained, bad requests are sent, and a valid policy is saved
- **THEN** the task is classified as `code`, explanations are not added to the recent list, bad input answers 400 or 404, and the saved policy is in the file and the view
