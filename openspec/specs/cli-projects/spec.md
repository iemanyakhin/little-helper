# cli-projects Specification

## Purpose
`lh project` and `lh new` commands: create, adopt, list, open, rename and remove projects from the terminal.

## Requirements

### Requirement: Projects from the command line
`lh project new <name> [--template <t>] [--in <folder>] [--var k=v]… [--yes] [--json]` and `lh new --template <t> <name>` SHALL create a project and print its folder and files; post-create commands SHALL be listed and asked for in a terminal, run with `--yes`, and stay pending otherwise. `lh project add <path> [--name] [--yes]` SHALL print the plan and register only after confirmation. Errors SHALL exit with 1.

#### Scenario: Project CLI round trip
- **WHEN** `lh new --template documents Отчёт --in <temp>`, `lh project list`, `lh project show Отчёт`, `lh project open Отчёт`, `lh project rm Отчёт` and `lh project show Отчёт` run
- **THEN** the folder exists with `inbox/` and `out/`, the list and show print the name and path, open prints the path, rm says the files are kept, and the last show exits with 1

#### Scenario: Adopt from the CLI needs confirmation
- **WHEN** `lh project add <folder>` runs without a terminal and without `--yes`, then with `--yes`
- **THEN** the first prints the plan, registers nothing and writes nothing; the second registers the folder

### Requirement: Project management from the command line
`lh project list`, `show <id|name>` (path, template, git state, facts, linked outcomes with open actions, goals, threads), `open <id|name>` (prints the path, records the opening), `rename <id|name> <new>`, `rm <id|name>` (registry only; says the files stay), `link|unlink <project> <outcome-id>` and `sync <project>` SHALL work against the daemon.

#### Scenario: Show and remove keep files
- **WHEN** a project is shown and removed with `lh project rm`
- **THEN** show prints its template and facts, rm says the folder and files stay, and the folder still exists
