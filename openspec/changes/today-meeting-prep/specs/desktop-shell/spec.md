## ADDED Requirements

### Requirement: Prepare for a meeting from Today
On «Сегодня», a calendar meeting that has not ended and has known persons SHALL show «Подготовиться» (named «Подготовиться к встрече: <имя>»; one per person when there are several). It SHALL open the person's meeting brief («Подготовиться к встрече») on the Today screen. Meetings without known persons, ended and cancelled ones SHALL have no button.

#### Scenario: Prepare from Today
- **WHEN** Today has an upcoming meeting with a known person, an upcoming one without, and an ended one with the person, and «Подготовиться» is pressed
- **THEN** only the first has the button, and the brief card for that person opens
