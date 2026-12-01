# Tasks

## 1. Storage

- [x] 1.1 `lh-memory`: types (Fact, Entity, Candidate), `MemoryGraph` trait, SQLite implementation
- [x] 1.2 `lh-memory-relate`: Relate implementation (`memory/user.rl`), lock detection
- [x] 1.3 Contract test suite run against both engines (incl. history, as-of, erase, supersede); test: same behavior on both engines, store locked, kill after write

## 2. Facts

- [x] 2.1 Daemon integration, `memory.engine` setting, API `/v1/memory/facts` (list/get/add/edit/forget/erase/pin/private)
- [x] 2.2 Tools `memory_remember`, `memory_forget` with approval text
- [x] 2.3 Provider `local` flag; private facts never in cloud requests (enforced where facts enter prompts: extractor now, context builder in retrieval change)
- [x] 2.4 Tests: manual fact, edit keeps history, as of a past date, erase, erase needs confirmation, remember with approval, remember denied, private not sent to cloud

## 3. Review

- [x] 3.1 Similarity (normalize, stem, Jaccard + trigrams); duplicate/conflict detection
- [x] 3.2 Extraction task after finished turns (structured output), candidates table, 30-day expiry, settings `memory.extract`, `memory.extract_model`
- [x] 3.3 Candidates API (list/accept with edit/reject)
- [x] 3.4 Tests: candidate from a conversation, extraction disabled, duplicate dropped, proposed replacement, health detail, accept with edit

## 4. CLI and verification

- [x] 4.1 `lh memory list|add|edit|forget|erase|pin|private|review`
- [x] 4.2 fmt, clippy, tests (workspace + desktop), `openspec validate --all --strict`; CI time with Relate measured
  - 2026-12-01 local (M3 8 GB, debug, `CARGO_BUILD_JOBS=2`): fmt, clippy `--workspace --all-targets -D warnings`, `cargo test --workspace` (incl. lh-desktop) and `openspec validate --all --strict` pass. The Relate crates (1.4.0) built in seconds here because their artifacts were already in the build cache, so the cold debug build time is not re-measured (spike: ~7 min release). **Open:** CI time with Relate needs a push (not done in this change); the box stays unticked until a CI run is measured.
- [x] 4.3 Live: tell the assistant a few facts in `lh chat`, approve one `memory_remember`, review extracted candidates, edit one, check history
  - 2026-12-01, real data dir, `chatgpt/gpt-6-luna`, 4 model requests (3 turn steps + 1 extraction). Binaries from `scripts/build-dev.sh`; the user's `lhd` service (already running from `target/debug`) was restarted with `lh service restart` to load them (a second `lhd` cannot share the port and the memory store) and left running as before. Engine `relate` opened `memory/user.rl`.
  - `lh chat "Запомни, пожалуйста, что я не пью кофе. И к слову: я недавно переехал в Казань и пишу отчёты по ГОСТ."`: the model called `memory_remember` twice; the card showed the exact text; the first (`Пользователь не пьёт кофе.`) was approved with `lh approve … allow`, the second denied — nothing stored for it. Final answer reported both outcomes.
  - Extraction queued 2 candidates (`Недавно переехал в Казань.`, `Пишет отчёты по ГОСТ.`, source = thread event 1); the coffee fact was not proposed again. `lh memory review`: the first edited to `Живёт в Казани с ноября 2026` and accepted, the second accepted.
  - `lh memory edit <coffee> "Не пьёт кофе, пьёт чай"`; `lh memory show` lists both versions with their validity periods; `lh memory list --history` shows the old one as `(valid … – …)`.
  - Seen: the model wrote the remembered fact with a subject ("Пользователь …"); the tool description now asks for no subject (not re-checked live).
  - 2026-12-01 CI with Relate (run 46654861837, commit 5e2c8ff): rust ubuntu 3 min 01 s, rust macOS 2 min 18 s (with rust-cache); desktop jobs 3–3.5 min. One flaky desktop test (`quick_question`, unrelated to memory) fixed separately.
