## 1. Executor

- [x] 1.1 `lh-proto::code`; feature `code`
- [x] 1.2 `lh-platform::paths::codex_binary`; `lh-models` `ChatgptAuth::codex_tokens`, `jwt::unverified_claims` (test `unverified_claims_read_the_payload`)
- [x] 1.3 `lhd::codex`: config, checks (code template, local-only, terms, sign-in, one job per project), model through routing, app-server process and JSON-RPC peer, login, thread/turn with sandbox mapping, notifications, approvals, token refresh, stop; `Options::with_codex_auth`; `main.rs` shares the sign-in
- [x] 1.4 `codex_api.rs`; fake `tests/codex_mock/app_server.py`; tests `code_task_runs_with_approvals_and_sandbox_mapping`, `declined_command_and_read_only_sandbox`, `token_refresh_and_stop`, `refusals_and_failures`

## 2. CLI

- [x] 2.1 `lh code`; test `code_task_from_the_command_line`

## 3. Checks and live check

- [x] 3.1 fmt, clippy -D warnings, `cargo test --workspace`, `openspec validate --all --strict`
- [ ] 3.2 Live check (user, after `lh service update`, signed in with `lh login chatgpt`): `lh new --template code codex-try --in /tmp`; `lh code codex-try "создай README с описанием проекта"` → approvals in the terminal, «Готово», the file in the folder. If the login is refused or the account id is missing, set `auth: codex` in `<config>/codex.yaml` (uses the Codex app's own login) and record the result here
- [ ] 3.3 Follow-ups: desktop screen for code jobs; persist jobs across daemon restarts; offer the memory MCP server to Codex (`config.mcp_servers` in `thread/start`)
