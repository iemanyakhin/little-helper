# cli-clarify Specification

## Purpose
The `lh inbox clarify`, `accept` and `reject` commands: turn Inbox items into tasks interactively or from scripts, including split parts and accept warnings.

## Requirements

### Requirement: Interactive clarify
`lh inbox clarify [ID]...` SHALL walk the Inbox items (or the given ids) in capture order: ask the daemon for each item's card, print it (kind, next action, project, context, due date with its phrase or the question, estimate, energy, two-minute mark, reason, warnings), and read one answer per line from stdin: `a` accept, `d` accept as done, `e` edit then accept, `r` reject, `s` skip, `q` quit. End of input SHALL quit. It SHALL print a summary of what was done.

#### Scenario: Accept interactively
- **WHEN** the Inbox has one item and the user answers `a`
- **THEN** the item is processed, a task item exists and the output showed the card

#### Scenario: Edit interactively
- **WHEN** the user answers `e`, keeps every field with Enter except the context, which becomes "@дом"
- **THEN** the task item has context "@дом"

#### Scenario: Reject and skip
- **WHEN** the Inbox has two items and the user answers `r` then `s`
- **THEN** both items stay in the Inbox and no task item exists

### Requirement: Scriptable clarify
`lh inbox clarify --json` SHALL clarify the items in one batch and print the cards and errors as JSON without accepting anything. `lh inbox accept <id>` SHALL accept the stored card with optional edits (`--kind`, `--action`, `--project`, `--context`, `--due`, `--waiting-on`, `--energy`, `--estimate`, `--done`, `--remember-rule`) and `lh inbox reject <id>` SHALL reject it. With the productivity module off these commands SHALL exit with status 1 and say how to enable it.

#### Scenario: JSON cards
- **WHEN** the user runs `lh inbox clarify --json`
- **THEN** the output is JSON with one card per Inbox item and the items are still in the Inbox

#### Scenario: Accept with an edit from the command line
- **WHEN** the user runs `lh inbox accept <id> --context @дом`
- **THEN** the task item has context "@дом"

#### Scenario: Module off
- **WHEN** the module is off and the user runs `lh inbox clarify`
- **THEN** the command exits with status 1 and the output names `lh module enable productivity`

### Requirement: Accept warnings
`lh inbox accept` and the interactive `lh inbox clarify` SHALL print the warnings of an accept (e.g. no rule was saved) to stderr as `warning: …` and still succeed.

#### Scenario: Remember on an ambiguity without a rule
- **WHEN** the user runs `lh inbox accept <id> --due <candidate> --remember-rule` on a card whose ambiguity (a bare hour) has no rule
- **THEN** the command succeeds, the action has that due date, and stderr has `warning: no rule was saved`

### Requirement: Parts on the command line
`lh inbox clarify` SHALL print every part of a card, and its accept SHALL create all parts. `lh inbox accept <id> --part N` SHALL apply the edit flags to part N, and `lh inbox reject <id> --part N` SHALL remove only part N from the card.

#### Scenario: Multi-part card from the command line
- **WHEN** a two-part card exists and the user runs `lh inbox reject <id> --part 1`, then `lh inbox accept <id> --part 1 --context @дом`
- **THEN** the remaining part is created with context `@дом` and the item leaves the Inbox
