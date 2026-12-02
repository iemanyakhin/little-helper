## ADDED Requirements

### Requirement: Revoking a thread-wide approval
`POST /v1/threads/{id}/grants/{tool}/revoke` SHALL append a `grant_revoked` event (the tool) to the thread journal when `allow_thread` is in force for that tool in that thread, and SHALL answer 404 `not_found` when it is not. After the revocation the next call of the tool in the thread SHALL ask for approval again; a later `allow_thread` grants it again. Grants SHALL be rebuilt from the journal in order, so revocations survive restarts.

#### Scenario: Revoked tool asks again
- **WHEN** the user answered `allow_thread` for `fs_write`, then revoked it, and the model calls `fs_write` again in the same thread
- **THEN** an `approval_requested` event is appended for the new call

#### Scenario: Revoking a tool that is not granted
- **WHEN** the revoke is posted for a tool without a thread-wide approval in that thread
- **THEN** the answer is 404 `not_found` and nothing is journaled
