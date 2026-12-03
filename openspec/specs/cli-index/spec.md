# cli-index Specification

## Purpose
`lh index` and `lh search` commands: manage the local file index (roots, status, rebuild) and search indexed documents from the terminal with locators.

## Requirements

### Requirement: Index commands
`lh index status` SHALL print the state, counts, size, roots (with source and file counts) and recent errors; `lh index add <folder>` and `lh index rm <folder>` SHALL edit `index.roots` through the daemon; `lh index rebuild` SHALL start a rebuild and, unless `--no-wait`, follow its progress until done. Every command SHALL accept `--json`.

#### Scenario: Index CLI round trip
- **WHEN** `lh index add <folder>` with the sample files, `lh index status`, `lh search "итоговый бюджет"` and `lh index rm <folder>` run against a daemon
- **THEN** the status lists the folder, the search prints «Бюджет.xlsx» with «Лист1!A4», and after removal the folder is no longer a root

### Requirement: Search command
`lh search <query> [--project <name|id>] [--kind <kind>] [--limit N] [--json]` SHALL print hits grouped by file: the file name and path, then each hit's locator label and snippet.

#### Scenario: Search filtered by project
- **WHEN** `lh search бюджет --project <unknown>` runs
- **THEN** it fails with «project … not found»
