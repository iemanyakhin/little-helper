-- add-tasks-clarify: task items, projects, clarify suggestions and correction examples
-- (module `productivity`; kept when the module is off).
CREATE TABLE task_projects (
    id          TEXT PRIMARY KEY,          -- UUIDv7
    outcome     TEXT NOT NULL,             -- desired outcome
    status      TEXT NOT NULL,             -- active | someday | done | dropped
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL
);
CREATE INDEX task_projects_status ON task_projects (status, created_at);

CREATE TABLE task_items (
    id           TEXT PRIMARY KEY,         -- UUIDv7
    title        TEXT NOT NULL,
    notes        TEXT,
    status       TEXT NOT NULL,            -- next | waiting | someday | reference | done | trashed
    contexts     TEXT NOT NULL DEFAULT '[]', -- JSON ["@телефон"]
    project_id   TEXT REFERENCES task_projects (id) ON DELETE SET NULL,
    energy       TEXT,                     -- low | medium | high
    estimate_min INTEGER,
    due          TEXT,                     -- JSON SuggestedDate, computed by code
    waiting_on   TEXT,
    inbox_id     TEXT,                     -- the Inbox item it came from (no FK: the item may be deleted)
    created_at   TEXT NOT NULL,
    updated_at   TEXT NOT NULL,
    completed_at TEXT
);
CREATE INDEX task_items_status ON task_items (status, created_at);
CREATE INDEX task_items_project ON task_items (project_id);

CREATE TABLE clarify_suggestions (
    inbox_id    TEXT PRIMARY KEY REFERENCES inbox_items (id) ON DELETE CASCADE,
    suggestion  TEXT NOT NULL,             -- JSON ClarifySuggestion
    created_at  TEXT NOT NULL
);

CREATE TABLE clarify_examples (
    id          TEXT PRIMARY KEY,          -- UUIDv7 (time-ordered)
    text        TEXT NOT NULL,             -- the Inbox text
    suggested   TEXT NOT NULL,             -- JSON ClarifyFields the model proposed
    final       TEXT NOT NULL,             -- JSON ClarifyFields the user accepted
    created_at  TEXT NOT NULL
);
