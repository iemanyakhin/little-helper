## ADDED Requirements

### Requirement: Delete a person
`DELETE /v1/people/{ref}` SHALL delete the person and every entity merged into them. Facts about them SHALL be erased with every version in any scope, and pending memory suggestions about them rejected. The answer SHALL count the erased facts and the removed and detached interactions. Both memory engines SHALL behave the same.

#### Scenario: Delete a person erases their data
- **GIVEN** a person merged with another entity, two facts about them (one edited), a meeting with only them, a meeting with them and another person, and a waiting item on them
- **WHEN** the person is deleted
- **THEN** neither entity is found, both facts and the old version are gone from memory, the other person's fact stays, the shared meeting stays with the other person only, and the waiting item stays without its person link

### Requirement: Delete keeps other people's records
A delete SHALL remove interactions with only the deleted person and keep interactions with other people without them. Waiting items on the person SHALL stay, with their person link cleared.

#### Scenario: Shared meetings and waiting items stay
- **WHEN** the person of «Delete a person erases their data» is deleted
- **THEN** one interaction is removed, one is detached, and the waiting item keeps its `waiting_on` text

### Requirement: Delete needs one person
An unknown reference SHALL be 404 and an ambiguous one 409, and nothing SHALL be deleted.

#### Scenario: Delete needs one person
- **WHEN** an unknown name or a name shared by two people is deleted
- **THEN** the answers are 404 and 409 and nobody is deleted

### Requirement: Restore a deleted person
Unless deleted with `now=true`, a deleted person SHALL be restorable for 7 days with `POST /v1/people/{id}/restore`. A restore SHALL bring back the entities, every fact version, the removed interactions, the person in detached interactions that still exist, and the waiting links. `GET /v1/people/deleted` SHALL list what can be restored.

#### Scenario: Restore within the window
- **WHEN** the deleted person is restored on the same day
- **THEN** their page shows the merge, both facts and both meetings again, the shared meeting lists both people, the old fact version exists, the waiting item links to them, and a second restore is 404

### Requirement: Deleted data stays local and ends
The deleted data SHALL be kept only in the local store, outside memory, its index and the backup, and SHALL be purged after the window. After the window, after `now=true` and after a restore, a restore SHALL be 404.

#### Scenario: Delete at once leaves nothing to restore
- **WHEN** a person is deleted with `now=true`
- **THEN** the answer has no `restore_until`, the deleted list is empty and a restore is 404

#### Scenario: Restore window ends
- **WHEN** 6 days and then 8 days pass after a delete
- **THEN** the person is listed as deleted on day 6, not on day 8, and the restore on day 8 is 404
