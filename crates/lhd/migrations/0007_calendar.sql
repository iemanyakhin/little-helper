-- add-calendar-read: calendar accounts and a cache of expanded occurrences (module
-- `productivity`; kept when the module is off). Passwords live in the secret store.
CREATE TABLE calendar_accounts (
    id          TEXT PRIMARY KEY,          -- UUIDv7
    kind        TEXT NOT NULL,             -- eventkit | caldav
    name        TEXT NOT NULL,
    url         TEXT,                      -- CalDAV URL as given
    username    TEXT,
    home_url    TEXT,                      -- CalDAV calendar home found at connect time
    created_at  TEXT NOT NULL,
    last_sync   TEXT,
    last_error  TEXT
);

CREATE TABLE calendar_calendars (
    id          TEXT PRIMARY KEY,          -- cal_ + hash(account id, source id)
    account_id  TEXT NOT NULL REFERENCES calendar_accounts(id) ON DELETE CASCADE,
    source_id   TEXT NOT NULL,             -- CalDAV collection URL, EventKit identifier
    name        TEXT NOT NULL,
    color       TEXT
);
CREATE INDEX calendar_calendars_account ON calendar_calendars (account_id);

CREATE TABLE calendar_events (
    account_id  TEXT NOT NULL REFERENCES calendar_accounts(id) ON DELETE CASCADE,
    calendar_id TEXT NOT NULL,
    uid         TEXT NOT NULL,
    instance    TEXT NOT NULL,
    title       TEXT NOT NULL,
    location    TEXT,
    all_day     INTEGER NOT NULL,
    start_us    INTEGER NOT NULL,          -- UTC microseconds (all-day: start of day in the zone at sync)
    end_us      INTEGER NOT NULL,
    start_date  TEXT,                      -- all-day: YYYY-MM-DD
    end_date    TEXT,                      -- all-day: exclusive
    tz          TEXT,
    status      TEXT NOT NULL,             -- confirmed | tentative | cancelled
    transparency TEXT,                     -- busy | free | NULL (unspecified)
    recurring   INTEGER NOT NULL
);
CREATE INDEX calendar_events_range ON calendar_events (account_id, start_us);

CREATE TABLE calendar_windows (
    account_id  TEXT NOT NULL REFERENCES calendar_accounts(id) ON DELETE CASCADE,
    start_us    INTEGER NOT NULL,
    end_us      INTEGER NOT NULL,
    synced_us   INTEGER NOT NULL
);
CREATE INDEX calendar_windows_account ON calendar_windows (account_id);
