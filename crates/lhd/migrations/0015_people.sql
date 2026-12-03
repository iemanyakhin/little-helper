-- add-people-v0: the person a waiting item waits on (resolved from `waiting_on`, which stays),
-- capture proposals waiting for review, and attendees of cached calendar occurrences.
ALTER TABLE task_items ADD COLUMN waiting_person_id TEXT;

CREATE TABLE people_proposals (
    id          TEXT PRIMARY KEY,          -- UUIDv7
    body        TEXT NOT NULL,             -- JSON lh_proto::people::PeopleProposal
    created_at  TEXT NOT NULL
);

ALTER TABLE calendar_events ADD COLUMN attendees TEXT;  -- JSON [{name, email}], NULL: unknown
