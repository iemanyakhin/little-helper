## MODIFIED Requirements

### Requirement: Approval cards
When an `approval_requested` event arrives, the chat SHALL show a card with the tool, risk, details (diff or command) and buttons "Allow", "Deny", "Allow for this thread"; for shell commands the title SHALL contain the command (one line, truncated) and the details the full command and working folder; when the event has a `reason` the card SHALL show it. The choice SHALL be sent to the approvals endpoint and the card SHALL show the resolution. Pending approvals SHALL also be shown after reopening the thread. The collapsed line of a shell tool call SHALL show its command (truncated) and the expanded line the full command and working folder.

#### Scenario: Approve a write
- **WHEN** the model calls `fs_write` and the user presses "Allow"
- **THEN** the tool runs, the card shows "allowed", and the chat continues

#### Scenario: Shell command card with reason
- **WHEN** an `approval_requested` for `shell_run` with command `unzip -p budget.xlsx xl/sharedStrings.xml`, working folder `~/Documents/Trip` and a reason arrives
- **THEN** the card title contains the command, the details contain the working folder and the reason text is shown

#### Scenario: Shell tool line shows the command
- **WHEN** a `shell_read` call with a 300-character command is shown collapsed
- **THEN** the line shows the start of the command ending with «…», and the expanded line shows the whole command and the working folder
