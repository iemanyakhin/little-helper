## 1. Daemon

- [x] 1.1 Migration 0018 `people_trash`; store `insert|take|purge_people_trash`, `unlink|relink_waiting_person`
- [x] 1.2 `People::delete|restore|deleted|purge_deleted`, `spawn_purge`; routes `DELETE /v1/people/{ref}`, `POST /v1/people/{id}/restore`, `GET /v1/people/deleted`
- [x] 1.3 Tests `people_delete::delete_a_person_erases_their_data_and_restore_within_the_window` («Delete a person erases their data», «Shared meetings and waiting items stay», «Restore within the window»), `delete_and_restore_with_the_relate_engine`, `delete_at_once_leaves_nothing_to_restore`, `restore_window_ends`, `delete_needs_one_person` («Delete needs one person»)

## 2. CLI

- [x] 2.1 `lh people rm|restore|deleted`; test `people::people_rm_and_restore` («Delete and restore a person»)

## 3. App

- [x] 3.1 Commands `person_delete`, `person_restore` (+ lh-desktop test `people_commands_against_the_daemon`)
- [x] 3.2 «Удалить» in the «…» menu, confirmation, toast with «Отменить»; vitest `people-page.test.tsx` «Delete a person with undo»
