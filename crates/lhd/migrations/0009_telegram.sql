-- add-telegram-bot: Telegram poller state (offset of getUpdates, the paired owner chat).
CREATE TABLE telegram_state (
    key         TEXT PRIMARY KEY,          -- offset | owner_chat_id | owner_name | paired_at
    value       TEXT NOT NULL,
    updated_at  TEXT NOT NULL
);
