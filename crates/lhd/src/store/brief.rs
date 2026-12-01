//! Scheduler jobs and stored briefs in `lh.db` (spec: daily-brief; migration 0008).

use lh_proto::brief::Brief;
use rusqlite::{OptionalExtension, params};

use super::{Db, Result, StoreError};

/// A persisted scheduler job.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobRow {
    pub id: String,
    pub schedule: String,
    pub next_run_us: i64,
    pub last_run_us: Option<i64>,
    pub last_status: Option<String>,
    pub last_error: Option<String>,
}

fn job(r: &rusqlite::Row<'_>) -> rusqlite::Result<JobRow> {
    Ok(JobRow {
        id: r.get(0)?,
        schedule: r.get(1)?,
        next_run_us: r.get(2)?,
        last_run_us: r.get(3)?,
        last_status: r.get(4)?,
        last_error: r.get(5)?,
    })
}

fn brief(r: &rusqlite::Row<'_>) -> rusqlite::Result<Brief> {
    let body: String = r.get(0)?;
    serde_json::from_str(&body).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(e))
    })
}

impl Db {
    pub fn job(&self, id: &str) -> Result<Option<JobRow>> {
        Ok(self
            .r()
            .query_row(
                "SELECT id, schedule, next_run_us, last_run_us, last_status, last_error FROM scheduler_jobs WHERE id = ?1",
                params![id],
                job,
            )
            .optional()?)
    }

    /// Insert or replace a job row.
    pub fn put_job(&self, j: &JobRow) -> Result<()> {
        let now = self.now();
        self.w().execute(
            "INSERT INTO scheduler_jobs (id, schedule, next_run_us, last_run_us, last_status, last_error, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT (id) DO UPDATE SET schedule = ?2, next_run_us = ?3, last_run_us = ?4,
                 last_status = ?5, last_error = ?6, updated_at = ?7",
            params![
                j.id,
                j.schedule,
                j.next_run_us,
                j.last_run_us,
                j.last_status,
                j.last_error,
                now
            ],
        )?;
        Ok(())
    }

    pub fn insert_brief(&self, b: &Brief) -> Result<()> {
        let body = serde_json::to_string(b).map_err(|e| StoreError::Db(e.to_string()))?;
        self.w().execute(
            "INSERT INTO briefs (id, date, created_at, body) VALUES (?1, ?2, ?3, ?4)",
            params![b.id, b.date, b.created_at, body],
        )?;
        Ok(())
    }

    pub fn get_brief(&self, id: &str) -> Result<Option<Brief>> {
        Ok(self
            .r()
            .query_row("SELECT body FROM briefs WHERE id = ?1", params![id], brief)
            .optional()?)
    }

    /// Newest first, optionally of one date.
    pub fn list_briefs(&self, date: Option<&str>, limit: usize) -> Result<Vec<Brief>> {
        let c = self.r();
        let mut st = c.prepare(
            "SELECT body FROM briefs WHERE (?1 IS NULL OR date = ?1)
             ORDER BY created_at DESC, id DESC LIMIT ?2",
        )?;
        let rows = st.query_map(params![date, limit as i64], brief)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}
