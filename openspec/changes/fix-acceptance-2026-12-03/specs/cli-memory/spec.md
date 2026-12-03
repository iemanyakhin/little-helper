## ADDED Requirements

### Requirement: Person facts cleanup command
`lh memory privatize-people` SHALL print the facts `POST /v1/memory/privatize-people` finds as a dry run; with `--apply` it SHALL mark them private and say that older git commits of the project still contain them.

#### Scenario: Dry run then apply
- **WHEN** the user runs `lh memory privatize-people` and then `lh memory privatize-people --apply`
- **THEN** the first prints the facts and changes nothing, the second marks them private
