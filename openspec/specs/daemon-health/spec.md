# daemon-health Specification

## Purpose
Defines how the Little Helper daemon exposes itself on the network and how clients check that it is running and compatible.

## Requirements

### Requirement: Loopback-only by default
The daemon SHALL listen only on the loopback interface (`127.0.0.1`) by default, on port 38470 unless configured otherwise via `--listen <addr:port>` or `LH_LISTEN`. Listening on a non-loopback address SHALL be refused in this version with an error explaining that remote access requires authentication, which is not available yet.

#### Scenario: Default start
- **WHEN** the daemon starts without listen options
- **THEN** it accepts connections on `127.0.0.1:38470` only

#### Scenario: Non-loopback address refused
- **WHEN** the daemon is started with `--listen 0.0.0.0:38470`
- **THEN** it exits with a non-zero status and an error mentioning that remote access needs authentication

#### Scenario: Port already in use
- **WHEN** the configured port is already bound by another process
- **THEN** the daemon exits with a non-zero status and an error naming the address

### Requirement: Health endpoint
The daemon SHALL answer `GET /v1/health` with HTTP 200 and a JSON body containing `status` (`"ok"`), `version` (the daemon's semantic version), `api` (integer API version, starting at 1; 2 since the health body lists features), `os` (`"macos"` or `"linux"`), `uptime_s` (whole seconds since start) and `features` (the feature groups it serves, see "Feature list").

#### Scenario: Health check
- **WHEN** a client sends `GET /v1/health` to a running daemon
- **THEN** the response status is 200
- **AND** the body has `status = "ok"`, `api = 2` and the daemon's version

#### Scenario: Unknown route
- **WHEN** a client requests an unknown path under `/v1/`
- **THEN** the response status is 404 with a JSON error body

### Requirement: Feature list
The health body's `features` SHALL list the feature groups the daemon serves, derived from the routes it is built with: `backup`, `calendar`, `inbox`, `clarify`, `tasks`, `goals`, `briefs`, `telegram`, `telegram_chat`, `reviews`, `reminders`, `workspaces`, `composer`, `secrets`. Clients of the same build SHALL treat a group they know but the daemon does not list, or an `api` below theirs, as a service older than the client. A health body without `features` SHALL be read as an empty list.

#### Scenario: Health lists features
- **WHEN** a client sends `GET /v1/health` to a daemon of the current build
- **THEN** `features` equals the client's catalog of feature groups
- **AND** a request to a route of each listed group does not get the unknown-route 404

#### Scenario: Health from an older daemon
- **WHEN** the health body has `api = 1` and no `features`
- **THEN** a client of this build reports every feature group as missing and the service as outdated
