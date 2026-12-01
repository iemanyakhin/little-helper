# Evaluation sets

## temporal-ru-en

`temporal-ru-en.jsonl`: 621 cases of Russian and English date/time phrases (spec: temporal,
"Evaluation set"). One JSON object per line:

| field | meaning |
|---|---|
| `id`, `category` | case id; category for the report (relative, weekday, clock, dst, colloquial, model, …) |
| `text`, `lang` | the phrase as a user says it |
| `now`, `tz` | the moment it was said (RFC 3339) and the user's IANA zone |
| `prefs` | resolver preferences (a stored user rule, e.g. `{"next_weekday_rule": "next_week"}`) |
| `facts` | known facts the phrase refers to ("Релиз запланирован на 10 декабря 2026") |
| `rules` | `false` when the rules must leave the phrase to the model |
| `expr` | the gold `TemporalExpr` |
| `expect` | `value`, `ambiguous: [...]`, `start`/`end`, `rrule` + `value`, `iso` + `seconds`, or `error` |

Expected values come from an independent implementation: `resolve.py` of the public
`temporal-extract-compute` skill (night = 23:00 as in the spec). `gen_temporal.py` builds the
file; the repository does not depend on the skill at build or test time.

```sh
lh eval temporal --rules-only           # no model; fails unless the rule-covered subset is 100%
lh eval temporal -m chatgpt/gpt-6-luna  # + model alone and full pipeline (2 requests per model case)
lh eval temporal -v                     # print every failing case
python3 evals/gen_temporal.py --resolver <skill>/scripts/resolve.py   # regenerate
```
