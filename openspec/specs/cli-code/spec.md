# cli-code Specification

## Purpose
Lets the user start a Codex code task with `lh code`, follow it and answer its approvals from the terminal.

## Requirements

### Requirement: Code tasks from the command line
`lh code <project> "<task>" [--model] [--read-only] [--yes] [--detach] [--json]` SHALL start a job, print the project, sandbox and network, stream Codex's text, commands and changed files, ask for each approval in a terminal (decline without one unless `--yes`), and finish with the status, tokens and diff, exiting 1 unless completed.

#### Scenario: Code task from the command line
- **WHEN** `lh code app "<task>" --yes` runs a command and a file change, then a task runs without a terminal, a failing task runs, and a task is started in a general project
- **THEN** the first prints the sandbox, each approval as allowed, the command, the file, «Готово» with tokens and the diff and the file exists; the second shows the command declined; the third exits 1 with the error; the last fails naming code projects
