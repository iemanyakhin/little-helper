## ADDED Requirements

### Requirement: Streamed text reaches pollers that follow
Agent text streamed in chunks SHALL join the job's last `message` event, and the grown event SHALL take a new sequence number, so that `GET /v1/code/jobs/{id}?after=<seq>` returns it again with the whole text so far.

#### Scenario: Streamed text reaches pollers that follow with after
- **WHEN** Codex streams a message in four chunks slower than a client polls with `after` set to the last sequence number it saw
- **THEN** every event the client receives has a larger sequence number than before, and the last message event it receives has the whole text
