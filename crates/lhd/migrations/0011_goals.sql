-- add-goals: goals, key results, check-ins, analyses and reflections (module `productivity`,
-- part `goals`; kept when the module or part is off).
CREATE TABLE goals (
    id             TEXT PRIMARY KEY,      -- UUIDv7
    title          TEXT NOT NULL,
    level          TEXT NOT NULL,         -- life | year | quarter | project
    area           TEXT NOT NULL,         -- personal | work
    framework      TEXT NOT NULL,         -- project_planning | smart | okr | woop | twelve_week
    why            TEXT,
    status         TEXT NOT NULL,         -- active | paused | done | dropped
    start_date     TEXT NOT NULL,         -- YYYY-MM-DD in the user's zone
    target         TEXT,                  -- JSON SuggestedDate, computed by code
    project_ids    TEXT NOT NULL DEFAULT '[]', -- JSON [task project id] (no FK: skipped when gone)
    next_action_id TEXT,                  -- task item id (no FK)
    if_then        TEXT NOT NULL DEFAULT '[]', -- JSON [{if, then}]
    review_rrule   TEXT,                  -- overrides settings and framework
    created_at     TEXT NOT NULL,
    updated_at     TEXT NOT NULL,
    completed_at   TEXT
);
CREATE INDEX goals_status ON goals (status, created_at);

CREATE TABLE goal_key_results (
    id         TEXT PRIMARY KEY,
    goal_id    TEXT NOT NULL REFERENCES goals (id) ON DELETE CASCADE,
    kind       TEXT NOT NULL,             -- metric | milestone
    title      TEXT NOT NULL,
    unit       TEXT,
    start      REAL,
    target     REAL,
    current    REAL,
    done       INTEGER NOT NULL DEFAULT 0,
    position   INTEGER NOT NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    done_at    TEXT
);
CREATE INDEX goal_key_results_goal ON goal_key_results (goal_id, position);

CREATE TABLE goal_checkins (
    id         TEXT PRIMARY KEY,
    goal_id    TEXT NOT NULL REFERENCES goals (id) ON DELETE CASCADE,
    kr_id      TEXT REFERENCES goal_key_results (id) ON DELETE CASCADE,
    value      REAL,
    done       INTEGER,
    date       TEXT NOT NULL,             -- YYYY-MM-DD in the user's zone
    note       TEXT,
    created_at TEXT NOT NULL
);
CREATE INDEX goal_checkins_goal ON goal_checkins (goal_id, created_at);

CREATE TABLE goal_analyses (
    id         TEXT PRIMARY KEY,
    goal_id    TEXT NOT NULL REFERENCES goals (id) ON DELETE CASCADE,
    status     TEXT NOT NULL,             -- pending | accepted | rejected
    model      TEXT NOT NULL,
    proposal   TEXT NOT NULL,             -- JSON Proposal (validated by code)
    warnings   TEXT NOT NULL DEFAULT '[]',
    created_at TEXT NOT NULL
);
CREATE INDEX goal_analyses_goal ON goal_analyses (goal_id, created_at);

CREATE TABLE goal_reflections (
    id         TEXT PRIMARY KEY,
    goal_id    TEXT NOT NULL REFERENCES goals (id) ON DELETE CASCADE,
    date       TEXT NOT NULL,
    kind       TEXT NOT NULL,             -- scheduled | on_demand
    answers    TEXT NOT NULL,             -- JSON [{question, answer}]
    summary    TEXT,
    model      TEXT,
    warnings   TEXT NOT NULL DEFAULT '[]',
    created_at TEXT NOT NULL
);
CREATE INDEX goal_reflections_goal ON goal_reflections (goal_id, date);
