## MODIFIED Requirements

### Requirement: Which code tasks may run
Jobs SHALL run only in projects of the `code` template, never in `local-only` projects, only when the ChatGPT plan's use terms allow agent work, and only with a way to log Codex in: Little Helper's sign-in with a ChatGPT account id, or Codex's own login (`auth: codex`). When `codex.yaml` sets no `auth` and the sign-in is missing, has no account id or gives no token, the job SHALL use Codex's own login if its `auth.json` exists, with one notice in the job's events; an explicit `auth: siwc` SHALL be refused instead. A failing turn or a missing program SHALL end the job `failed` with the error.

#### Scenario: Code tasks are refused outside code projects and without a sign-in
- **WHEN** jobs are started in a general project, an unknown project, with an empty task, with `keys.chatgpt: interactive`, in a local-only project, for a failing turn, with a missing program and without a sign-in or Codex login
- **THEN** they answer 400, 404, 400, 400 naming agent work, 400 naming local-only, a `failed` job with Codex's error, a `failed` job naming the program, and 503 naming `lh login chatgpt`

#### Scenario: A sign-in without an account id falls back to Codex's own login
- **WHEN** the sign-in's token has no account id, `codex.yaml` sets no `auth` and Codex's `auth.json` exists; then `auth: siwc` is set; then `auth` is unset and `auth.json` is gone
- **THEN** the first job runs with auth `codex`, one notice naming the missing account id, no token login and no private `CODEX_HOME`, and completes; the second and third answer 503 naming the account id and `auth: codex`

## ADDED Requirements

### Requirement: Models Codex offers
The job SHALL ask the app-server for `model/list` with hidden models. Without a requested model it SHALL send none when Codex's configured model (`config/read`) is offered. A requested or configured model that Codex does not offer, or refused before, SHALL be replaced by the list's default model with a notice.

#### Scenario: Models Codex does not offer to the account are avoided
- **WHEN** jobs run without a model with an offered configured model, without a model with a configured model Codex does not offer, and with a hidden model by name
- **THEN** they send no model, the default model with a notice naming the configured one, and the hidden model

### Requirement: One retry on a refused model
When `thread/start`, `turn/start` or the turn fails because the model is not supported, the job SHALL retry once with the list's default model not refused yet, or without the model when there is no list and a model was sent, and SHALL remember the refused model until the daemon restarts.

#### Scenario: A model the account cannot use is retried once and remembered
- **WHEN** jobs run twice with an offered model the account cannot use, then without `model/list` once with a refused requested model and once with a refused configured model
- **THEN** the first sends the refused model then the default with a retry notice and completes, the second sends only the default, the third sends the refused model then no model and completes, and the last sends no model once and fails naming the unsupported model
