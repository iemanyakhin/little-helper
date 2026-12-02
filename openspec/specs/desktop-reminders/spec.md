# desktop-reminders Specification

## Purpose
Reminders in the desktop app: system notifications, the reminder list and «Напомнить» on items, goal reminders and their settings.

## Requirements

### Requirement: Reminders in the desktop app
The desktop app SHALL follow `/v1/reminders/events` for its whole life (reconnecting after the daemon restarts) and show each delivered reminder as a system notification (Tauri notification plugin) and an in-app toast; a late one SHALL say when it was due.

#### Scenario: Reminder event toast
- **WHEN** the daemon delivers a reminder marked late, due 10:00
- **THEN** the notification and the toast read «Напоминание» and «<text> (было на … 10:00)»

### Requirement: Reminder list and «Напомнить»
Today and Settings → «Цели и напоминания» SHALL list the upcoming reminders (`scheduled`, `held`, `folded`) soonest first with their state and «Отменить», and the delivered ones. Every next action row SHALL have «Напомнить»: the task title and the user's time phrase go to `POST /v1/reminders`, the daemon computes the moment and the toast shows it.

#### Scenario: Reminder list and cancel
- **WHEN** Today shows a scheduled and a held reminder and the user cancels the scheduled one, then sets «завтра в 10» on a next action
- **THEN** the held one comes first with «ждёт конца тихих часов», the cancelled one disappears, and `reminder_add` gets the task title and «завтра в 10»

### Requirement: Goal reminders and progress on the goal page
The goal page SHALL show «Напоминания: как в настройках / своё»; «своё» edits the goal's tone, frequency and channels and saves them with `PUT /v1/goals/{id}/nudges`, «как в настройках» saves an empty override. It SHALL show a progress chart card: the metric key result with the longest check-in history as a line, its target as a dashed line, with the values in the image's text alternative.

#### Scenario: Goal nudges
- **WHEN** the user picks «своё», a supportive tone, weekly frequency, adds Telegram and saves, then picks «как в настройках»
- **THEN** the app sends `{tone: supportive, frequency: weekly, channels: [app, brief, telegram]}` and then `{}`

#### Scenario: Progress chart card
- **WHEN** a goal's key result «Длинная пробежка» has check-ins 8, 10, 12 against a target of 21 km
- **THEN** the card reads «3 отметки · пунктир — цель» and its image is labelled «Длинная пробежка по отметкам: 8 → 10 → 12; цель — 21 км»

### Requirement: Goals and reminders settings
Settings SHALL have the prototype's sections the daemon supports: «Общие» (with `ui.language`), «Модули», «Цели и напоминания» (the `nudges.*` fields with a tone example), «Модели», «Telegram» (status only on request, pairing), «Память и бэкап» (`backup.enabled`, «Сделать копию сейчас») and «MCP» (`mcp.allow_propose`). Each change SHALL write only its key through the app's limited settings command; the daemon validates the value.

#### Scenario: Nudge settings
- **WHEN** the user picks the supportive tone, daily frequency, quiet hours from 22:30, a limit of 5, Sunday only as a quiet day and adds Telegram
- **THEN** the app writes exactly `nudges.tone`, `nudges.stalled_frequency`, `nudges.quiet_hours.from`, `nudges.daily_limit`, `nudges.quiet_days`, `nudges.channels` with those values and the tone example changes
