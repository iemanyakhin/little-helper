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
The daemon SHALL answer `GET /v1/health` with HTTP 200 and a JSON body containing `status` (`"ok"`), `version` (the daemon's semantic version), `api` (integer API version, starting at 1), `os` (`"macos"` or `"linux"`) and `uptime_s` (whole seconds since start).

#### Scenario: Health check
- **WHEN** a client sends `GET /v1/health` to a running daemon
- **THEN** the response status is 200
- **AND** the body has `status = "ok"`, `api = 1` and the daemon's version

#### Scenario: Unknown route
- **WHEN** a client requests an unknown path under `/v1/`
- **THEN** the response status is 404 with a JSON error body
