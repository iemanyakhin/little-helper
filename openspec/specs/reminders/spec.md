# reminders Specification

## Purpose
Reminders and nudges: explicit reminders by a phrase, action and follow-up reminders, goal reminders, delivery once to the app and Telegram, quiet hours, missed runs, daily limits and the reminder tool.

## Requirements

### Requirement: Explicit reminder by a phrase
`POST /v1/reminders {text, when?}` SHALL create a reminder at a moment computed by code in the user's zone: `when` is an ISO date or datetime or a time phrase; without `when` the time phrase SHALL be taken from the text and removed from it. A date without a time SHALL mean the end of the quiet hours of that day. A text without a time, an empty text or a moment in the past SHALL be refused (400). Explicit reminders SHALL work while the productivity module is off.

#### Scenario: Explicit reminder by a phrase
- **WHEN** on Tuesday 2026-12-01 09:00 with the module off the user posts «напомни завтра в 10 позвонить Олегу»
- **THEN** the reminder is `explicit`, its text «позвонить Олегу», due `2026-12-02T10:00:00+03:00`, phrase «завтра в 10»

#### Scenario: Explicit reminder needs a time in the future
- **WHEN** the text has no time, the time is yesterday, or the text is empty
- **THEN** the answer is 400 `invalid_request`

#### Scenario: Explicit reminder across a DST change
- **WHEN** in Europe/Berlin on 2026-03-28 the user asks for «завтра в 10»
- **THEN** the reminder is due `2026-03-29T10:00:00+02:00` and goes out at 08:00Z, not before

### Requirement: Delivered once to the app and Telegram
A due reminder that the policy lets through SHALL be stored as `delivered` with its deliveries, sent as an SSE `reminder` event on `/v1/reminders/events` and, when `nudges.channels` lists `telegram`, sent to Telegram as «Напоминание: <text>». A reminder SHALL go out at most once; a cancelled one never.

#### Scenario: Delivered once
- **WHEN** the scheduler ticks at 09:59 and at 10:00:10 on the due day, and again a minute later, with app and Telegram channels
- **THEN** the first tick sends nothing, the second delivers to the app (SSE event) and Telegram once, the third sends nothing

#### Scenario: Cancel
- **WHEN** the user deletes a scheduled reminder, deletes it again, and its time comes
- **THEN** it is `cancelled` (`user`), the second delete is 409, nothing is sent

### Requirement: Quiet hours hold reminders until their end
Inside the quiet hours (`nudges.quiet_hours`, may cross midnight) a due reminder SHALL be `held` until their end, computed in the user's zone across DST changes, except an explicit reminder planned inside the quiet hours that is on time.

#### Scenario: Quiet hours
- **WHEN** reminders for 20:00 and 22:30 exist and the Mac sleeps from 19:00 to 22:31
- **THEN** the 22:30 one is delivered, the 20:00 one is held until 09:00 the next day and then delivered once, marked late, with «было на 1 декабря 20:00»

### Requirement: Missed reminders and restarts
Reminders SHALL be stored so that a stopped daemon or a sleeping Mac loses none: on the next tick a missed reminder SHALL be delivered once, marked `late`, when still relevant, and SHALL not be duplicated.

#### Scenario: Reminders survive a restart
- **WHEN** a reminder for 15:00 exists, the daemon stops before 15:00 and starts at 16:00
- **THEN** the first tick delivers it once, marked late

### Requirement: Action and follow-up reminders
While the module is on, next actions with a due time SHALL get a reminder at the time (`action_reminders: at_time`) or `action_lead_min` before (`before`), none with `off`; waiting items with a follow-up time SHALL get one at that time. Items with a due date only SHALL get none. A reminder whose item is done, moved or re-dated, or whose module is off by then, SHALL be cancelled (`changed`, `module_off`).

#### Scenario: Action reminders at the time or before
- **WHEN** an action is due today 15:00 and another has only a date; later the lead is 30 minutes and an action is due 17:00
- **THEN** one reminder is planned for 15:00 and delivered once («Пора: …»), and the 17:00 action is reminded at 16:30 («Через 30 мин: …»)

#### Scenario: Changed or done items are not reminded
- **WHEN** one action is completed and another is moved from 16:00 to 17:00 before their reminders are due
- **THEN** both old reminders are cancelled as `changed` and the 17:00 one is delivered

#### Scenario: Waiting follow-up
- **WHEN** a waiting item on Олег has a follow-up at 11:00
- **THEN** at 11:00 Telegram gets «Напоминание: Пора напомнить (Олег): …»

### Requirement: Quiet days and the daily limit fold nudges into the brief
On a quiet day, after `daily_limit` nudges delivered that local day, or when no channel but the brief is set, a nudge SHALL be `folded`; explicit reminders SHALL be delivered regardless. Folded reminders SHALL appear in the next brief under «Напоминания:» once and then be `briefed`.

#### Scenario: Daily limit folds into the next brief
- **WHEN** four actions and one explicit reminder are due at 15:00 on Tuesday with the limit 3, and the next morning's brief is built twice
- **THEN** three nudges and the explicit reminder are delivered, one nudge is folded (`daily_limit`); the first brief lists it and it becomes `briefed`, the second brief does not list it

#### Scenario: Weekends are brief-only
- **WHEN** on Saturday an action and an explicit reminder are due at 12:00
- **THEN** the explicit one is delivered and the action reminder is folded (`quiet_day`)

#### Scenario: Module-gated reminders stop with the module
- **WHEN** the module is turned off after an action reminder was planned
- **THEN** at its time it is cancelled (`module_off`) while an explicit reminder at the same time is delivered

### Requirement: Goal reminders
The job `goal_nudges` (part `goals`) SHALL run daily at 12:00 and plan one reminder per active stalled goal when its frequency (goal override, else `nudges.stalled_frequency`; `review_only` = none) is due since the last one. Code SHALL write the text and the model rephrase it in the effective tone, keeping the code text on a failed check. `GET|PUT /v1/goals/{id}/nudges` SHALL hold a goal's tone, frequency and channels; unknown values are refused (400).

#### Scenario: Goal reminders by frequency
- **WHEN** a goal has had no movement for 9 days, the frequency is `daily`, and later the goal's own frequency is `weekly`
- **THEN** one reminder «По цели «Полумарафон» 9 дн. без отметок…» is delivered on Thursday and one on Friday, none on Monday, one the next Friday; an override `hourly` is refused

#### Scenario: Goal reminder phrased in the tone
- **WHEN** the frequency is `review_only`, then `weekly` with tone `business` and a model
- **THEN** first no goal reminder is planned; then the model gets the business tone and the no-shame rule and its text is delivered

### Requirement: Reminder tool
The tool `reminder_add {text, when}` SHALL be offered whether or not the module is on, ask for approval with the reminder and the moment computed by code (and a note when it falls inside the quiet hours), refuse past moments before asking, and create the reminder on approval.

#### Scenario: Reminder tool shows the computed moment
- **WHEN** the tool is prepared with «позвонить Олегу», «завтра в 10» on 2026-12-01
- **THEN** the card says «Напомнить: позвонить Олегу» and «Когда: 2 декабря 10:00 («завтра в 10»)», a 23:00 time adds the quiet-hours note, «вчера» fails, and the call creates the reminder
