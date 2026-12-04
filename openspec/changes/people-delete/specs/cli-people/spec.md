## ADDED Requirements

### Requirement: Delete and restore from the command line
`lh people rm <ref>` SHALL delete a person, print what was erased and the `lh people restore <id>` command with the last day; `--json` SHALL print the API answer. `--now` SHALL erase without a restore and SHALL ask in a terminal; without a terminal it SHALL refuse unless `--yes` is given. `lh people restore <id>` SHALL restore and `lh people deleted` SHALL list what can be restored.

#### Scenario: Delete and restore a person
- **WHEN** a person with a note is removed, restored, removed again, and another person is removed with `--now` without a terminal, then with `--now --yes`
- **THEN** the note leaves `lh memory list` and comes back, `lh people deleted` lists the person, `--now` alone exits 1 naming `--yes` and deletes nothing, and `--now --yes` says it cannot be restored
