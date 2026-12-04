## ADDED Requirements

### Requirement: Remove a project with its memory
`lh project rm <project>` SHALL, when the project has memory facts, ask in a terminal whether to erase them too; `--forget-memory` SHALL erase them and `--keep-memory` keep them without asking. Without a terminal and without a flag the memory SHALL stay and the output SHALL say how many facts stayed. The output SHALL say how many facts were erased.

#### Scenario: Remove a project with its memory
- **WHEN** one project is removed without a terminal and another with `--forget-memory`
- **THEN** the first prints «Память проекта осталась (1 факт)» and memory is unchanged; the second prints «Память проекта стёрта: 1 факт.», its fact leaves `lh memory list`, and its folder stays
