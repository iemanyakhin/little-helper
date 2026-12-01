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
