## ADDED Requirements

### Requirement: Sign-in through the daemon
The daemon SHALL offer `POST /v1/auth/chatgpt/login`, which starts the same sign-in as `lh login chatgpt` with the daemon's secret store and opens the browser, and `GET /v1/auth/chatgpt`, which reports the accounts (without tokens) and the last attempt (`idle`, `waiting`, `done`, `failed` with the reason). Responses SHALL NOT contain tokens or a URL with `id_token_hint`. A start while an attempt waits SHALL join it. A daemon without a sign-in source SHALL answer `503 chatgpt_unavailable`.

#### Scenario: Sign-in started by the app
- **WHEN** the app starts the sign-in, starts it again, and the browser returns with the consent declined
- **THEN** the browser was opened once with the authorization URL, both answers say `waiting` with the same printable URL without `id_token_hint`, and the status ends `failed` with a reason naming the decline

#### Scenario: No sign-in source
- **WHEN** a daemon built without ChatGPT sign-in gets `POST /v1/auth/chatgpt/login`
- **THEN** it answers 503 with code `chatgpt_unavailable`
