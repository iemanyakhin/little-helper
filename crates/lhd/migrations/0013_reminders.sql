-- add-reminders: explicit reminders and nudges (action times, follow-ups, goals without
-- movement), delivered by one policy; goal overrides of the reminder settings.
CREATE TABLE reminders (
    id           TEXT PRIMARY KEY,        -- UUIDv7
    kind         TEXT NOT NULL,           -- explicit | action | waiting | goal
    source_id    TEXT,                    -- task item or goal id (no FK)
    status       TEXT NOT NULL,           -- scheduled | held | delivered | folded | briefed | cancelled
    due_us       INTEGER NOT NULL,        -- planned moment, microseconds since the Unix epoch
    next_us      INTEGER NOT NULL,        -- next attempt (due, or the end of the quiet hours)
    delivered_us INTEGER,
    dedupe       TEXT NOT NULL UNIQUE,    -- one reminder per source and moment
    created_at   TEXT NOT NULL,
    body         TEXT NOT NULL            -- the reminder as JSON (lh_proto::reminders::Reminder)
);
CREATE INDEX reminders_next ON reminders (status, next_us);
CREATE INDEX reminders_delivered ON reminders (delivered_us);
CREATE INDEX reminders_source ON reminders (kind, source_id);

CREATE TABLE goal_nudges (
    goal_id    TEXT PRIMARY KEY,          -- no FK: kept until the goal is deleted by hand
    body       TEXT NOT NULL,             -- JSON lh_proto::reminders::GoalNudges
    updated_at TEXT NOT NULL
);
