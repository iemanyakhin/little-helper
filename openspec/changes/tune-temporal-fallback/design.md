## Context

The fallback is the only place where a model touches dates (add-temporal-engine design §3): the rules leave a span, the model fills the strict `TemporalExpr` schema, code resolves it. Failures seen live and with a cheap model fall into three groups: (1) anchors — the model ignored the fact or wrote a date it computed itself (often today or tomorrow, also with no fact at all); (2) kind confusion — a weekday with a time of day sent as `relative`, a clock time pushed into `offset.hours`; (3) vocabulary — lunch, first thing, end of business.

## Decisions

1. **Code resolves the dates in known facts.** `fallback::annotate_facts` runs the rule parser on every fact and appends `[date: YYYY-MM-DD]` for each date it resolves (point or start of a range; a date without a year is its next occurrence, which is what "за 3 дня до дня рождения" means). The model now copies a date instead of computing one. Facts the rules cannot read stay unannotated — then there is no anchor to copy, by design.
2. **Unknown anchors are dropped, not trusted.** `parse_answer(answer, facts)` keeps an `anchor` only when its first 10 characters are one of the annotated dates; otherwise the anchor is removed and the expression counts from now. Alternative considered: a new schema field `anchor_fact` (index of the fact). Rejected for now: it changes the strict schema for every provider, while copying a visible date worked for the cheap model, and the guard removes the failure mode either way.
3. **Prompt structure over prose.** A per-kind field guide, explicit "fields not needed are null", time-of-day vocabulary, and six few-shot examples. Examples are written to be different from the 12 model cases of the set (no leakage of eval phrases); a unit test parses every example as a valid expression of the schema.
4. **`model-008` gold.** "End of business" = end of working hours; the case now sets working hours 09:00–18:00 so the gold (18:00) and the Now line agree. Before, the Now line said 10:00–19:00 and gpt-6-luna's 19:00 was arguably right.
5. **No temperature.** Extraction requests keep the provider default: reasoning models (ChatGPT plan) reject `temperature`, and the router has no per-model capability flag yet. Variance of small models stays (see measurements).

## Measurements

Model-needing subset (12 cases with `"rules": false`), full pipeline (`--pipeline-only`), 2026-12-01, `openrouter/mistralai/mistral-nemo`; same set (with the `model-008` prefs) for every run:

| prompt | correct |
|---|---|
| before (add-temporal-engine prompt) | 1/12 (8.3%) |
| after: annotated facts + new system prompt | 8/12 (66.7%) |
| after: + anchor guard, weekday/offset wording (this change) | 10/12 (83.3%) |
| experiment: + "never duration / recurrence only for every" wording (reverted) | 9/12 (75.0%) |

48 OpenRouter requests in total. The last experiment did not help (within run-to-run noise: model-010 failed with an unrelated recurrence answer), so its wording was reverted. Remaining nemo misses: "a fortnight from today" as `duration`, "end of business Friday" as a recurrence. Local Ollama (`qwen3:8b`) was not measured: the server was busy with another agent's run of a thinking model and requests queued for minutes.

## Risks

- Small-model variance: one 12-case run per prompt; differences of ±1 case are noise.
- A fact with two dates gets both; the model picks one.
