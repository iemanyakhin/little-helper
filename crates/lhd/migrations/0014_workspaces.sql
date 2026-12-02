-- add-projects / link-task-projects: the registry of workspace projects (folders with
-- .lh/project.yaml, the source of truth), links of task projects (outcomes) to them, and a
-- thread's direct project link.
CREATE TABLE workspaces (
    id              TEXT PRIMARY KEY,          -- id from .lh/project.yaml
    name            TEXT NOT NULL,
    path            TEXT NOT NULL UNIQUE,      -- absolute folder path
    template        TEXT,
    created_at      TEXT NOT NULL,
    updated_at      TEXT NOT NULL,
    last_opened_at  TEXT,
    post_create     TEXT NOT NULL DEFAULT '[]' -- JSON array of pending commands
);

CREATE TABLE workspace_outcomes (
    project_id    TEXT PRIMARY KEY REFERENCES task_projects (id) ON DELETE CASCADE,
    workspace_id  TEXT NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    linked_at     TEXT NOT NULL
);
CREATE INDEX workspace_outcomes_ws ON workspace_outcomes (workspace_id);

ALTER TABLE threads ADD COLUMN workspace_id TEXT REFERENCES workspaces (id) ON DELETE SET NULL;
