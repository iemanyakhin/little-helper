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

## Open Questions

None blocking.
