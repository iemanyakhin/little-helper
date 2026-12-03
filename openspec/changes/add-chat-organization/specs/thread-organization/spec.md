## ADDED Requirements

### Requirement: Rename, pin and archive
`PATCH /v1/threads/{id}` SHALL also accept `title` (trimmed, non-empty, at most 200 characters; an empty title is 400 `invalid_request`), `pinned` (bool) and `archived` (bool). Archiving SHALL set `archived_at` and unpin the thread; `archived: false` SHALL clear it. A new user message in an archived thread SHALL bring it back from the archive. Threads SHALL report `pinned`, `archived_at`, `source` and `last_model` (the model of the latest turn).

#### Scenario: Rename, pin and archive
- **WHEN** a client renames a thread to «  Смета кухни  », pins it, then archives it
- **THEN** the title is «Смета кухни», the pinned thread is listed first, and after archiving it is unpinned, missing from the default list and listed with `archived=true`

#### Scenario: Writing in an archived thread brings it back
- **WHEN** the user posts a message to an archived thread
- **THEN** `archived_at` is cleared and `last_model` names the turn's model

### Requirement: Move between projects
`PATCH /v1/threads/{id}` with `workspace_id` SHALL move the thread to that workspace project, and `null` SHALL leave it without a project.

#### Scenario: Move between projects and filter
- **WHEN** a thread is moved from «Сайт студии» to «Ремонт» and another thread has no project
- **THEN** `?project=<Ремонт>` lists only the first, `?project=<Сайт студии>` is empty and `?project=none` lists the second

### Requirement: Listing with filters
`GET /v1/threads` SHALL list threads that are neither archived nor deleted, pinned first, then by last update, newest first. Query parameters SHALL narrow it: `project` (a workspace project id, or `none`), `archived=true` (only archived threads), `deleted=true` (only deleted threads not purged yet) and `q` (see «Search in titles and messages»).

#### Scenario: Default list
- **WHEN** one thread is pinned and another archived
- **THEN** the pinned thread comes first and the archived one is not listed

### Requirement: Search in titles and messages
With `q`, the list SHALL contain only threads where every word of `q` appears, ignoring case and treating `ё` as `е`, in the title or in a user or assistant message; each hit SHALL carry a `snippet` of about 80 characters around the first match in a message (none when only the title matched). The search SHALL respect the other filters (the archive is searched with `archived=true`).

#### Scenario: Search in titles and messages
- **WHEN** a thread's answer says «Новая смета дороже на 12%» and another thread is titled «Подарок маме»
- **THEN** `q=ДОРОЖЕ` finds the first with a snippet containing «дороже», `q=подарок` finds the second, and after archiving the second it is found only with `archived=true`

#### Scenario: Search folds case and ё
- **WHEN** a message says «Сравни ЁЛКИ и сосны для кухни»
- **THEN** `q=елки кухни` finds it and `q=елки подарок` does not

### Requirement: Soft delete and restore
`DELETE /v1/threads/{id}` SHALL stop a running turn, mark the thread deleted and answer `{id, deleted_at, purge_at}` where `purge_at` is `threads.keep_deleted_days` days after `deleted_at`. A deleted thread SHALL be 404 for reading, posting and organizing, and SHALL be missing from every list except `deleted=true`. `POST /v1/threads/{id}/restore` SHALL undo the delete and return the thread; an unknown or purged thread is 404.

#### Scenario: Delete and undo
- **WHEN** a client deletes a thread, then restores it
- **THEN** after the delete the thread is 404, missing from the list, listed with `deleted=true` and `purge_at` is 30 days after `deleted_at`; after the restore it is listed again

### Requirement: Soft delete and purge
The setting `threads.keep_deleted_days` (1–365, default 30) SHALL bound how long a deleted thread can be restored. The daemon SHALL purge threads deleted longer ago, with their journal and turns, a minute after start and every 6 hours. Events of a thread that is not deleted SHALL stay undeletable.

#### Scenario: Purge after the keep period
- **WHEN** a thread was deleted 31 days ago and another thread is live
- **THEN** a purge removes the first thread with its events and turns, deleting events of the live thread still fails, and its journal is intact

### Requirement: Telegram day threads
Threads made by the Telegram chat for a day SHALL have `source: telegram`; threads made before this change SHALL be recognized by the bot's stored day thread or by the title «Чат в Телеграме, …» / «Telegram, …».

#### Scenario: Telegram day threads
- **WHEN** the database has a thread «Чат в Телеграме, 2026-12-01» from before the change and the bot makes today's thread
- **THEN** both have `source: telegram` and a thread titled «План» has none

### Requirement: List updates
`GET /v1/threads/changes` SHALL stream server-sent events `threads_changed` with `{version, thread_id}` (version increasing) whenever a thread is created, renamed, pinned, archived, moved, deleted, restored or purged, and when a user or assistant message, an approval or the end of a turn is journaled. `/v1/health` SHALL list the feature `thread_organization`.

#### Scenario: List updates are announced
- **WHEN** a client follows `/v1/threads/changes` and another creates, pins and deletes a thread
- **THEN** it receives three `threads_changed` events with increasing versions naming that thread

#### Scenario: Health lists the feature
- **WHEN** a client reads `/v1/health`
- **THEN** `features` contains `thread_organization`
