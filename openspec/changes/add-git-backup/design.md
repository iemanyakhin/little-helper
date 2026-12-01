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

## Implementation notes and deviations

- **Storage contract gains `import`.** Restoring ids, times, sources and `SUPERSEDES` links verbatim is not possible with `add`/`supersede` (they mint new ids and take `now`). `MemoryGraph::import(&[Fact])` stores facts as given in one transaction and refuses existing ids or dangling links; both engines implement it and the shared contract suite gained `import_keeps_everything`. This is still "through the `MemoryGraph` contract" (decision 5).
- **Export lives in `lh_memory::export`**: `FactLine`/`EntityLine` structs fix the key order, lines are sorted by id, `confidence` is rounded to 4 decimals. `entities.jsonl` is `{name, facts: [ids]}` for exported facts only.
- **Private chains, not just private facts.** A fact is left out when any version in its chain is private; otherwise an older, non-private version would leak the text of a fact the user later marked private.
- **Commit message from a diff, not from events.** The summary compares the new `facts.jsonl` with `HEAD:facts.jsonl` (added = new id without `supersedes`, edited = new id with `supersedes`, forgotten = newly ended without successor, erased = chains gone from the store, plus "made private" and "flags changed"). Message: `memory: 2 added, 1 forgotten`. This is exact even across daemon restarts, where an in-memory event counter would be lost.
- **Debounce trigger:** `Memory` signals a `tokio::sync::Notify` after every successful write; the backup task (holding only a `Weak` to the backup, so dropping the daemon releases the store lock) resets the deadline on each signal. `backup.enabled` (default true) turns automatic commits off; `backup.retry_s` (default 600) sets the push retry interval. Shutdown flushes a pending commit (best effort, 10 s), as planned.
- **Repository created lazily** by the first commit (or `remote set`), with `HEAD -> main` via `symbolic-ref` (works on git < 2.28). Git runs with a fixed author, `commit.gpgsign=false`, `core.hooksPath=/dev/null`, `GIT_TERMINAL_PROMPT=0` and `ssh -o BatchMode=yes` so the daemon never waits for a prompt.
- **Remote = `origin` of the backup repository**, not a settings key: `git remote add/remove`. So a restored clone keeps the same remote with no extra state, and credentials (if any are embedded in a URL) never reach `settings.yaml`. URLs are shown and logged with user/password removed. `remote set` on a store with facts but no commit makes the first commit so there is something to push.
- **`backup now` does not wait for the push**: it commits and starts the push in the background (the CLI's request timeout is short and a push can hang on the network); the result appears in `lh backup status`.
- **Restore runs in the daemon** (`POST /v1/backup/restore`), because the daemon is the only owner of the memory store (memory-graph-store lock). It clones into a temp dir, validates `facts.jsonl` before touching anything, then imports and rebuilds the index. With `--replace` the old store is kept as a full export (private facts included) plus the old backup repository in `<data>/backup-previous-<time>/`. `settings.yaml` is restored only when the machine has none.
- **Public-remote check in the CLI** (`lh backup remote set`), base URL `LH_GITHUB_API` (tests point it at a local mock). 200 → warning + `yes` confirmation (`--yes` skips); 404 → no warning; other hosts or a failed check → an informational note.
