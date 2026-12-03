-- undoable-actions: inverse operations of actions done without asking (or after an approval),
-- kept for a limited time; tools allowed in every conversation of a workspace project.
CREATE TABLE undo_log (
    id         TEXT PRIMARY KEY,          -- UUIDv7
    thread_id  TEXT NOT NULL,
    turn_id    TEXT NOT NULL,
    call_id    TEXT NOT NULL,
    tool       TEXT NOT NULL,
    summary    TEXT NOT NULL,             -- localized one line, «Добавил задачу „…“»
    op         TEXT NOT NULL,             -- JSON lhd::undo::UndoOp
    created_at TEXT NOT NULL,
    expires_us INTEGER NOT NULL,          -- microseconds since the Unix epoch
    expires_at TEXT NOT NULL,
    undone_at  TEXT
);
CREATE INDEX undo_log_thread ON undo_log (thread_id, created_at);

CREATE TABLE project_grants (
    workspace_id TEXT NOT NULL,
    tool         TEXT NOT NULL,
    granted_at   TEXT NOT NULL,
    PRIMARY KEY (workspace_id, tool)
);
