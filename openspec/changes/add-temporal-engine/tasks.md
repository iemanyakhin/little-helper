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
- [x] 4.3 One live run of the full pipeline with `chatgpt/gpt-6-luna` on the model-needing subset; record accuracy in tasks.md (≥ 98% overall)
  - 2026-12-01, `lh eval temporal -m chatgpt/gpt-6-luna` (24 requests): full pipeline **617/621 = 99.4%** (rules 609/609, model subset 8/12); model alone on the 12 model cases 9/12. Misses: the model ignored the known fact as `anchor` once ("за 3 дня до дня рождения мамы" → 3 days before now), "end of business Friday" → 19:00 instead of 18:00, "в обеденный перерыв в четверг" lost the time of day; one request waited 30 s for the Keychain (first secret read by the freshly signed `lh`) and failed with `auth`.

## 5. Verification

- [x] 5.1 fmt, clippy, tests, `openspec validate --all --strict`
  - 2026-12-01: fmt clean; clippy and tests with `--exclude lh-desktop` as in CI (464 passed, 3 ignored); the desktop app was not rebuilt locally (8 GB machine; it has no exhaustive match on event types); openspec 28/28.
- [x] 5.2 Live: `lh chat` "напомни позвонить Олегу в следующий четверг после обеда" → exact date via tools; ask once about ambiguity; second time no question
  - 2026-12-01, `chatgpt/gpt-6-luna`, 4 requests (memory extraction switched off in settings.yaml for the run, then restored): first turn called `time_resolve` and asked "ближайший четверг, 3 декабря, или четверг на следующей неделе, 10 декабря?"; the answer was stored as rule fact `01a2329a-33a0-723f-8488-de86754ebb7b` (`lh memory add --kind rule … [time-rule] next-weekday=next-week`, standing in for the approved `memory_remember`); second turn, same phrase: `time_resolve` → "в четверг, 10 декабря, в 14:00" with no question.
