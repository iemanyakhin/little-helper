## Context

ADR 0002: Relate (`relate` crate 1.4.x, embedded Cypher graph), one `.rl` file per scope, parquet codec, daemon is the only owner, access via a `MemoryGraph` trait with an SQLite fallback and a shared contract test; cold build ~7 min (161 crates). Spike measurements: 100k facts load 4.6 s, RSS ~250 MB, queries < 1 ms, supersede ~1–3 ms with fsync, crash-safe. The thread journal is the L0 source; agent tools, approvals and structured output exist.

## Decisions

1. **Crates:** `lh-memory` (types, trait, SQLite impl, extraction logic) and `lh-memory-relate` (Relate impl, separate crate so the heavy dependency rebuilds rarely). `lhd` depends on both; feature `relate` on by default; CI caches `target/`.
2. **Graph model (Relate):** `(:Fact {name: ulid, text, kind, scope, valid_from, valid_to, recorded_at, source_thread, source_seq, confidence, private, pinned})`, `(:Entity {name})`, `(:Fact)-[:ABOUT]->(:Entity)`, `(:Fact)-[:SUPERSEDES]->(:Fact)`. Writes via `MERGE`; Cypher stays inside the adapter.
3. **SQLite fallback:** tables `facts`, `entities`, `fact_entities`, `supersedes` in `memory.db`; used by tests and when `memory.engine: sqlite`.
4. **Similarity without embeddings:** normalized text (lowercase, ё→е, stemming via `rust-stemmers` RU/EN, stop words) → token-set Jaccard + character trigram overlap; duplicate threshold 0.8, conflict = same entity + same kind + similarity 0.3–0.8 and extractor says "replaces". Embeddings are deferred (8 GB machine).
5. **Extraction:** a background task per finished turn; prompt with the turn's user/assistant messages and the current facts about mentioned entities; output schema `{candidates:[{text, kind, entities, private, replaces_fact_id?}]}`; queue in SQLite `memory_candidates`. Model must not be a cloud model if the turn involved private facts.
6. **Private enforcement:** providers get a `local: bool` flag (Ollama preset true); the context builder (retrieval change) and the extractor filter private facts for non-local providers; unit test inspects outgoing requests.
7. **Tools** `memory_remember` / `memory_forget` registered in `lhd::tools` with `describe_call` showing the exact text for the approval card.

## Risks / Trade-offs

- [Relate build time on 8 GB / CI] → separate crate, cache; SQLite fallback keeps development unblocked.
- [Extraction cost on paid models] → default on but uses the default model; setting to turn off; candidates only (no silent writes).
- [Heuristic dedup misses paraphrases] → acceptable for v1; embeddings later.

## Open Questions

None blocking.

## Deviations (implementation, 2026-12-01)

1. **Relate version pinned to `~1.4`** (locked at 1.4.0 for every `relate-*` crate). `relate = "1.4"` resolved to the new 1.5.0; ADR 0002 measured 1.4.0, so the change stays on it until 1.5 is re-measured.
2. **Ids are UUID v7**, not ULID: time-ordered as required, already a workspace dependency (threads use it), no new crate.
3. **Times are fixed-format RFC 3339 strings** (`YYYY-MM-DDTHH:MM:SS.ffffffZ`) on both engines instead of Cypher `datetime`: they compare like instants, behave the same in SQLite and Relate, and avoid temporal conversions in the adapter. API `as_of` accepts any RFC 3339 offset and is normalized.
4. **Filters other than validity run in shared Rust code** (`Filter::matches`: kind, text with ё=е and Unicode lowercase, entity). Engines only select by validity (current / all / as of). Reason: one behavior for the contract suite; SQLite `LOWER` is ASCII-only.
5. **Single-owner lock on both engines:** `<store>.lock` next to the store with an exclusive `flock` (std `File::try_lock`), in addition to Relate's own lock on `user.rl` (also mapped to the same "locked" error). SQLite gets the same rule and message. `memory.engine: sqlite` stores `memory/memory.db`.
6. **Candidates live in `lh.db`** (migration `0002_memory_candidates.sql`), next to the journal they point to; expiry runs on each queue read.
7. **Replacement = the extractor's `replaces_fact_id`, checked to name a current fact**, without the 0.3–0.8 similarity gate: a real replacement often shares almost no words with the old fact ("переехал в Казань" vs "Живёт в Москве"), and the user accepts every candidate anyway. Duplicates use the 0.8 threshold on max(soft token-set Jaccard, trigram Dice); negations are not stop words; stems that differ only in the ending count as one token (пью/пьёт).
8. **Known facts in the extraction prompt:** related facts first (entity mentioned by stem, or similarity ≥ 0.3), then the rest, at most 50, private ones removed for non-local models. Reason as in 7: the extractor must see the fact a new statement replaces.
9. **Sensitive keyword safety net:** besides the extractor's `private` flag, a stem list (health, finances, religion, politics, sexuality, RU/EN) marks candidates private; a candidate replacing a private fact stays private; `memory_remember` applies the same list.
10. **Extraction routing:** extraction starts only when an extraction model resolves (`memory.extract_model`, else `default_model`); a turn that ran on a local model is not sent to a cloud extraction model. The turn's own content already went to its (cloud) model, so a cloud extractor is allowed otherwise.
11. **Sources:** a fact stored by `memory_remember` points to the journal seq of its `tool_call` event (new `ToolCtx.event_seq`); candidates point to the turn's user message.
12. **Flags (`pin`, `private`) change in place** without a new version; edits through the API/CLI create a version with source `manual`, confidence 1. `forget`/edit of a non-current fact answers 409 `conflict`.
13. **API/CLI shape:** erase is `POST /v1/memory/facts/{id}/erase {"confirm": true}`; history is `GET …/{id}/history`; the CLI adds `lh memory show` and `lh memory erase --yes` (scripts); without `--yes` it asks for `yes` on stdin.
14. **Memory tools join the registry in `Daemon::open`** (they need the opened store); the in-process test model of `lhd::testing` answers extraction requests with an empty list.
