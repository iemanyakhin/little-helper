# cli-office Specification

## Purpose
`lh office` commands: edit local Office documents with typed operations, list their versions and undo an edit from the terminal.

## Requirements

### Requirement: lh office edits local documents
`lh office diff|apply|undo|history` SHALL work on local files without the daemon and share the versions of `office_edit`: `diff` prints changes without writing; `apply` asks for confirmation (or `--yes`; without a terminal and `--yes` it refuses) and keeps a version; `undo <version id | file>` restores the file before the edit (`--force` when it changed since); `history` lists edits, newest first. Operations come from a JSON file, stdin (`-`) or inline JSON.

#### Scenario: Office apply and undo from the CLI
- **WHEN** `lh office diff` is run, then `lh office apply` without `--yes` and without a terminal, then with `--yes`, then `lh office history`, `lh office undo <file>` twice
- **THEN** diff shows `Бюджет!C4 1500 1800` and writes nothing, apply without `--yes` refuses mentioning `--yes`, apply with `--yes` edits the file and prints how to undo, history lists the file, the first undo restores the original bytes and the second says there is no edit to undo

#### Scenario: Office CLI refuses invalid operations
- **WHEN** an operation of another format or an unknown operation is given
- **THEN** the command fails naming the operation and the problem
