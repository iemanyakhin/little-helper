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
