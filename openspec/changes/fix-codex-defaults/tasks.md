## 1. Auth fallback

- [x] 1.1 `CodexTokens::account_id: Option<String>`; `Codex::start` falls back to Codex's own login when `auth` is unset, the sign-in cannot log Codex in and `<codex user dir>/auth.json` exists (notice event); explicit `auth: siwc` stays strict; `paths::codex_user_dir`, `Options::with_codex_user_dir` (tests use a temp dir)
- [x] 1.2 Test `sign_in_without_account_id_falls_back_to_codex_login`

## 2. Default model

- [x] 2.1 `model/list` (all pages, `includeHidden`), `config/read` model; replace a model Codex does not offer or refused before with the list's default (notice); none sent when the configured model is offered
- [x] 2.2 Retry once on «model not supported» from `thread/start`, `turn/start` or the turn; remember the refused model
- [x] 2.3 Fake app-server: `model/list`, `config/read`, `FAKE_CODEX_UNSUPPORTED`; test `unsupported_models_are_avoided_and_retried_once`

## 3. Checks

- [x] 3.1 fmt, clippy -D warnings, `cargo test --workspace`, `openspec validate --all --strict`
- [ ] 3.2 Live check (user, after `lh service update`): remove `auth: codex` from `codex.yaml`, `lh code <code project> "добавь README"` without `--model` → notice about Codex's own login and about `gpt-5.5`, job completes
