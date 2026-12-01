# cli-chat Specification

## Purpose
Lets the user hold conversations from the terminal through the daemon, so the same threads are later visible in the desktop app and on the phone.

## Requirements

### Requirement: Chat command
`lh chat [-t <thread>] [-m <model>] <text>` SHALL post the message to the given thread (or create a new thread), follow the thread stream, print text deltas as they arrive, and exit when the turn finishes: status 0 on `turn_finished`, 1 on `turn_failed` (printing class and message to stderr), 130 if the user presses Ctrl-C (after sending stop). The thread id SHALL be printed to stderr so the user can continue it.

#### Scenario: New conversation
- **WHEN** the daemon runs and the user runs `lh chat -m <model> "Привет"`
- **THEN** the answer streams to stdout, the thread id appears on stderr, and the exit status is 0

#### Scenario: Continue a thread
- **WHEN** the user runs `lh chat -t <id> "А теперь кратко"`
- **THEN** the model receives the earlier messages of that thread

#### Scenario: Daemon not running
- **WHEN** no daemon is reachable
- **THEN** the CLI prints how to start `lhd` and exits with status 2

### Requirement: Listing and showing threads
`lh threads` SHALL list threads (id, title, status, last update). `lh thread show <id>` SHALL print the journal as a readable transcript (user and assistant messages, failures, stops).

#### Scenario: Transcript
- **WHEN** a thread has one exchange and the user runs `lh thread show <id>`
- **THEN** the output shows the user message and the assistant answer in order
