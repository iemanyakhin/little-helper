-- add-tasks-capture: Inbox items (module `productivity`; kept when the module is off).
CREATE TABLE inbox_items (
    id          TEXT PRIMARY KEY,          -- UUIDv7
    text        TEXT NOT NULL,             -- raw text as captured (or last edited)
    status      TEXT NOT NULL,             -- inbox | processed | trashed
    channel     TEXT NOT NULL,             -- cli | app | hotkey | telegram | api | thread
    source_ref  TEXT,                      -- thread id, Telegram message id, ...
    attachments TEXT NOT NULL DEFAULT '[]',-- JSON [{name, size, path}]
    suggested   TEXT,                      -- JSON SuggestedDate, resolved at capture time
    uncovered   TEXT,                      -- time phrase the rules do not cover
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL
);
CREATE INDEX inbox_items_status ON inbox_items (status, created_at);
