# cli-settings Specification

## Purpose
The `lh settings` and `lh module` commands: read and change typed settings and switch modules on and off through the daemon.

## Requirements

### Requirement: Settings CLI
`lh settings get [<key>]` SHALL print the effective settings as YAML, or one value; `lh settings set <key> <value>` SHALL change one key through the daemon (the value is read as YAML, as text for string keys); `lh settings reset <key>` SHALL restore its default. Daemon validation errors SHALL be printed and exit with a non-zero status.

#### Scenario: Set and get
- **WHEN** the user runs `lh settings set nudges.tone coach` and then `lh settings get nudges.tone`
- **THEN** the second command prints `coach`

#### Scenario: Invalid value reported
- **WHEN** the user runs `lh settings set nudges.daily_limit lots`
- **THEN** the command prints the daemon's error naming `nudges.daily_limit` and exits with status 1

### Requirement: Module CLI
`lh module list` SHALL show each module with its state, parts, screens and jobs. `lh module enable <id>` and `lh module disable <id>` SHALL switch a module, and with `--part <part>` one part, through the settings API; enabling SHALL print what turns on.

#### Scenario: Enable from the CLI
- **WHEN** the user runs `lh module enable productivity`
- **THEN** `lh module list` shows `productivity` on, and `settings.yaml` has `modules.productivity.enabled: true`

#### Scenario: Disable a part
- **WHEN** the user runs `lh module disable productivity --part weekly_review`
- **THEN** `lh module list` shows the part `weekly_review` off and the module still on
