# Tasks

## 1. Storage

- [ ] 1.1 `lh-memory`: types (Fact, Entity, Candidate), `MemoryGraph` trait, SQLite implementation
- [ ] 1.2 `lh-memory-relate`: Relate implementation (`memory/user.rl`), lock detection
- [ ] 1.3 Contract test suite run against both engines (incl. history, as-of, erase, supersede); test: same behavior on both engines, store locked, kill after write

## 2. Facts

- [ ] 2.1 Daemon integration, `memory.engine` setting, API `/v1/memory/facts` (list/get/add/edit/forget/erase/pin/private)
- [ ] 2.2 Tools `memory_remember`, `memory_forget` with approval text
- [ ] 2.3 Provider `local` flag; private facts never in cloud requests (enforced where facts enter prompts: extractor now, context builder in retrieval change)
- [ ] 2.4 Tests: manual fact, edit keeps history, as of a past date, erase, erase needs confirmation, remember with approval, remember denied, private not sent to cloud

## 3. Review

- [ ] 3.1 Similarity (normalize, stem, Jaccard + trigrams); duplicate/conflict detection
- [ ] 3.2 Extraction task after finished turns (structured output), candidates table, 30-day expiry, settings `memory.extract`, `memory.extract_model`
- [ ] 3.3 Candidates API (list/accept with edit/reject)
- [ ] 3.4 Tests: candidate from a conversation, extraction disabled, duplicate dropped, proposed replacement, health detail, accept with edit

## 4. CLI and verification

- [ ] 4.1 `lh memory list|add|edit|forget|erase|pin|private|review`
- [ ] 4.2 fmt, clippy, tests (workspace + desktop), `openspec validate --all --strict`; CI time with Relate measured
- [ ] 4.3 Live: tell the assistant a few facts in `lh chat`, approve one `memory_remember`, review extracted candidates, edit one, check history
