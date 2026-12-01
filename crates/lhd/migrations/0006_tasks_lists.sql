-- add-tasks-lists: defer dates of task items and completion times of projects
-- (module `productivity`; kept when the module is off).
ALTER TABLE task_items ADD COLUMN defer_until TEXT;      -- JSON SuggestedDate, computed by code
ALTER TABLE task_projects ADD COLUMN completed_at TEXT;
