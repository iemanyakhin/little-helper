# temporal Specification

## Purpose
Exact dates and times from natural language, computed by code, so the assistant never invents a date.

## Requirements

### Requirement: Now context
Every model call SHALL include a short context line with the current local date and time with offset, weekday, ISO week number, IANA time zone, week start and the user's working hours; when the latest user message contains a temporal expression, a calendar of the current and next two weeks (date ↔ weekday) SHALL be added.

#### Scenario: Context present
- **WHEN** a turn starts at 2026-12-01T09:48 in Europe/Moscow
- **THEN** the system prompt contains "2026-12-01T09:48+03:00", "вторник" (or "Tuesday"), "неделя 49" and "Europe/Moscow"

### Requirement: Temporal expressions
A temporal expression SHALL be a structured value with a kind (`absolute`, `relative`, `weekday`, `part_of_day`, `duration`, `range`, `recurrence`, `vague_deadline`), the original text span, and kind-specific fields; it SHALL never contain a date computed by a model for relative kinds.

#### Scenario: Weekday with part of day
- **WHEN** the text is "в следующий четверг после обеда"
- **THEN** the expression is kind `weekday`, weekday Thursday, which `next`, part of day `afternoon`

### Requirement: Deterministic resolver
The resolver SHALL compute exact instants (or ranges, or RRULE strings for recurrences) from an expression, a "now" instant, an IANA zone and user preferences, using the zone database for offsets and DST. Parts of day SHALL default to morning 09:00, noon 12:00, afternoon 14:00, evening 19:00, night 23:00, overridable by user preferences. Results SHALL record granularity (`date`, `datetime`, `part_of_day`) and whether the time is floating.

#### Scenario: DST change
- **WHEN** "завтра в 9 утра" is resolved at 2026-03-28T12:00 in Europe/Berlin
- **THEN** the result is 2026-03-29T09:00+02:00

#### Scenario: Month end
- **WHEN** "через месяц" is resolved at 2026-01-31 in Europe/Moscow
- **THEN** the result is 2026-02-28

#### Scenario: Recurrence
- **WHEN** "каждый второй вторник месяца в 10:00" is resolved
- **THEN** the result is RRULE `FREQ=MONTHLY;BYDAY=2TU;BYHOUR=10;BYMINUTE=0` with the next occurrence computed

### Requirement: Rules before the model
Common Russian and English expressions (today/tomorrow/day after tomorrow, weekdays with this/next, "через N дней/недель/месяцев", "полторы недели", clock times incl. "полдевятого", "без четверти три", parts of day, end of week/month/quarter/year, "в эти выходные", simple recurrences) SHALL be parsed by deterministic rules without a model call. Only spans the rules cannot parse SHALL be sent to the model, with structured output constrained to the expression schema.

#### Scenario: No model for simple phrases
- **WHEN** the text is "послезавтра в полдевятого вечера"
- **THEN** the expression is produced by rules and no model request is made

#### Scenario: Model fallback
- **WHEN** the text contains "через неделю после релиза" with a known release date fact
- **THEN** the span is sent to the model with the schema and the returned expression is resolved by code

### Requirement: Ambiguity is asked once
When an expression is ambiguous (e.g. "в пятницу" said on a Friday, "в следующий четверг" said on Monday, "в 8" without am/pm), the resolver SHALL return the candidates instead of choosing; the assistant SHALL ask one short question and, with the user's consent, store the answer as a rule fact so the same pattern resolves without asking next time.

#### Scenario: Stored rule reused
- **WHEN** the user once answered that "следующий четверг" means Thursday of next week, and later says "в следующий четверг"
- **THEN** it resolves to next week's Thursday without a question

### Requirement: Time tools
The agent SHALL have tools `time_resolve` (text or expression → result with candidates if ambiguous), `time_add` (instant ± duration in a zone), `time_diff` (between two instants, in days/hours) and `time_calendar` (dates with weekdays for a range), all risk `read`.

#### Scenario: Add business-free duration
- **WHEN** the model calls `time_add` with 2026-12-01T10:00+03:00 plus 10 days in Europe/Moscow
- **THEN** the result is 2026-12-11T10:00+03:00 with weekday Friday

### Requirement: Answer post-check
Before an assistant answer is committed, every date that is paired with a weekday in the text SHALL be checked; a mismatch SHALL be corrected (weekday recomputed from the date) and recorded in the journal as a `temporal_fix` note.

#### Scenario: Wrong weekday corrected
- **WHEN** the model writes "пятница, 3 декабря 2026"
- **THEN** the committed answer says "четверг, 3 декабря 2026" and the journal records the fix

### Requirement: Evaluation set
The repository SHALL contain `temporal-ru-en` with at least 500 cases (text, now, zone, expected result or ambiguity), covering DST transitions, month ends, leap years, year boundaries and colloquial Russian. `lh eval temporal` SHALL report accuracy for rules alone, the model alone (when a model is configured) and the full pipeline; the full pipeline SHALL reach at least 98%.

#### Scenario: Pipeline accuracy
- **WHEN** `lh eval temporal --rules-only` runs on the set
- **THEN** it prints per-category and total accuracy and exits non-zero if the rule-covered subset is below 100%

### Requirement: Bounded fallback request
A model fallback request for a time span (time tools and `lh eval temporal`) SHALL set temperature 0, `max_tokens` 300 and a 30 s request deadline. A fallback that times out, is cut as degenerate or fails otherwise SHALL count as unresolved (the time tool reports the error and asks for `expr`; the evaluation counts a miss) and SHALL NOT hold the caller longer than the deadline.

#### Scenario: Fallback request is bounded
- **WHEN** the rules do not cover "через неделю после релиза" and the span is sent to the model
- **THEN** the model request sets temperature 0, `max_tokens` 300 and a 30 s deadline, while the chat turn itself sets none of them

### Requirement: Evaluation reports model cost
`lh eval temporal` SHALL report the latency of model requests (p50, p95, max) and the number of timeouts, degenerate outputs and answers cut at the token limit, and SHALL accept `--deadline <seconds>` for its model requests.

#### Scenario: Slow model is a miss, not a hang
- **WHEN** `lh eval temporal --deadline 0.5` sends a model case to a server that never answers
- **THEN** the run finishes, the case fails with a `timeout` error, and the report shows one timeout

### Requirement: Fallback without reasoning
A model fallback request for a time span (time tools and `lh eval temporal`) SHALL set reasoning `off`, for every provider, so thinking models answer directly.

#### Scenario: Fallback request disables reasoning
- **WHEN** the rules do not cover "через неделю после релиза" and the span is sent to the model
- **THEN** the model request sets reasoning `off`

### Requirement: Fallback anchors come from code
When known facts go into a model fallback request, the dates in them SHALL be resolved by code and shown with each fact (a date without a year is its next occurrence). An `anchor` in the model's answer SHALL be used only when it is one of those dates; any other anchor SHALL be dropped, so the expression counts from now.

#### Scenario: Known fact date resolved for the anchor
- **WHEN** the fallback prompt is built at 2026-12-01 with the fact "День рождения мамы — 20 декабря"
- **THEN** the fact is sent as "День рождения мамы — 20 декабря [date: 2026-12-20]"

#### Scenario: Unknown anchor dropped
- **WHEN** the model answers `anchor` 2026-12-02 and no known fact has that date
- **THEN** the expression is resolved without the anchor

### Requirement: Pipeline-only evaluation
`lh eval temporal --pipeline-only -m <model>` SHALL run only the full pipeline, one model request per case the rules do not cover, without the model-alone run.

#### Scenario: Pipeline-only request count
- **WHEN** `lh eval temporal -m <model> --pipeline-only` runs on the set with 12 cases the rules do not cover
- **THEN** it makes 12 model requests and prints no model-only table

### Requirement: Fallback keeps local conversations local
A model fallback started by a tool call in a turn that runs on a local model SHALL NOT be sent to a model that is not local: the tool SHALL return an error asking for `expr` instead, so text of a local conversation (which may hold private facts) never reaches a cloud model.

#### Scenario: Local turn with a cloud default model
- **WHEN** a turn on a local model calls `time_resolve` with a phrase the rules do not cover and the default model is a cloud model
- **THEN** no extraction request is made and the tool result is an error that asks for `expr`
