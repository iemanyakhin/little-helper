## ADDED Requirements

### Requirement: MCP servers on the extensions screen
The «Расширения» screen SHALL have a section «MCP-серверы» that lists servers (name, transport, target, state with error and missing secrets, tool count), shows a server's tools with their risk on demand, adds a stdio or HTTP server from a form, and removes a server after confirmation, in both themes without axe violations.

#### Scenario: MCP section
- **WHEN** the screen opens with a connected and a failing server, the user opens the tools of the first, adds an HTTP server and removes one
- **THEN** states and errors are shown, the tool list shows risks, the added server appears with a toast and the removed one disappears
