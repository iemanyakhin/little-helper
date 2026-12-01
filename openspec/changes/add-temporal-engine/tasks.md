# Tasks

## 1. Core

- [x] 1.1 `lh-time`: types, `Now` context formatter, resolver on jiff (all kinds, granularity, floating), RRULE output with next occurrence
- [x] 1.2 Tests: context present, weekday with part of day, DST change, month end, recurrence

## 2. Parsing

- [x] 2.1 RU/EN rule parser (tokenizer, number words, clock forms, weekdays, offsets, parts of day, period ends, weekends, simple recurrences)
- [x] 2.2 Model fallback with strict structured output; ambiguity candidates; user rules from memory
- [x] 2.3 Tests: no model for simple phrases, model fallback (fake model), stored rule reused

## 3. Agent integration

- [x] 3.1 Now context in every model call (+ 3-week calendar when needed); tools `time_resolve`, `time_add`, `time_diff`, `time_calendar`
- [x] 3.2 Answer post-check with `temporal_fix` event (add the event type to the threads spec delta)
- [x] 3.3 Tests: add business-free duration, wrong weekday corrected

## 4. Evaluation

- [x] 4.1 `evals/temporal-ru-en.jsonl` ≥ 500 cases (port 74 from little-helper-skills, extend), `lh eval temporal`
- [x] 4.2 Test: pipeline accuracy (rules-only subset 100%); CI step `--rules-only`
- [ ] 4.3 One live run of the full pipeline with `chatgpt/gpt-6-luna` on the model-needing subset; record accuracy in tasks.md (≥ 98% overall)

## 5. Verification

- [ ] 5.1 fmt, clippy, tests, `openspec validate --all --strict`
- [ ] 5.2 Live: `lh chat` "напомни позвонить Олегу в следующий четверг после обеда" → exact date via tools; ask once about ambiguity; second time no question
