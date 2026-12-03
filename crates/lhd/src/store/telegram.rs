//! Telegram poller state in `lh.db` (spec: telegram-bot; migration 0009): the `getUpdates`
//! offset and the paired owner.

use rusqlite::{OptionalExtension, params};

use super::{Db, Result};

/// The paired owner chat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnerRow {
    pub chat_id: i64,
    pub name: String,
    pub paired_at: String,
}

impl Db {
    fn tg_get(&self, key: &str) -> Result<Option<String>> {
        Ok(self
            .r()
            .query_row(
                "SELECT value FROM telegram_state WHERE key = ?1",
                params![key],
                |r| r.get(0),
            )
            .optional()?)
    }

    fn tg_put(c: &rusqlite::Connection, key: &str, value: &str, now: &str) -> Result<()> {
        c.execute(
            "INSERT INTO telegram_state (key, value, updated_at) VALUES (?1, ?2, ?3)
             ON CONFLICT (key) DO UPDATE SET value = ?2, updated_at = ?3",
            params![key, value, now],
        )?;
        Ok(())
    }

    /// The next `getUpdates` offset (0 when none was stored).
    pub fn telegram_offset(&self) -> Result<i64> {
        Ok(self
            .tg_get("offset")?
            .and_then(|v| v.parse().ok())
            .unwrap_or(0))
    }

    pub fn set_telegram_offset(&self, offset: i64) -> Result<()> {
        let now = self.now();
        Self::tg_put(&self.w(), "offset", &offset.to_string(), &now)
    }

    pub fn telegram_owner(&self) -> Result<Option<OwnerRow>> {
        let Some(id) = self.tg_get("owner_chat_id")?.and_then(|v| v.parse().ok()) else {
            return Ok(None);
        };
        Ok(Some(OwnerRow {
            chat_id: id,
            name: self.tg_get("owner_name")?.unwrap_or_default(),
            paired_at: self.tg_get("paired_at")?.unwrap_or_default(),
        }))
    }

    /// Bind the owner (all three keys in one transaction).
    pub fn set_telegram_owner(&self, chat_id: i64, name: &str) -> Result<OwnerRow> {
        let now = self.now();
        let mut c = self.w();
        let tx = c.transaction()?;
        Self::tg_put(&tx, "owner_chat_id", &chat_id.to_string(), &now)?;
        Self::tg_put(&tx, "owner_name", name, &now)?;
        Self::tg_put(&tx, "paired_at", &now, &now)?;
        tx.commit()?;
        Ok(OwnerRow {
            chat_id,
            name: name.to_string(),
            paired_at: now,
        })
    }

    /// Remove the owner; whether one was set. The chat mode and the chat thread go with it
    /// (a new owner starts with captures).
    pub fn delete_telegram_owner(&self) -> Result<bool> {
        let mut c = self.w();
        let tx = c.transaction()?;
        let n = tx.execute(
            "DELETE FROM telegram_state WHERE key IN ('owner_chat_id', 'owner_name', 'paired_at')",
            [],
        )?;
        tx.execute(
            "DELETE FROM telegram_state WHERE key IN ('chat_mode', 'chat_thread')",
            [],
        )?;
        tx.commit()?;
        Ok(n > 0)
    }

    /// Chat mode (spec: telegram-chat): the owner's plain messages go to the assistant.
    pub fn telegram_chat_mode(&self) -> Result<bool> {
        Ok(self.tg_get("chat_mode")?.as_deref() == Some("on"))
    }

    pub fn set_telegram_chat_mode(&self, on: bool) -> Result<()> {
        let now = self.now();
        Self::tg_put(&self.w(), "chat_mode", if on { "on" } else { "off" }, &now)
    }

    /// The chat thread: `(local date, thread id)` of the day it was made for.
    pub fn telegram_chat_thread(&self) -> Result<Option<(String, String)>> {
        Ok(self.tg_get("chat_thread")?.and_then(|v| {
            v.split_once(' ')
                .map(|(d, id)| (d.to_string(), id.to_string()))
        }))
    }

    /// Remember today's chat thread and mark it as a Telegram thread.
    pub fn set_telegram_chat_thread(&self, date: &str, thread_id: &str) -> Result<()> {
        let now = self.now();
        self.w().execute(
            "UPDATE threads SET source = ?2 WHERE id = ?1",
            params![thread_id, lh_proto::THREAD_SOURCE_TELEGRAM],
        )?;
        Self::tg_put(
            &self.w(),
            "chat_thread",
            &format!("{date} {thread_id}"),
            &now,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offset_and_owner_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(&dir.path().join("lh.db"), crate::store::system_clock()).unwrap();
        assert_eq!(db.telegram_offset().unwrap(), 0);
        db.set_telegram_offset(42).unwrap();
        db.set_telegram_offset(43).unwrap();
        assert_eq!(db.telegram_offset().unwrap(), 43);
        assert!(db.telegram_owner().unwrap().is_none());
        db.set_telegram_owner(1001, "Игорь").unwrap();
        let o = db.telegram_owner().unwrap().unwrap();
        assert_eq!((o.chat_id, o.name.as_str()), (1001, "Игорь"));
        assert!(db.delete_telegram_owner().unwrap());
        assert!(db.telegram_owner().unwrap().is_none());
        assert!(!db.delete_telegram_owner().unwrap());
        assert_eq!(db.telegram_offset().unwrap(), 43);
    }

    #[test]
    fn chat_mode_and_thread_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(&dir.path().join("lh.db"), crate::store::system_clock()).unwrap();
        assert!(!db.telegram_chat_mode().unwrap());
        db.set_telegram_chat_mode(true).unwrap();
        assert!(db.telegram_chat_mode().unwrap());
        assert_eq!(db.telegram_chat_thread().unwrap(), None);
        db.set_telegram_chat_thread("2026-12-02", "t1").unwrap();
        assert_eq!(
            db.telegram_chat_thread().unwrap(),
            Some(("2026-12-02".into(), "t1".into()))
        );
        db.set_telegram_owner(1001, "Игорь").unwrap();
        db.delete_telegram_owner().unwrap();
        assert!(!db.telegram_chat_mode().unwrap(), "unpair resets the mode");
        assert_eq!(db.telegram_chat_thread().unwrap(), None);
    }
}
