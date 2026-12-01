# memory-retrieval Specification

## Purpose
Brings the right remembered facts into each model call, within a budget, without leaking private facts, and shows the user which facts were used.

## Requirements

### Requirement: Hybrid fact search
Search over current facts SHALL combine full-text ranking (with Russian and English stemming) and facts linked to entities whose names appear in the query, merged by Reciprocal Rank Fusion. Results SHALL include fact id, text, kind and score. Search SHALL be able to include superseded facts when asked.

#### Scenario: Russian word forms
- **WHEN** a fact "Пишу отчёты по ГОСТ" exists and the query is "как оформить отчёт"
- **THEN** the fact is among the top 3 results

#### Scenario: Entity neighborhood
- **WHEN** a fact about entity "Олег" says "Олег — юрист компании" and the query is "позвонить Олегу насчёт договора"
- **THEN** that fact is returned even if no other words match

### Requirement: Context for each model call
Before each model call of a turn the daemon SHALL add a memory block to the system prompt: all pinned current facts, then the top relevant current facts for the latest user message, until the token budget (`memory.context_tokens`, default 1500) is reached; each line SHALL carry the fact id. Facts marked private SHALL be included only when the model's provider is local.

#### Scenario: Budget respected
- **WHEN** 500 facts match a query and the budget is 1500 tokens
- **THEN** the memory block is at most 1500 tokens and pinned facts are present

#### Scenario: Private fact and cloud model
- **WHEN** a private fact is relevant and the turn uses `chatgpt/gpt-6-luna`
- **THEN** the request does not contain the private fact's text

### Requirement: Transparency event
For each turn the journal SHALL contain a `memory_context` event listing the ids of facts sent to the model; clients SHALL be able to show which facts informed an answer.

#### Scenario: Facts used are recorded
- **WHEN** a turn's request included two facts
- **THEN** the journal has a `memory_context` event with exactly those two ids

### Requirement: Search tool
The tool `memory_search` (risk `read`) SHALL return matching facts with ids, kinds, validity and source; with `include_history: true` it SHALL also return superseded facts. Private facts SHALL be omitted when the current model is not local.

#### Scenario: History lookup
- **WHEN** the model searches "где я жил раньше" with history included
- **THEN** superseded location facts are returned with their validity periods

### Requirement: Index maintenance and performance
The search index SHALL be updated on every fact write before the write is acknowledged, rebuilt automatically if missing or corrupt, and rebuildable with `lh memory reindex`. With 100 000 current facts, search p95 SHALL be under 150 ms on the dev machine.

#### Scenario: Missing index rebuilt
- **WHEN** the index directory is deleted and the daemon starts
- **THEN** the index is rebuilt from the store and search works

#### Scenario: Search latency
- **WHEN** the benchmark runs 200 queries over 100 000 facts
- **THEN** p95 latency is below 150 ms
