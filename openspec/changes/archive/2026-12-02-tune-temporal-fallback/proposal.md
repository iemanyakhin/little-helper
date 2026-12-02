## Why

The live run of add-temporal-engine (2026-12-01, `chatgpt/gpt-6-luna`) left 4 of the 12 model-needing cases of `temporal-ru-en` wrong: the model ignored a known fact ("за 3 дня до дня рождения мамы" counted from today), set 19:00 for "end of business Friday" and dropped the time of day of "в обеденный перерыв в четверг". The fact "День рождения мамы — 20 декабря" has no year, so the old prompt asked the model to compute the anchor date itself, which the engine forbids (models extract, code computes). A cheap model (`mistralai/mistral-nemo`) got 1 of the 12 right with the old prompt.

## What Changes

- Known facts in the fallback prompt carry their dates resolved by code (`[date: 2026-12-20]`; a date without a year is its next occurrence); the model copies that date into `anchor`.
- An `anchor` in the model's answer that is not one of those dates is dropped (the expression counts from now), so a date the model computed itself never reaches the resolver.
- A rewritten system prompt: what each `kind` needs, time of day on the same expression (lunch = noon, first thing = morning, end of business = end of the working hours from the Now line), approximate phrasing, a rule for known events, and six few-shot examples that are not phrases of the evaluation set.
- `lh eval temporal --pipeline-only`: skip the model-alone request per case (halves the cost of a live run).
- Eval case `model-008` ("end of business Friday", gold 18:00) gets working hours 09:00–18:00: with the default 10:00–19:00 in the Now line its gold contradicted the context the model sees.

## Capabilities

### Modified Capabilities
- `temporal`: fallback anchors come from code; `--pipeline-only` eval runs.

## Impact

`lh-time::fallback` (`SYSTEM`, `annotate_facts`, `prompt`, `parse_answer(answer, facts)`), `lhd` temporal fallback and `lh eval temporal` use them; one eval case changed. No schema change: the structured-output schema is the same.
