## Context

Concept §5.14 and ADR 0003. `time_now` already exists in `lhd::tools` (jiff). The public skill `temporal-extract-compute` (little-helper-skills) has a JSON schema, a Python resolver and 74 examples — a reference to port and extend, not a dependency.

## Decisions

1. **Crate `lh-time`** (no I/O): `Now`, `Prefs`, `TemporalExpr` (serde, mirrors the skill's schema), `resolve(expr, now, tz, prefs) -> Resolution {Exact|Range|Recurrence|Ambiguous(candidates)}`, `parse_rules(text, lang) -> Vec<(span, TemporalExpr)>`, `check_weekdays(text, locale) -> Vec<Fix>`, `calendar(range)`.
2. **Rules:** hand-written tokenizer + pattern tables for RU/EN (number words incl. "полтора/полторы", genitive months, "пол-"/"без четверти" clock forms); greedy longest match; every rule has examples in the eval set.
3. **Model fallback:** spans not covered → `lh-models` structured output with the expression schema (strict), then `resolve`. Uses the default model; never sends private facts.
4. **User rules:** stored as memory facts of kind `rule` with a machine-readable marker in text (`[time-rule] next-weekday=next-week`), read at turn start into `Prefs`.
5. **Post-check** runs on the final assistant text in the runner before journaling `assistant_message`; fixes are applied with exact string replacement; journal event `temporal_fix {original, fixed}`.
6. **Eval:** `evals/temporal-ru-en.jsonl` in the repo; runner in `lh-cli` (`lh eval temporal [--rules-only] [-m model]`); CI runs `--rules-only`.

## Risks / Trade-offs

- [Colloquial Russian coverage] → rules for the frequent 80%, model for the rest, eval to track.
- [Model cost for fallback] → only uncovered spans, short prompts.

## Implementation notes and deviations

Recorded while implementing (2026-12-01).

1. **Parser shape.** `parse_rules` lexes the text (words folded to lowercase, ё → е), matches *atoms* at each token (day word, weekday with this/next/last, clock time incl. "полдевятого"/"без четверти три"/"3pm", part of day, offset, date, named period, deadline, recurrence, duration, time/date range, zone; the longest atom wins) and joins adjacent atoms (only glue words such as "в", "на", "at", "," between them) into one `TemporalExpr`. Temporal-looking words no atom covers (month/weekday names, units after numbers, "через", "вечерком", "часиков", "после <event>", …) form *uncovered* spans. Defaults: "днём" = afternoon; "3 дня" alone is a duration ("в 3 дня" / "3 часа дня" is 15:00).
2. **What goes to the model.** When anything is uncovered, the model gets one span from the first to the last temporal word of the text, including parts the rules understood ("в пятницу вечерком", not just "вечерком"), so it can return a single complete expression. Known facts found by memory search for the span go along, never private ones.
3. **Fallback schema.** Strict structured output needs every property required and nullable with no extra properties; the fallback schema (`lh_time::fallback::schema`) is therefore flat: ranges are limited to named periods (no nested start/end), `bymonth`/`count`/`until` are not offered. The rules cover ranges.
4. **Post-check without a regex crate.** `check_weekdays` uses the parser's tokenizer instead of regular expressions (no new dependency). It runs on every complete assistant text of a turn (also texts that precede tool calls). Each correction is one `temporal_fix {turn_id, original, fixed}` event with the corrected fragment; the live text deltas were already streamed, so `lh chat` prints a "corrected a weekday" line and the committed `assistant_message` carries the fixed text.
5. **Settings.** New `time:` section in `settings.yaml`: `tz` (IANA zone; default the system zone) and `prefs` (same keys as the skill: `part_of_day`, `week_start`, `deadline_time`, `end_of_week_day`, `day_hours`, plus `working_hours`). User rules from memory are applied after it.
6. **Night = 23:00** as the spec says (the skill's default is 22:00). Results also report `granularity: part_of_day` when the clock time is a part-of-day default, and `floating: true` for dates and recurrences. An ambiguous recurrence time ("каждый день в 8") returns recurrence candidates instead of bare times.
7. **Asking once.** `time_resolve` returns the candidates, the question and, when a stored rule would settle it, `rule_options` with the exact `[time-rule] key=value` marker per candidate and an instruction. The model asks; with the user's consent it stores the rule through `memory_remember` (kind `rule`), whose approval card is the consent. Rules are read into `Prefs` at every call (no cache).
8. **`time_now`** keeps its fields and adds `week` and `context` (the context line with default preferences, English). The system prompt carries the full line with the user's preferences, in the language of the latest user message (Russian by default). The memory extraction call also gets the line ("every model call").
9. **Eval.** `evals/temporal-ru-en.jsonl` has 621 cases (609 rule-covered, 12 that need the model; all 74 skill examples included, one with `deadline_time: 23:59` as a preference because its gold time is not in the text). Expected values were computed by the skill's `resolve.py` (an independent implementation) through `evals/gen_temporal.py`; a test also checks the Rust resolver against them on every gold expression. `lh eval temporal -m <model>` runs the pipeline (one request per uncovered case) and, to stay within a small request budget, the model-only baseline on the same cases; `--baseline-all` runs the model alone on every case.
