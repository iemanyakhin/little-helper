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

    /// Remove the owner; whether one was set.
    pub fn delete_telegram_owner(&self) -> Result<bool> {
        let n = self.w().execute(
            "DELETE FROM telegram_state WHERE key IN ('owner_chat_id', 'owner_name', 'paired_at')",
            [],
        )?;
        Ok(n > 0)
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
}
