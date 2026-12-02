# tasks-capture Specification

## Purpose
Capture into the Inbox without a model: storage, suggested dates from time rules, attachments, the Inbox API and events, capture with the module off and the agent capture tool.

## Requirements

### Requirement: Inbox storage
The daemon SHALL store captured items in `lh.db`, each with an id, the raw text exactly as captured, a source (channel and optional reference), a status (`inbox`, `processed` or `trashed`), creation and update times, references to attached files and a suggested date. Items SHALL survive a daemon restart.

#### Scenario: Item survives a restart
- **WHEN** an item is captured and the daemon is restarted on the same data directory
- **THEN** `GET /v1/inbox/{id}` returns the item with the same text, source and status `inbox`

### Requirement: Capture without a model
Capturing an item SHALL NOT call a language model or need the network, and SHALL store the item before the request returns. Over the local API a capture without attachments SHALL take less than 100 ms.

#### Scenario: Capture with no model configured
- **WHEN** no default model is set and a client posts `{"text": "купить подарок маме до пятницы"}` to `/v1/inbox`
- **THEN** the daemon answers 201 with the stored item, status `inbox`, and no model request is made

#### Scenario: Capture is fast
- **WHEN** a client captures ten short items one after another
- **THEN** the median request time is below 100 ms

### Requirement: Suggested date from rules
On capture the daemon SHALL resolve the first date expression the temporal rules find in the text against the moment of capture (user zone and preferences) into a suggested date with value, granularity, display text and phrase; an ambiguous phrase gives candidates and no value. Phrases the rules do not cover SHALL be recorded as uncovered, never sent to a model. The raw text SHALL stay unchanged. An edited text SHALL be resolved again against the original capture time.

#### Scenario: Weekday deadline
- **GIVEN** now is 2026-12-01T09:48 Europe/Moscow (Tuesday)
- **WHEN** the user captures "купить подарок маме до пятницы"
- **THEN** the item's suggested date is 2026-12-04, the phrase is "до пятницы" and the text is unchanged

#### Scenario: Time of day
- **GIVEN** now is 2026-12-01T09:48 Europe/Moscow
- **WHEN** the user captures "позвонить Олегу завтра в 10"
- **THEN** the suggested date is 2026-12-02T10:00:00+03:00 with granularity `datetime`

#### Scenario: No time phrase
- **WHEN** the user captures "идея: подкаст про GTD"
- **THEN** the item has no suggested date and nothing uncovered

#### Scenario: Uncovered phrase
- **WHEN** the user captures "созвониться часа через два"
- **THEN** the item has no suggested date, its uncovered phrase is recorded, and no model request is made

#### Scenario: Edit keeps the capture anchor
- **GIVEN** an item captured on 2026-12-01 (Tuesday)
- **WHEN** its text is changed on 2026-12-03 to "сделать завтра"
- **THEN** the suggested date is 2026-12-02

### Requirement: Inbox API
The daemon SHALL serve `POST /v1/inbox` (text, optional source channel and reference, optional attachments), `GET /v1/inbox` (items with status `inbox`, oldest first; `?status=processed|trashed|all`), `GET /v1/inbox/{id}`, `PATCH /v1/inbox/{id}` (text and/or status) and `DELETE /v1/inbox/{id}`. A capture SHALL have non-empty text or at least one attachment. Unknown ids SHALL give 404 `not_found`; invalid input SHALL give 400 `invalid_request`. Clients SHALL NOT set the channel `thread`.

#### Scenario: Create, list, update, delete
- **WHEN** a client creates two items, marks the first `processed`, and deletes the second
- **THEN** `GET /v1/inbox` is empty, `GET /v1/inbox?status=all` returns only the first with status `processed`, and `GET /v1/inbox/{second}` gives 404

#### Scenario: Empty capture refused
- **WHEN** a client posts `{"text": "   "}` without attachments
- **THEN** the daemon answers 400 `invalid_request` and stores nothing

#### Scenario: Forged thread channel refused
- **WHEN** a client posts an item with source channel `thread`
- **THEN** the daemon answers 400 `invalid_request`

### Requirement: Attachments copied into the data directory
Attachments sent with a capture SHALL be written under `modules/productivity/inbox/<item-id>/` in the data directory with safe file names (no path components, no leading dots, duplicates renamed), and listed on the item with name, size and path relative to the data directory. A capture with attachments SHALL be all or nothing. Deleting an item SHALL remove its attachment directory; trashing it SHALL keep the files.

#### Scenario: File attached
- **WHEN** a client captures "чек за ремонт" with an attachment `../чек.pdf`
- **THEN** the file is stored as `modules/productivity/inbox/<id>/чек.pdf` with the same bytes, and the item lists it

#### Scenario: Too large refused
- **WHEN** the attachments of one capture exceed 25 MiB in total
- **THEN** the daemon answers 400 (or 413 for an oversized body), and no item and no file is stored

#### Scenario: Delete removes files
- **WHEN** an item with an attachment is deleted
- **THEN** its attachment directory no longer exists

### Requirement: Inbox change events
`GET /v1/inbox/events` SHALL stream server-sent events `inbox_changed` with the change (`created`, `updated`, `deleted`), the item id and, unless deleted, the item, for every change made through the API, the CLI or the agent tool.

#### Scenario: Event after a capture
- **WHEN** a client listens on `/v1/inbox/events` and another client captures an item
- **THEN** the listener receives `inbox_changed` with change `created` and the item

### Requirement: Capture works with the module off
Capture over the API and the CLI SHALL work whether or not the `productivity` module is enabled. Items captured while it is off SHALL be kept with status `inbox` and SHALL be listed once it is enabled.

#### Scenario: Captured while off, listed when on
- **GIVEN** the productivity module is off
- **WHEN** the user captures an item, then enables the module
- **THEN** the capture succeeded and `GET /v1/inbox` lists the item

### Requirement: Agent capture tool
The tool `inbox_add {text}` SHALL belong to the `productivity` module, so it is offered to the model only while the module is on. It SHALL have risk `write` (the user approves the exact text, shown with the suggested date) and SHALL store the item with source channel `thread` and the thread id as reference.

#### Scenario: Tool hidden while off
- **WHEN** the productivity module is off and a turn starts
- **THEN** the model request does not list `inbox_add`

#### Scenario: Tool adds an approved item
- **GIVEN** the productivity module is on
- **WHEN** the model calls `inbox_add` with "позвонить Олегу насчёт договора" and the user approves
- **THEN** the Inbox has the item with channel `thread` and the thread id as reference
