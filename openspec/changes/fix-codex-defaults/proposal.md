## Why

The live check of `lh code` on 2026-12-03 (`docs/acceptance/checklist-2026-12-03.md`, Codex row) found two defaults that make a first code task fail:

1. With the default `auth: siwc` the job failed «the ChatGPT sign-in carries no account id for Codex»: Little Helper's ChatGPT token has no `chatgpt_account_id` claim, so Codex cannot be logged in with it. It worked only after the user set `auth: codex` by hand.
2. Without `--model` Codex used `gpt-5.5` from `~/.codex/config.toml`, which Codex refuses for a ChatGPT account («not supported when using Codex with a ChatGPT account»). `model/list` of the same app-server (codex-cli 0.169.1) does not offer it.

## What Changes

- **codex-executor**: when `codex.yaml` sets no `auth` and Little Helper's sign-in cannot log Codex in (no sign-in, no account id, or no token) while Codex's own login (`~/.codex/auth.json`) exists, the job uses Codex's own login (`auth: codex`) with a one-line notice in its events. An explicit `auth: siwc` stays strict.
- **codex-executor**: the job asks the app-server for `model/list` (hidden models included). A requested model, or Codex's configured model (`config/read`) when none is requested, that Codex does not offer or refused before is replaced by Codex's default model from the list, with a notice; without a request and with an offered configured model, no model is sent. When a turn or `thread/start` fails because the model is not supported, the job retries once with Codex's default model (or without the model when there is no list), and the refused model is remembered until the daemon restarts.

## Capabilities

### Modified Capabilities
- `codex-executor`

## Impact

`lhd::codex` (auth fallback in `Codex::start`, `CodexTokens::account_id` optional, `model/list` + `config/read` model choice, retry loop), `lhd::Options::with_codex_user_dir`, `lh_platform::paths::codex_user_dir`; fake app-server (`model/list`, `config/read`, unsupported models). No API change.
