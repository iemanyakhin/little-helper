# daemon-auth Specification

## Purpose
Protects the local daemon API from other users' processes and from web pages in the user's browser, which can reach `127.0.0.1`.

## Requirements

### Requirement: Local API token
On first start the daemon SHALL generate a random token of at least 32 bytes, store it in `api-token` in the data directory with owner-only permissions (0600 on Unix), and reuse it on later starts. Every `/v1/*` request except `GET /v1/health` SHALL carry `Authorization: Bearer <token>`; otherwise the daemon SHALL answer 401 with error code `unauthorized`.

#### Scenario: Missing token
- **WHEN** a client calls `GET /v1/threads` without a token
- **THEN** the response is 401 `unauthorized`

#### Scenario: Health stays open
- **WHEN** a client calls `GET /v1/health` without a token
- **THEN** the response is 200

#### Scenario: Token file permissions
- **WHEN** the daemon creates the token file on Unix
- **THEN** its mode is 0600

### Requirement: Browser origin protection
Requests carrying an `Origin` header SHALL be rejected with 403 `forbidden_origin` unless the origin is in the allow-list (initially only the desktop app's `tauri://localhost`). The daemon SHALL NOT send permissive CORS headers.

#### Scenario: Web page attack
- **WHEN** a request with a valid token arrives with `Origin: https://evil.example`
- **THEN** the response is 403 `forbidden_origin`

### Requirement: Clients find the token
The CLI SHALL read the token from the data directory automatically; `LH_API_TOKEN` SHALL override it.

#### Scenario: CLI uses the token transparently
- **WHEN** the daemon runs and the user runs `lh threads`
- **THEN** the request is authorized without extra flags
