# Tasks

## 1. Storage

- [x] 1.1 `lhd::store`: SQLite open (WAL), embedded migrations, writer on blocking pool
- [x] 1.2 Thread and event repository: create/list/get threads, append event with next seq, read after seq, turn rows
- [x] 1.3 Tests: list order, unknown thread 404 at repo level, seq monotonic per thread, events immutable via API surface

## 2. Auth and settings

- [x] 2.1 API token create/load (0600, atomic), middleware (Bearer, constant-time), Origin allow-list, health exempt
- [x] 2.2 `settings.yaml` with `default_model`, mtime polling reload
- [x] 2.3 Tests: missing token 401, health open, token file 0600, evil origin 403, setting picked up without restart

## 3. Turns

- [x] 3.1 Per-thread runner with queue; turn execution via injected model client; journal events; history assembly
- [x] 3.2 Stop with cancellation and partial assistant message; interrupted-turn recovery on start
- [x] 3.3 Tests: successful turn journal, failed turn journal, history sent, no model configured, queued follow-up, stop mid-answer, restart during a turn

## 4. API and stream

- [x] 4.1 Routes: threads CRUD subset, messages, events, stop; JSON errors
- [x] 4.2 SSE stream: committed backlog + broadcast, de-dup by seq, `id:` field, keep-alive, lag recovery
- [x] 4.3 Tests: create and list via HTTP, live deltas then commit, reconnect without gaps

## 5. CLI

- [x] 5.1 Daemon client in `lh-cli` (token discovery, `LH_API_TOKEN`), `lh chat`, `lh threads`, `lh thread show`
- [x] 5.2 Tests: new conversation, continue a thread, daemon not running exit 2, transcript output, CLI uses token transparently

## 6. Verification

- [x] 6.1 fmt, clippy `-D warnings`, `cargo test --workspace`, `openspec validate --all --strict`
- [x] 6.2 Live: run `lhd`, `lh chat -m chatgpt/gpt-6-luna "Привет"`, continue the thread, stop mid-answer, restart `lhd` and show the transcript
  - 2026-12-01, macOS (M3), real data dir, signed-in ChatGPT plan, debug build, 3 model requests:
    `lh chat -m chatgpt/gpt-6-luna "Привет"` → "Привет! Чем могу помочь?", exit 0, ~10 s, tokens in 56/out 11, thread id on stderr;
    `lh chat -t <id> … "что я написал в первом сообщении?"` → "Ты написал: «Привет».", exit 0 (history sent; in 86 tokens);
    long story + SIGINT after the first ~0.5 KB → exit 130, partial `assistant_message` + `turn_stopped` journaled;
    `lhd` stopped (SIGINT) and restarted → `lh threads` shows the thread idle, `lh thread show` prints all three exchanges with the partial answer marked and `[stopped]`.
    `api-token` created 0600 in the data dir; no token in the `lhd` logs. `lhd` stopped afterwards.
