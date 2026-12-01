## Context

Memory store from `add-memory-facts`; ADR 0002 decided a deterministic export instead of Relate's markdown codec. `git` is available on PATH (doctor check).

## Decisions

1. Use the `git` CLI (init, add, commit, push, clone) via `tokio::process` with a fixed author `Little Helper <lh@localhost>`; avoids a libgit2/gix dependency now.
2. JSON lines produced with an ordered struct serializer (serde with explicit field order), timestamps RFC 3339 UTC, floats with fixed precision.
3. Debounce in a daemon task triggered by memory write events; also on daemon shutdown (best effort).
4. Public-remote detection: for `github.com` URLs call the public API without auth (`GET /repos/{owner}/{repo}`) — 200 means public; other hosts: no check, informational note.
5. Restore imports through the `MemoryGraph` contract (works for both engines), then triggers index rebuild.

## Risks / Trade-offs

- [Private data in git history] → private excluded by default; README in the backup explains; encryption later.
- [Large histories] → JSONL diffs stay line-based; fine for 100k facts.
