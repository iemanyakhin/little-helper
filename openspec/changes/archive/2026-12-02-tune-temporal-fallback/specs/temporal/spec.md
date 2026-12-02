## ADDED Requirements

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
