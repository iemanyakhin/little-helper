# settings Specification

## Purpose
The typed settings document (`settings.yaml`): changes over the API and by a confirmed phrase, hand edits preserved, change events and the nudge settings schema.

## Requirements

### Requirement: Typed settings document
`settings.yaml` SHALL follow one typed schema in which every missing key takes its default. `GET /v1/settings` SHALL return `default_model` and `values`, the effective settings document with all defaults filled in.

#### Scenario: Defaults filled in
- **WHEN** no `settings.yaml` exists and a client reads `/v1/settings`
- **THEN** `values` contains `modules.productivity.enabled = false`, `nudges.tone = "neutral"` and `agent.max_steps = 25`

### Requirement: Change settings over the API
`PATCH /v1/settings` SHALL take a JSON merge patch (RFC 7396) of the settings document, validate every key, type and value range before writing, and apply the change to the next use without a restart. `null` SHALL reset a key to its default. An invalid patch SHALL get 400 `invalid_request` naming the key and leave the file unchanged.

#### Scenario: Enable a module over the API
- **WHEN** a client patches `{"modules": {"productivity": {"enabled": true}}}`
- **THEN** `settings.yaml` contains `enabled: true` under `modules.productivity` and the response shows it

#### Scenario: Unknown key rejected
- **WHEN** a client patches `{"modules": {"productivity": {"enabeld": true}}}`
- **THEN** the response is 400 `invalid_request` naming `modules.productivity.enabeld` and the file is unchanged

#### Scenario: Invalid value rejected
- **WHEN** a client patches `{"nudges": {"tone": "angry"}}` or `{"agent": {"max_steps": 0}}`
- **THEN** the response is 400 `invalid_request` naming the key and the file is unchanged

#### Scenario: Reset to default
- **WHEN** `nudges.daily_limit` is 5 and a client patches `{"nudges": {"daily_limit": null}}`
- **THEN** the key is removed from `settings.yaml` and the effective value is 3

### Requirement: Hand edits preserved
Writing a change SHALL touch only the changed keys of `settings.yaml`: other keys, their order and comments SHALL stay as they were. When the file layout cannot be edited in place, the daemon SHALL rewrite the data without comments rather than fail. An existing file that is not valid YAML SHALL not be written. When a running daemon finds the file changed into something that does not parse, it SHALL keep using the last good settings (not the defaults) until the file is fixed.

#### Scenario: Comments kept
- **WHEN** `settings.yaml` has a comment and `agent.max_steps: 3`, and a client enables the productivity module
- **THEN** the comment and `max_steps: 3` are still in the file, unchanged

#### Scenario: Broken edit keeps the last good settings
- **WHEN** the daemon runs with `tools.fs.roots` set and the user saves `settings.yaml` with a YAML syntax error
- **THEN** the effective `tools.fs.roots` stays as it was and no `settings_changed` event is sent

### Requirement: Settings change events
Every applied change SHALL be published as a `settings_changed` event with the changed keys and the source (`api` or `file`) on `GET /v1/settings/events` (SSE); edits of the file SHALL be noticed within a few seconds. Keys the daemon reads only at start SHALL be listed in `restart_required` in the event and in the PATCH response.

#### Scenario: Event after a change over the API
- **WHEN** a client listens on `/v1/settings/events` and another client patches `nudges.tone`
- **THEN** the listener receives `settings_changed` with keys `["nudges.tone"]` and source `api`

#### Scenario: Event after a file edit
- **WHEN** a client listens on `/v1/settings/events` and the user edits `settings.yaml` to enable the productivity module
- **THEN** the listener receives `settings_changed` with key `modules.productivity.enabled` and source `file`

#### Scenario: Restart-required key reported
- **WHEN** a client patches `memory.engine` to `sqlite`
- **THEN** the response lists `memory.engine` in `restart_required`

### Requirement: Nudge settings schema
The `nudges` section SHALL hold the goal reminder settings with these defaults: tone `neutral` (`supportive`, `business`, `coach`), `stalled_after_days` 7, `stalled_frequency` `review_only`, `action_reminders` `at_time`, `channels` `[app, brief]`, `quiet_hours` 21:00–09:00, `quiet_days` `[sat, sun]`, `daily_limit` 3, `when_ignored` `nothing`, reflection cadence `framework`, format `short`.

#### Scenario: Nudge defaults
- **WHEN** no `nudges` section exists
- **THEN** the effective `nudges` values equal the listed defaults

#### Scenario: Invalid quiet hours rejected
- **WHEN** a client patches `{"nudges": {"quiet_hours": {"from": "25:00"}}}`
- **THEN** the response is 400 `invalid_request` naming `nudges.quiet_hours.from`

### Requirement: Settings change by a phrase
The agent SHALL have tools `settings_get` (read) and `settings_change` (write). `settings_change` SHALL always ask for approval, even after a thread-wide allow, showing each key with its old and new value and, for a module toggle, what turns on or off. It SHALL refuse keys under `tools`, `mcp`, `backup` and `memory.engine` without asking.

#### Scenario: Phrase enables the module after confirmation
- **WHEN** the model calls `settings_change` to set `modules.productivity.enabled` to true
- **THEN** an approval request shows `false → true` and the module's screens, and only after the user allows it does `settings.yaml` change

#### Scenario: Denied change not applied
- **WHEN** the user denies a `settings_change` approval
- **THEN** `settings.yaml` is unchanged

#### Scenario: Protected key refused
- **WHEN** the model calls `settings_change` for `tools.shell.network`
- **THEN** the call fails without an approval request and the file is unchanged

#### Scenario: Thread-wide allow does not skip confirmation
- **WHEN** the user answered `allow_thread` to a `settings_change` and the model calls it again
- **THEN** a new approval request is shown

### Requirement: Calendar refresh settings
The settings SHALL have `calendar.refresh_minutes` (default 2: CalDAV poll interval and cache freshness) and `calendar.eventkit_refresh_minutes` (default 15: EventKit cache freshness and fallback re-read), each an integer from 1 to 1440, changeable over `PATCH /v1/settings` without a restart.

#### Scenario: Calendar refresh over the API
- **WHEN** `{"calendar": {"refresh_minutes": 5}}` is patched, and then `{"calendar": {"refresh_minutes": 0}}`
- **THEN** the first is saved and read back as 5 with `eventkit_refresh_minutes` still 15, and the second is rejected as invalid naming `calendar.refresh_minutes`
