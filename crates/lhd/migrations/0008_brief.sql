-- add-daily-brief: persistent scheduler jobs and stored daily briefs (module `productivity`;
-- kept when the module is off).
CREATE TABLE scheduler_jobs (
    id          TEXT PRIMARY KEY,          -- job id from the module registry, e.g. morning_brief
    schedule    TEXT NOT NULL,             -- what next_run_us was computed from: daily 09:00 Europe/Moscow
    next_run_us INTEGER NOT NULL,          -- next planned run, microseconds since the Unix epoch
    last_run_us INTEGER,
    last_status TEXT,                      -- ran | failed | skipped_missed | skipped_off
    last_error  TEXT,
    updated_at  TEXT NOT NULL
);

CREATE TABLE briefs (
    id          TEXT PRIMARY KEY,          -- UUIDv7
    date        TEXT NOT NULL,             -- YYYY-MM-DD in the user's zone
    created_at  TEXT NOT NULL,
    body        TEXT NOT NULL              -- the brief as JSON (lh_proto::brief::Brief)
);
CREATE INDEX briefs_date ON briefs (date, created_at);
