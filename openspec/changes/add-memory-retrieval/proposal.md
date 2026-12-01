## Why

Remembered facts are only useful if the right ones reach the model at the right time, without flooding the prompt or leaking private data (concept §5.4 "Чтение"). The user must also be able to see which facts were used for an answer.

## What Changes

- Hybrid fact search: full-text (tantivy, Russian/English stemming) plus graph neighborhood of entities mentioned in the query, merged with Reciprocal Rank Fusion; designed so a vector source can be added later.
- Context assembly per model call: pinned facts always, then the most relevant current facts within a token budget (default 1 500 tokens), private facts only for local models; each fact is cited by id.
- Journal event `memory_context` listing the fact ids sent with a turn.
- Tool `memory_search` (risk `read`) for explicit lookups, including history.
- Index kept in sync with fact writes and rebuilt on demand (`lh memory reindex`).

Out of scope: document/file search (Ф4), embeddings, rerankers, project scopes, UI.

## Capabilities

### New Capabilities
- `memory-retrieval`: search, context assembly with budget and privacy, transparency event, search tool, index maintenance.

### Modified Capabilities
None.

## Impact

`lh-memory` gains a search module (tantivy) and context builder; `lhd` calls it when building each model request; new tool and journal event type (threads spec event list is extended by this change's archive).
