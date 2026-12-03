## MODIFIED Requirements

### Requirement: Health endpoint
The daemon SHALL answer `GET /v1/health` with HTTP 200 and a JSON body containing `status` (`"ok"`), `version` (the daemon's semantic version), `api` (integer API version, starting at 1; 2 since the health body lists features), `os` (`"macos"` or `"linux"`), `uptime_s` (whole seconds since start) and `features` (the feature groups it serves, see "Feature list").

#### Scenario: Health check
- **WHEN** a client sends `GET /v1/health` to a running daemon
- **THEN** the response status is 200
- **AND** the body has `status = "ok"`, `api = 2` and the daemon's version

#### Scenario: Unknown route
- **WHEN** a client requests an unknown path under `/v1/`
- **THEN** the response status is 404 with a JSON error body

## ADDED Requirements

### Requirement: Feature list
The health body's `features` SHALL list the feature groups the daemon serves, derived from the routes it is built with: `backup`, `calendar`, `inbox`, `clarify`, `tasks`, `goals`, `briefs`, `telegram`, `telegram_chat`, `reviews`, `reminders`, `workspaces`, `composer`, `secrets`. Clients of the same build SHALL treat a group they know but the daemon does not list, or an `api` below theirs, as a service older than the client. A health body without `features` SHALL be read as an empty list.

#### Scenario: Health lists features
- **WHEN** a client sends `GET /v1/health` to a daemon of the current build
- **THEN** `features` equals the client's catalog of feature groups
- **AND** a request to a route of each listed group does not get the unknown-route 404

#### Scenario: Health from an older daemon
- **WHEN** the health body has `api = 1` and no `features`
- **THEN** a client of this build reports every feature group as missing and the service as outdated
