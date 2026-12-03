# desktop-extensions Specification

## Purpose
The «Расширения» screen of the desktop app in Extended mode: installed skills, MCP servers and model routing with the budget.

## Requirements

### Requirement: Extensions screen with skills
The desktop app SHALL have an Extended screen «Расширения» (`#/extensions`, also in ⌘K) whose «Навыки» section lists installed skills (name, description, scripts and origin badges), offers import from the available sources and from a typed folder or git URL, shows the import result, and removes a skill after confirmation. It SHALL pass axe checks in light and dark themes.

#### Scenario: Skills section
- **WHEN** the screen opens with two skills and the user imports from `claude` and removes one skill
- **THEN** both skills are listed with their badges, the imported skill appears with a toast, the removed one disappears, and axe finds no violations in either theme

### Requirement: MCP servers on the extensions screen
The «Расширения» screen SHALL have a section «MCP-серверы» that lists servers (name, transport, target, state with error and missing secrets, tool count), shows a server's tools with their risk on demand, adds a stdio or HTTP server from a form, and removes a server after confirmation, in both themes without axe violations.

#### Scenario: MCP section
- **WHEN** the screen opens with a connected and a failing server, the user opens the tools of the first, adds an HTTP server and removes one
- **THEN** states and errors are shown, the tool list shows risks, the added server appears with a toast and the removed one disappears

### Requirement: Routing and budget on the extensions screen
The «Расширения» screen SHALL have a section «Маршрутизация и бюджет» showing class chains, task classes, key terms, spend today and this month against limits, and the latest decisions with notices, and SHALL let the user set the daily and monthly limits and the over-budget behaviour, in both themes without axe violations.

#### Scenario: Routing section
- **WHEN** the screen opens with a policy and a downgraded decision and the user saves a daily limit
- **THEN** classes, spend and the decision with its notice are shown and the new limit is saved with a toast
