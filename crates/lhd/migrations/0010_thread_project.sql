-- add-composer-context: a thread may be linked to a task project and remember its model.
-- `project_id` points at task projects (outcomes) for now; workspace projects (Ф4) will
-- reuse the column (see the change's design).
ALTER TABLE threads ADD COLUMN project_id TEXT REFERENCES task_projects (id) ON DELETE SET NULL;
ALTER TABLE threads ADD COLUMN model TEXT;
