## Context

`lhd` so far only answers `/v1/health`. `lh-models` provides `Client::stream(ChatRequest) -> Stream<Event>` with secrets from the OS store and ChatGPT OAuth. Concept §5.3–§5.4: the journal (L0) is the source of truth for memory and audit; clients (desktop via Tauri commands, ADR 0005; phone later) follow threads live.

## Goals / Non-Goals

**Goals:** durable append-only journal; one runner per thread with a queue; reconnectable live stream; local auth; CLI chat.

**Non-Goals:** tools, steering into a running model call, multi-user, remote access, full-text search over events (memory change).

## Decisions

1. **SQLite via `rusqlite` (bundled)** on a dedicated blocking thread pool (`tokio::task::spawn_blocking`) with one writer connection behind a mutex and WAL for concurrent reads. `sqlx` rejected: compile-time macros and async driver add build weight without benefit for an embedded single-writer DB. Migrations: numbered SQL files embedded with `include_str!`, `user_version` pragma.
2. **Schema:** `threads(id TEXT PK, title, status, created_at, updated_at)`, `events(thread_id, seq, ts, type, payload JSON, PRIMARY KEY(thread_id, seq))`, `turns(id, thread_id, status, model, started_at, finished_at)`. Timestamps as RFC 3339 UTC strings produced by `jiff`/`std::time` (not by a model).
3. **Ids:** UUID v7 (time-ordered) rendered as lowercase strings.
4. **Runner per thread:** an in-memory map `thread_id → mpsc::Sender<Command>`; a task per thread processes `Run`/`Stop` sequentially, which gives ordering and the one-active-turn rule. Stop uses a `CancellationToken` that drops the model stream.
5. **Live stream fan-out:** `tokio::sync::broadcast` per thread for live events (deltas + committed); a subscriber first reads committed events after `after` from SQLite, then switches to the broadcast, de-duplicating by seq (subscribe first, then read, then skip seq ≤ last read) — no gap, no duplicates.
6. **SSE format:** `event: <type>`, `data: <json>`, `id: <seq>` for committed events (so `Last-Event-ID` works as `after`); deltas have no id. Keep-alive comment every 15 s.
7. **Auth:** middleware on `/v1/*` except health; constant-time token compare; Origin allow-list check before routing. Token file written atomically with 0600 via `lh-platform` helper.
8. **History for the model:** user and assistant messages of the thread (partial assistant messages included as-is). No truncation yet; context-budget assembly arrives with the agent loop/memory.
9. **Settings:** `settings.yaml` parsed with the same YAML crate as `providers.yaml`; watched by polling mtime every 2 s (no extra notify dependency yet).
10. **Testability:** the daemon is constructed with injected `ModelClient` trait object, data dir and clock; tests use the `lh-models` mock server or a scripted fake client.

## Risks / Trade-offs

- [Unbounded history sent to the model] → acceptable for Ф1; the agent loop adds a context budget.
- [broadcast lag drops events for slow consumers] → on `Lagged`, the subscriber re-reads committed events from SQLite and continues; deltas may be skipped (they are ephemeral).
- [bundled SQLite build time on 8 GB] → one-time C compile, small.

## Deviations from the plan (recorded during implementation)

- **Settings reload (§9):** instead of a 2 s mtime poll, the daemon `stat`s `settings.yaml` on every read of a setting and re-parses it when mtime or size changed. Same observable behavior (edits apply without restart), picked up immediately, no background task. An invalid file is logged and treated as empty.
- **Dependencies:** `tokio-stream` is not used; the SSE body is a `futures::stream::unfold` over an `mpsc` receiver fed by a per-subscriber task. Added instead: `tokio-util` (`CancellationToken` for stop, §4) and `jiff` (timestamps). The token's randomness comes from `ring` (already in the tree).
- **History (§8):** a follow-up queued during a turn is committed before that turn's answer, so raw seq order would give `user, user, assistant`. History is therefore built per user message: each `user_message` up to the turn's own is followed by the `assistant_message` of the turn that answered it (`turn_started.user_seq` links them). Unanswered messages (stopped before start, failed) stay as consecutive user messages. Turn rows carry `user_seq` for the same reason.
- **Queue and stop:** each queued run records the thread's stop epoch; `stop` bumps the epoch, so runs queued before it are dropped while their `user_message` events stay in the journal (and in later history). After a restart, messages that were queued but not started are not resumed either; the user posts again.
- **Partial text on failure:** text already streamed is kept as a partial `assistant_message` on failure as well as on stop. A model stream that ends without `Done`/`Error` is journaled as `turn_failed` class `server`.
- **Timestamps:** RFC 3339 UTC with fixed microsecond precision (so strings sort like instants), strictly increasing within a daemon process; the clock is an injected `Fn() -> i64` (µs).
- **Append-only:** besides having no update/delete in the API, SQLite triggers reject `UPDATE`/`DELETE` on `events`.
- **Origin check** runs before routing on every route, `/v1/health` included; health is only exempt from the token.
- **Ordering of live events:** appends and their broadcast happen under one per-thread async lock, so subscribers never see seq N+1 before N (the posting handler and the runner append concurrently).
- **CLI:** `lh chat` exits 1 (with a message) when its turn is stopped by another client; 130 only after its own Ctrl-C. It prints the committed answer if it missed the deltas (subscribed late).
- Runner tasks and broadcast channels live for the daemon's lifetime once a thread is used (no eviction yet).

## Open Questions

None blocking.
