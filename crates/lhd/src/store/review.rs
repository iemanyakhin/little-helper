//! Weekly review sessions in `lh.db` (spec: weekly-review; migration 0012).

use lh_proto::review::Review;
use rusqlite::{OptionalExtension, params};

use super::{Db, Result, StoreError};

fn review(r: &rusqlite::Row<'_>) -> rusqlite::Result<Review> {
    let body: String = r.get(0)?;
    serde_json::from_str(&body).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(e))
    })
}

impl Db {
    /// Insert or replace a review.
    pub fn put_review(&self, v: &Review) -> Result<()> {
        let body = serde_json::to_string(v).map_err(|e| StoreError::Db(e.to_string()))?;
        self.w().execute(
            "INSERT INTO reviews (id, status, created_at, body) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (id) DO UPDATE SET status = ?2, body = ?4",
            params![v.id, v.status, v.created_at, body],
        )?;
        Ok(())
    }

    pub fn get_review(&self, id: &str) -> Result<Option<Review>> {
        Ok(self
            .r()
            .query_row(
                "SELECT body FROM reviews WHERE id = ?1",
                params![id],
                review,
            )
            .optional()?)
    }

    /// Newest first, optionally of one status.
    pub fn list_reviews(&self, status: Option<&str>, limit: usize) -> Result<Vec<Review>> {
        let c = self.r();
        let mut st = c.prepare(
            "SELECT body FROM reviews WHERE (?1 IS NULL OR status = ?1)
             ORDER BY created_at DESC, id DESC LIMIT ?2",
        )?;
        let rows = st
            .query_map(params![status, limit as i64], review)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }
}
