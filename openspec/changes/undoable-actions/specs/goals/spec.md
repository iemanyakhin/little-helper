## MODIFIED Requirements

### Requirement: Goal tools
The agent SHALL have `goals_list` (read), `goal_checkin` (write; runs without an approval card, describes the key result, old and new value and the progress computed by code, and reports «Отметил прогресс» with undo that removes the check-in and restores the key result), `goal_analyze` (read; stores a proposal) and `goal_reflect` (write, asks), scoped to part `goals` and hidden while it is off.

#### Scenario: Check-in through the agent
- **WHEN** the model calls `goal_checkin` for a metric and the user undoes it
- **THEN** the value was stored without a card, and after undo the key result has its old value and the check-in is gone

#### Scenario: Tools hidden while the part is off
- **WHEN** part `goals` is off
- **THEN** the model request lists none of the goal tools
