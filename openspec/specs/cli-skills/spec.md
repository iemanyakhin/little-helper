# cli-skills Specification

## Purpose
`lh skills` commands: list, import and remove skills from local folders and Git sources.

## Requirements

### Requirement: Skills from the command line
`lh skills list [--project <p>] [--json]` SHALL print each skill with its tags (project, scripts, origin kind), description, broken folders and available sources. `lh skills add <source> [--skill <name>]… [--force] [--json]` SHALL print installed and skipped skills and exit 1 when nothing was installed but something was skipped. `lh skills show <name>` SHALL print origin, files and instructions; `lh skills rm <name>` SHALL delete an installed skill.

#### Scenario: Skills CLI round trip
- **WHEN** `lh skills list`, `add <folder>`, `list`, `show`, `add` again, `add --force`, `rm` and `show` run against a daemon
- **THEN** the empty list says how to add skills, add prints the skill with «скрипты», list and show print tags, files and body, the second add exits 1 with «already installed», the forced add succeeds, rm says it was deleted and the last show fails
