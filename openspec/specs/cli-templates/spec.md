# cli-templates Specification

## Purpose
`lh template` commands: list project templates, show their variables and save a project as a template.

## Requirements

### Requirement: Templates from the command line
`lh template list` SHALL print each template's name, source and description; `lh template show <t>` its variables (with prompts and defaults), skills, suggested location, post-create commands and files; `lh template save <project> --name <n> [--description]` SHALL save the project as a template. `--json` SHALL print the API answer. Errors SHALL exit with 1.

#### Scenario: Template CLI
- **WHEN** `lh template list`, `lh template show code` and `lh template show nope` run
- **THEN** the list names the four built-ins, show prints the `openspec init` post-create command, and the unknown template exits with 1
