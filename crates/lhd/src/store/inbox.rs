//! Inbox rows in `lh.db` (spec: tasks-capture, "Inbox storage"; migration 0004).

use lh_proto::{InboxAttachment, InboxItem, InboxSource, SuggestedDate};
use rusqlite::{OptionalExtension, params};

use super::{Db, Result, StoreError};

const COLS: &str = "id, text, status, channel, source_ref, attachments, suggested, uncovered, created_at, updated_at";

fn json_err(i: usize, e: serde_json::Error) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(i, rusqlite::types::Type::Text, Box::new(e))
}

fn row(r: &rusqlite::Row<'_>) -> rusqlite::Result<InboxItem> {
    let attachments: String = r.get(5)?;
    let suggested: Option<String> = r.get(6)?;
    Ok(InboxItem {
        id: r.get(0)?,
        text: r.get(1)?,
        status: r.get(2)?,
        source: InboxSource {
            channel: r.get(3)?,
            reference: r.get(4)?,
        },
        attachments: serde_json::from_str::<Vec<InboxAttachment>>(&attachments)
            .map_err(|e| json_err(5, e))?,
        suggested_due: match suggested {
            Some(s) => Some(serde_json::from_str::<SuggestedDate>(&s).map_err(|e| json_err(6, e))?),
            None => None,
        },
        uncovered: r.get(7)?,
        created_at: r.get(8)?,
        updated_at: r.get(9)?,
    })
}

fn to_json<T: serde::Serialize>(v: &T) -> Result<String> {
    serde_json::to_string(v).map_err(|e| StoreError::Db(e.to_string()))
}

impl Db {
    /// A fresh timestamp in the stored format (strictly increasing within this process).
    pub fn stamp(&self) -> String {
        self.now()
    }

    /// Insert an item as given (id and times set by the caller).
    pub fn insert_inbox(&self, it: &InboxItem) -> Result<()> {
        let suggested = it.suggested_due.as_ref().map(to_json).transpose()?;
        self.w().execute(
            &format!(
                "INSERT INTO inbox_items ({COLS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)"
            ),
            params![
                it.id,
                it.text,
                it.status,
                it.source.channel,
                it.source.reference,
                to_json(&it.attachments)?,
                suggested,
                it.uncovered,
                it.created_at,
                it.updated_at
            ],
        )?;
        Ok(())
    }

    pub fn get_inbox(&self, id: &str) -> Result<Option<InboxItem>> {
        Ok(self
            .r()
            .query_row(
                &format!("SELECT {COLS} FROM inbox_items WHERE id = ?1"),
                [id],
                row,
            )
            .optional()?)
    }

    /// Items with this status (all with `None`), oldest first.
    pub fn list_inbox(&self, status: Option<&str>) -> Result<Vec<InboxItem>> {
        let c = self.r();
        let mut st = c.prepare(&format!(
            "SELECT {COLS} FROM inbox_items WHERE ?1 IS NULL OR status = ?1 ORDER BY created_at, id"
        ))?;
        let rows = st.query_map([status], row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Write text, status, suggestion and `updated_at` of an existing item; whether it existed.
    pub fn update_inbox(&self, it: &InboxItem) -> Result<bool> {
        let suggested = it.suggested_due.as_ref().map(to_json).transpose()?;
        Ok(self.w().execute(
            "UPDATE inbox_items SET text = ?2, status = ?3, suggested = ?4, uncovered = ?5, updated_at = ?6 WHERE id = ?1",
            params![it.id, it.text, it.status, suggested, it.uncovered, it.updated_at],
        )? > 0)
    }

    /// Remove an item; whether it existed.
    pub fn delete_inbox(&self, id: &str) -> Result<bool> {
        Ok(self
            .w()
            .execute("DELETE FROM inbox_items WHERE id = ?1", [id])?
            > 0)
    }
}

#[cfg(test)]
mod tests {
    use super::super::{DB_FILE, system_clock};
    use super::*;

    #[test]
    fn inbox_rows_round_trip() {
        let t = tempfile::tempdir().unwrap();
        let d = Db::open(&t.path().join(DB_FILE), system_clock()).unwrap();
        let now = d.stamp();
        let mut it = InboxItem {
            id: "a".into(),
            text: "купить молоко".into(),
            status: "inbox".into(),
            source: InboxSource {
                channel: "cli".into(),
                reference: None,
            },
            created_at: now.clone(),
            updated_at: now,
            attachments: vec![InboxAttachment {
                name: "x.pdf".into(),
                size: 3,
                path: "modules/productivity/inbox/a/x.pdf".into(),
            }],
            suggested_due: Some(SuggestedDate {
                text: "завтра".into(),
                value: Some("2026-12-02".into()),
                ..SuggestedDate::default()
            }),
            uncovered: None,
        };
        d.insert_inbox(&it).unwrap();
        assert_eq!(d.get_inbox("a").unwrap().as_ref(), Some(&it));
        it.status = "processed".into();
        it.suggested_due = None;
        assert!(d.update_inbox(&it).unwrap());
        assert_eq!(d.list_inbox(Some("inbox")).unwrap(), vec![]);
        assert_eq!(d.list_inbox(None).unwrap(), vec![it]);
        assert!(d.delete_inbox("a").unwrap());
        assert!(!d.delete_inbox("a").unwrap());
        assert!(d.get_inbox("a").unwrap().is_none());
    }
}
