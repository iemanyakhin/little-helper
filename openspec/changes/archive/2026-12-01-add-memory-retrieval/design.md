## Context

`add-memory-facts` provides the store (Relate/SQLite via `MemoryGraph`), fact model, privacy flag and provider `local` flag. The agent loop rebuilds history from the journal for each model call and already adds a short system prompt.

## Decisions

1. **Full text:** tantivy index in `cache/memory-index/` (rebuildable, not backed up); fields: id, text (stemmed RU+EN via a custom tokenizer chain: simple → lowercase → ё/е fold → stemmer per detected script), kind, entities, current flag.
2. **Entity match:** entity names normalized and stemmed; query tokens matched against an in-memory map name→facts (refreshed on writes).
3. **Fusion:** RRF with k=60 across the two lists; pinned facts bypass ranking.
4. **Budget:** token estimate = chars/4 for Cyrillic-heavy text adjusted (chars/3.2); exact tokenizer not needed.
5. **Prompt block:** `Memory (facts about the user; cite as [fact:<id>] when used):\n- [fact:01J…] …`; placed after the system rules, before history.
6. **Event:** `memory_context {fact_ids: [...]}` appended once per turn (first model call) and when the set changes in later steps.
7. **Benchmark:** `cargo bench`-less: an ignored test generating 100k synthetic facts, measuring p95; run manually and in CI weekly (not per push).

## Risks / Trade-offs

- [Stemming quality for mixed RU/EN] → good enough for v1; embeddings later.
- [Prompt growth] → budget default 1500 tokens, configurable.

## Deviations (implementation, 2026-12-01)

1. **Tokenizer = `similarity::stems` as one tantivy `Tokenizer`** (`lh`), not a chain of tantivy filters: the same normalization (lowercase, ё→е, punctuation, stop words, Snowball RU/EN per token script) as the duplicate heuristics of add-memory-facts, so search and dedup agree. tantivy is built with `default-features = false` (`mmap`, `lz4-compression`): its own stemmer and stop-word features are not used.
2. **Near-stem matches:** Snowball leaves different stems for forms of one verb (`живу` / `живёт` / `жил` → `жив` / `живет` / `жил`). Besides exact stems (BM25, weight 1) each query stem `q` of ≥ 3 characters also matches index terms `t` with `similarity::same_token(q, t)` — `t` starts with `q` minus its last character, or `t` is a ≥ 2-character prefix of `q` plus one character — via a tantivy `RegexQuery` (weight 0.3) on text and entities. Found necessary in the live check: the first version (one direction only) missed "Живёт в Казани" for "где я живу". It roughly doubles query time (benchmark p95 27.5 → 58.8 ms).
3. **Entity matching** uses the first stem of an entity name as the map key and requires every stem of the name to occur in the query (ending-tolerant, `similarity::same_token`); entities are also indexed as a text field so they count in full-text ranking.
4. **Index consistency:** at daemon start the index is opened and kept only if its document count equals the store's fact count (current and past); otherwise, or if it cannot be opened (missing, corrupt `meta.json`, other schema), it is rebuilt from the store. A failed index update after a successful store write triggers a full rebuild instead of failing the acknowledged write. Index location: `<cache>/memory-index/` (`lhd::Options::cache_dir`, default `cache` next to `data`). `lh memory reindex` = `POST /v1/memory/reindex` → `{facts}`.
5. **Filters in the index:** `current` and `private` are indexed u64 flags, so history and privacy are query clauses (no over-fetching); the store is still checked again before facts reach a prompt.
6. **`memory_context` only when facts are sent:** a turn with an empty memory block journals no event (no noise for users without memory and no change to existing journals); a later step of the same turn journals the new set when it differs, including an empty one after a non-empty one. The event precedes the model call it describes.
7. **Candidates for the block:** pinned facts (from the in-memory index map, no full store scan per call) then up to 100 ranked current facts; a line that does not fit the budget is skipped and shorter later lines may still fit. The query is the latest user message in the rebuilt history (a steered message counts).
8. **`memory_search` output:** `{facts: [{id, text, kind, current, valid_from, valid_to, source, score}]}`, `limit` 1–50 (default 10); `ToolCtx.model_local` tells tools whether the turn's model is local.
9. **Benchmark** is the ignored test `lh-memory/tests/search_latency.rs` over the index layer (text + entity + RRF; ids only — resolving the ≤ 20 ids from the engine adds < 1 ms each per ADR 0002). Measured in a debug build on the dev MacBook Air M3: see tasks.md 1.3.
10. **Write cost:** every fact write commits the index (durable, fsync), ~70 ms per write in a debug build on the dev Mac (measured with 50 single puts). Acceptable at human write rates; bulk loads (tests, rebuild) add all documents in one commit.
