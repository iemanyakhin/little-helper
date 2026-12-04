## ADDED Requirements

### Requirement: Remove with the project's memory
`DELETE /v1/workspaces/{id}` SHALL accept `forget_memory=true|false` (default false; anything else is 400). With `true`, after the project leaves the registry, every fact of its memory scope SHALL be erased with every version; other scopes SHALL stay, and the folder's `.lh/memory/` SHALL not be rewritten. The answer SHALL be `{id, forgotten_facts}` (facts counted once per chain).

#### Scenario: Remove keeps the memory by default
- **WHEN** a project with a fact is removed without `forget_memory`
- **THEN** `forgotten_facts` is 0 and memory is unchanged

#### Scenario: Remove with forget_memory erases the project's facts
- **GIVEN** a project with an edited fact, a user fact and another project's fact, and the project memory exported to its folder
- **WHEN** the project is removed with `forget_memory=true` (after a 400 for `forget_memory=maybe`)
- **THEN** both versions of its fact are gone, the user fact and the other project's fact stay, and the folder's `.lh/memory/facts.jsonl` is unchanged
