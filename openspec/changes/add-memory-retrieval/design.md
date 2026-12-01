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
