## MODIFIED Requirements

### Requirement: Approvals from buttons
A tool approval requested during a Telegram turn SHALL be sent as a message with the inline buttons «Разрешить», «Отклонить», «Разрешать сегодня» that resolve it as `allow`, `deny` or `allow_thread` (the Telegram thread is one day). Button presses SHALL be accepted only from the owner's chat and user; others SHALL be ignored. When the approval is resolved (in Telegram or in the app) the message SHALL show the decision and lose its buttons; a press on a request that is no longer pending SHALL be answered as stale.

#### Scenario: Approval via callback
- **GIVEN** a Telegram turn waits for approval of `note_write`
- **WHEN** a press of «Разрешить» arrives from another chat, then from the owner chat by another user, then from the owner
- **THEN** only the owner's press runs the tool, the message ends with «✓ Разрешено», and a later «Отклонить» on the next request returns «denied by the user» to the model and shows «✗ Отклонено»

## ADDED Requirements

### Requirement: Done actions with undo
Each `action_done` of a Telegram turn SHALL be sent as «✓ <summary>», with the button «Отменить» while it can be undone. A press by the owner SHALL undo the action; the message SHALL become «↩ Отменено: <summary>» without the button, and a failed undo SHALL be answered with the human error text.

#### Scenario: Done actions with undo
- **WHEN** a Telegram turn adds an Inbox item without a card and the owner presses «Отменить»
- **THEN** the chat got «✓ Записал во «Входящие»: …» with the button, the item is gone and the message reads «↩ Отменено: …»
