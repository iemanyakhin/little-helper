-- people-delete: a deleted person's data (entities, erased facts, interactions) kept locally
-- for the restore window, then purged. Never in the memory graph, its index or the backup.
CREATE TABLE people_trash (
    id          TEXT PRIMARY KEY,          -- the root entity id
    name        TEXT NOT NULL,
    body        TEXT NOT NULL,             -- JSON lhd::people::Trash
    deleted_us  INTEGER NOT NULL,          -- microseconds since the Unix epoch
    deleted_at  TEXT NOT NULL
);
