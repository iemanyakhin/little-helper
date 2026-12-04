-- add-gantt: planned start and confirmed dependencies of task items, project milestones, own
-- target dates of key results, dependencies the model proposed (shown dashed until confirmed).
-- add-reflection-sankey: rules that bind calendar meetings to projects.
ALTER TABLE task_items ADD COLUMN planned_start TEXT;                 -- YYYY-MM-DD
ALTER TABLE task_items ADD COLUMN blocked_by TEXT NOT NULL DEFAULT '[]'; -- JSON ids, confirmed
ALTER TABLE goal_key_results ADD COLUMN due_date TEXT;                -- YYYY-MM-DD

CREATE TABLE project_milestones (
    id          TEXT PRIMARY KEY,          -- UUIDv7
    project_id  TEXT NOT NULL REFERENCES task_projects (id) ON DELETE CASCADE,
    title       TEXT NOT NULL,
    date        TEXT NOT NULL,             -- YYYY-MM-DD
    done_at     TEXT,
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL
);
CREATE INDEX project_milestones_project ON project_milestones (project_id, date);

CREATE TABLE plan_link_proposals (
    task_id     TEXT NOT NULL REFERENCES task_items (id) ON DELETE CASCADE,
    blocked_by  TEXT NOT NULL REFERENCES task_items (id) ON DELETE CASCADE,
    reason      TEXT,
    created_at  TEXT NOT NULL,
    PRIMARY KEY (task_id, blocked_by)
);

CREATE TABLE meeting_rules (
    id          TEXT PRIMARY KEY,          -- UUIDv7
    kind        TEXT NOT NULL,             -- title | keyword | attendee | tag
    value       TEXT NOT NULL,             -- normalized (lower case, single spaces)
    project     TEXT NOT NULL,             -- ws:<workspace id> | tp:<task project id>
    created_at  TEXT NOT NULL,
    UNIQUE (kind, value)
);
