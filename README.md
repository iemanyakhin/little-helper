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

## Where it is going

Local-first memory with provenance and git backup, project templates, skills (SKILL.md, MCP), an opt-in GTD and goals module, office documents (search and editing), a deterministic date/time engine for local models. Full concept and plan (in Russian): [`docs/concept.md`](docs/concept.md). Decisions: [`docs/adr/`](docs/adr/). Market research: [`docs/research/competitive-and-career.md`](docs/research/competitive-and-career.md).

## How it is built

Spec-driven with [OpenSpec](https://openspec.dev): every feature starts as a change in `openspec/changes/`, every scenario has a test. See [`AGENTS.md`](AGENTS.md) for build and contribution rules.

## License

Dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
