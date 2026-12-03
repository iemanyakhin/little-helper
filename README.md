# Little Helper

A provider-independent personal AI agent written in Rust: a local daemon (`lhd`), a CLI (`lh`) and, later, a Tauri desktop app and phone access. macOS first, Linux supported.

> **Status: early development (phase 1 of 10).** Working today: model providers and `lh ask`. Conversations in the daemon are in progress. Not ready for daily use.

## What works now

- One streaming interface over three wire protocols (OpenAI Responses, Anthropic Messages, Chat Completions) with presets for OpenAI, Anthropic, Kimi, OpenRouter and Ollama; retries, timeouts, structured (JSON-schema) output, tool calls.
- **Sign in with ChatGPT**: use your own ChatGPT plan for OpenAI models via OpenAI's official OAuth flow for open-source apps (`lh login chatgpt`).
- API keys stored in the OS secret store (`lh secret set <provider>`).
- `lh models`, `lh ask -m <provider>/<model> "…"`, `lh doctor`.

```sh
cargo build
./target/debug/lh doctor
./target/debug/lh secret set openrouter          # key prompt is hidden
./target/debug/lh ask -m openrouter/mistralai/mistral-nemo "Hello"
./target/debug/lh login chatgpt                   # opens the browser
./target/debug/lh ask -m chatgpt/<model> "Hello"
```

### Development builds on macOS

Every `cargo build` gets a new ad-hoc signature, so macOS treats it as a new program and asks again for Keychain access to the stored keys (a daemon running as a service then waits on that dialog). The service runs its own pinned copy of `lhd`, and `lh service install|update` sign that copy with a local identity, so a plain `cargo build` is enough:

```sh
scripts/dev-cert.sh            # once: creates the "Little Helper Dev" code-signing identity in your login keychain
cargo build -p lh-cli -p lhd   # or scripts/build-dev.sh, which also signs target/debug/{lh,lhd} for running them directly
target/debug/lh service update # signs the service's copy and restarts it (one Keychain approval per update)
```

After switching to signed builds, answer the next Keychain dialog for each stored item with **Always Allow** once; it then survives rebuilds. A secret-store call that waits longer than 30 s (`LH_SECRET_TIMEOUT_S`) fails with an error naming the dialog instead of hanging. `lh doctor` warns (`signing`) when the installed service runs an ad-hoc signed `lhd` and points to `lh service update`. Linux needs none of this.

## Where it is going

Local-first memory with provenance and git backup, project templates, skills (SKILL.md, MCP), an opt-in productivity and goals module (supports the Getting Things Done® practice), office documents (search and editing), a deterministic date/time engine for local models. Full concept and plan (in Russian): [`docs/concept.md`](docs/concept.md). Decisions: [`docs/adr/`](docs/adr/).

## How it is built

Spec-driven with [OpenSpec](https://openspec.dev): every feature starts as a change in `openspec/changes/`, every scenario has a test. See [`AGENTS.md`](AGENTS.md) for build and contribution rules.

## Trademarks

Getting Things Done® and GTD® are registered trademarks of the David Allen Company. WOOP® is a trademark of Gabriele Oettingen. 12 Week Year® is a trademark of Brian P. Moran, LLC. Little Helper is not affiliated with, sponsored by, or endorsed by these owners.

## License

Dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
