# Tasks

## 1. Search

- [ ] 1.1 tantivy index with RU/EN stemming tokenizer; sync on writes; rebuild on missing/corrupt; `lh memory reindex`
- [ ] 1.2 Entity neighborhood source; RRF fusion; include-history option
- [ ] 1.3 Tests: Russian word forms, entity neighborhood, missing index rebuilt; ignored benchmark: search latency (100k facts)

## 2. Context and tools

- [ ] 2.1 Context builder (pinned + ranked, budget, private filter by provider locality) wired into each model call
- [ ] 2.2 `memory_context` journal event; event type added to threads spec on archive
- [ ] 2.3 Tool `memory_search`
- [ ] 2.4 Tests: budget respected, private fact and cloud model, facts used are recorded, history lookup

## 3. Verification

- [ ] 3.1 fmt, clippy, tests, `openspec validate --all --strict`
- [ ] 3.2 Live: with a few facts stored, ask questions in `lh chat` that need them; check `lh thread show` lists `memory_context`
