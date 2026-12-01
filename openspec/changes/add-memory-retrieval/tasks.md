# Tasks

## 1. Search

- [x] 1.1 tantivy index with RU/EN stemming tokenizer; sync on writes; rebuild on missing/corrupt; `lh memory reindex`
- [x] 1.2 Entity neighborhood source; RRF fusion; include-history option
- [x] 1.3 Tests: Russian word forms, entity neighborhood, missing index rebuilt; ignored benchmark: search latency (100k facts)
  - Benchmark (2026-12-01, debug build, MacBook Air M3 8 GB, `cargo test -p lh-memory --test search_latency -- --ignored --nocapture`): 100 000 facts indexed in 5.6 s; 200 queries p50 38.0 ms, **p95 58.8 ms**, max 98.5 ms (before two-way near-stem matching: p95 27.5 ms).

## 2. Context and tools

- [x] 2.1 Context builder (pinned + ranked, budget, private filter by provider locality) wired into each model call
- [x] 2.2 `memory_context` journal event; event type added to threads spec on archive (still to do at archive time)
- [x] 2.3 Tool `memory_search`
- [x] 2.4 Tests: budget respected, private fact and cloud model, facts used are recorded, history lookup

## 3. Verification

- [x] 3.1 fmt, clippy, tests, `openspec validate --all --strict`
- [x] 3.2 Live: with a few facts stored, ask questions in `lh chat` that need them; check `lh thread show` lists `memory_context`
  - 2026-12-01, real store (3 current facts + 1 past), `chatgpt/gpt-6-luna`, user's lhd service rebuilt with `scripts/build-dev.sh` and restarted (`lh service restart`); index rebuilt at first start (4 facts), kept on the next restart. 2 turns, 5 model requests incl. extraction.
  - Turn 1 ("где я живу и что мне взять в кафе?") found nothing: one-way near-stem matching missed `живу` → "Живёт в Казани"; the model's `memory_search` call returned `{"facts":[]}`. Fixed (design deviation 2), unit test `word_forms_in_both_directions`.
  - Turn 2 ("где я живу и какой напиток мне предложить?"): answer "Вы живёте в Казани … [fact:01a231bf-982d-…]"; `lh thread show` lists `[memory_context: 1 fact(s): 01a231bf-982d-…]` before the answer. "напиток" did not reach "Не пьёт кофе, пьёт чай" (no lexical overlap; embeddings are out of scope).
