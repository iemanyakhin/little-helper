-- add-chat-organization: pin, archive, soft delete (purged after `threads.keep_deleted_days`)
-- and the thread's origin (`telegram` for the bot's day threads).
ALTER TABLE threads ADD COLUMN pinned INTEGER NOT NULL DEFAULT 0;
ALTER TABLE threads ADD COLUMN archived_at TEXT;
ALTER TABLE threads ADD COLUMN deleted_at TEXT;
ALTER TABLE threads ADD COLUMN source TEXT;

-- Day threads of the Telegram chat made before this column existed: today's is in
-- telegram_state, older ones carry the localized title of `telegram.chat_thread_title`.
UPDATE threads SET source = 'telegram'
WHERE id IN (SELECT substr(value, instr(value, ' ') + 1) FROM telegram_state WHERE key = 'chat_thread')
   OR title LIKE 'Чат в Телеграме, %'
   OR title LIKE 'Telegram, %';

-- The journal stays append-only; only a purge of a thread deleted by the user removes it.
DROP TRIGGER events_no_delete;
CREATE TRIGGER events_no_delete BEFORE DELETE ON events
WHEN (SELECT deleted_at FROM threads WHERE id = OLD.thread_id) IS NULL
BEGIN SELECT RAISE(ABORT, 'events are append-only'); END;
