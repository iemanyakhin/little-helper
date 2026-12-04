## Why

There was no way to delete a person (e2e work on 2026-12-04: the demo data could not create people because nothing could remove them). Deleting a contact is usually about privacy, so the person's data must leave memory and model context at once, not just the list.

## What Changes

- `DELETE /v1/people/{ref}[?now=true]` deletes the person and every entity merged into them. At once: facts about them are erased (every version, any scope), memory suggestions about them rejected, interactions with only them removed, interactions with other people kept without them, waiting items unlinked (the items and their `waiting_on` text stay).
- Unless `now`, the deleted data waits in a local trash (`lh.db` table `people_trash`, never in the memory graph, its search index or the git backup) for 7 days: `POST /v1/people/{id}/restore` brings everything back; `GET /v1/people/deleted` lists what can be restored; the trash is purged after the window (on the threads' purge schedule).
- CLI: `lh people rm <ref> [--now --yes] [--json]`, `lh people restore <id>`, `lh people deleted`.
- App: «Удалить» in the person page «…» menu with a confirmation that says what goes; the toast has «Отменить».

## Capabilities

### Modified Capabilities
- `people`: delete and restore a person.
- `cli-people`: `rm`, `restore`, `deleted`.
- `desktop-people`: «Удалить» with undo.

## Impact

`lh-proto` (`PersonDeleted`, `DeletedPeople`), `lhd` (`people::delete|restore|deleted|purge_deleted`, `spawn_purge`, migration 0018, store `people_trash`, `unlink_waiting_person`), `lh-cli` (`people.rs`), desktop (`person_delete`, `person_restore` commands; person page).
