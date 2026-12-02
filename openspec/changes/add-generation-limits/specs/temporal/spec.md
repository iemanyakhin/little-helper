## ADDED Requirements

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
