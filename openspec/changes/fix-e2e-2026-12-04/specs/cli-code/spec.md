## ADDED Requirements

### Requirement: Whole streamed messages
`lh code` SHALL print a message that grows while it streams exactly once and whole: when it receives the message event again, it SHALL print only the part not printed yet.

#### Scenario: Message streamed over several polls
- **WHEN** `lh code app "ответь по частям"` runs and Codex streams its message slower than the CLI polls
- **THEN** the output has the whole message once
