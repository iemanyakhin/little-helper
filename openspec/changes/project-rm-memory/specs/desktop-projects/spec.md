## ADDED Requirements

### Requirement: Remove asks about the project's memory
When the project has memory facts, the «Убрать из списка» dialog SHALL show a switch «Стереть и память проекта (N фактов)», off by default, with a hint that otherwise the facts stay in «Память» and the copy in the folder does not change. With the switch on, the remove SHALL erase the memory and the toast SHALL say how many facts were erased.

#### Scenario: Remove asks whether to erase the project memory
- **WHEN** a project with one fact is removed with the switch turned on
- **THEN** the remove asks for `forgetMemory: true`, the list opens and the toast says «Память проекта стёрта: 1 факт.»
