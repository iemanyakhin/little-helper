-- add-tasks-weekly-review: weekly review sessions with their steps, proposals and outcome
-- (module `productivity`, part `weekly_review`; kept when the module or part is off).
CREATE TABLE reviews (
    id         TEXT PRIMARY KEY,          -- UUIDv7
    status     TEXT NOT NULL,             -- open | done | abandoned
    created_at TEXT NOT NULL,
    body       TEXT NOT NULL              -- the review as JSON (lh_proto::review::Review)
);
CREATE INDEX reviews_created ON reviews (created_at);
