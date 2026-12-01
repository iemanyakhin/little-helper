-- add-memory-facts: review queue of extracted facts (spec: memory-review).
CREATE TABLE memory_candidates (
    id         TEXT PRIMARY KEY,
    text       TEXT NOT NULL,
    kind       TEXT NOT NULL,
    entities   TEXT NOT NULL, -- JSON array of names
    private    INTEGER NOT NULL DEFAULT 0,
    thread_id  TEXT NOT NULL,
    seq        INTEGER NOT NULL,
    replaces   TEXT,          -- id of the current fact it would supersede
    created_at TEXT NOT NULL
);
CREATE INDEX memory_candidates_created ON memory_candidates (created_at);
