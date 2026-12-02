# cli-capture Specification

## Purpose
The `lh capture` and `lh inbox` commands: put text, stdin or files into the Inbox and list, show and remove Inbox items.

## Requirements

### Requirement: Capture CLI
`lh capture [TEXT]... [--file PATH]...` SHALL send one item to the Inbox through the daemon with channel `cli`: the words joined with spaces, or stdin when no words (or `-`) are given; each `--file` is sent as an attachment. It SHALL print the item id, the suggested date if any, and a hint when the productivity module is off. With neither text nor files it SHALL exit with status 1 and store nothing.

#### Scenario: Capture text
- **WHEN** the user runs `lh capture купить молоко завтра`
- **THEN** the Inbox has an item with text "купить молоко завтра" and channel `cli`, and the output shows the suggested date

#### Scenario: Capture from stdin
- **WHEN** the user pipes "мысль из пайпа" into `lh capture`
- **THEN** the Inbox has an item with that text

#### Scenario: Capture with a file
- **WHEN** the user runs `lh capture "скан договора" --file договор.pdf`
- **THEN** the item lists `договор.pdf` and the copy in the data directory has the same bytes

#### Scenario: Nothing to capture
- **WHEN** the user runs `lh capture` with empty stdin and no files
- **THEN** the command exits with status 1 and nothing is stored

#### Scenario: Module off hint
- **WHEN** the productivity module is off and the user captures an item
- **THEN** the item is stored and the output says how to enable the module

### Requirement: Inbox CLI
`lh inbox list` SHALL print the items with status `inbox`, oldest first (`--all` or `--status <s>` for others, `--json` for raw items); `lh inbox show <id>` SHALL print one item with its source, suggested date and attachments; `lh inbox rm <id>` SHALL delete it. Capture times SHALL be printed in the user's zone (`time.tz` in settings, else the system zone), not UTC; `--json` keeps the API's UTC timestamps.

#### Scenario: List and remove
- **WHEN** the user captures two items, removes the first with `lh inbox rm`, and runs `lh inbox list`
- **THEN** only the second item is listed

#### Scenario: Times in the user's zone
- **GIVEN** `time.tz` is Europe/Moscow and the `lh` process runs with `TZ=UTC`
- **WHEN** the user captures an item and runs `lh inbox list` and `lh inbox show <id>`
- **THEN** both print the capture time in Europe/Moscow (UTC+3), not in UTC
