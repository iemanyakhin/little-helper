//! Reminders and goal reminder overrides in `lh.db` (spec: reminders; migration 0013).

use lh_proto::reminders::{GoalNudges, Reminder};
use rusqlite::{OptionalExtension, params};

use super::{Db, Result, StoreError};

/// A stored reminder with its scheduling columns.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReminderRow {
    pub reminder: Reminder,
    pub due_us: i64,
    pub next_us: i64,
    pub delivered_us: Option<i64>,
    pub dedupe: String,
}

fn json<T: serde::Serialize>(v: &T) -> Result<String> {
    serde_json::to_string(v).map_err(|e| StoreError::Db(e.to_string()))
}

fn parse<T: serde::de::DeserializeOwned>(s: &str, i: usize) -> rusqlite::Result<T> {
    serde_json::from_str(s).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(i, rusqlite::types::Type::Text, Box::new(e))
    })
}

const COLS: &str = "body, due_us, next_us, delivered_us, dedupe";

fn row(r: &rusqlite::Row<'_>) -> rusqlite::Result<ReminderRow> {
    let body: String = r.get(0)?;
    Ok(ReminderRow {
        reminder: parse(&body, 0)?,
        due_us: r.get(1)?,
        next_us: r.get(2)?,
        delivered_us: r.get(3)?,
        dedupe: r.get(4)?,
    })
}

impl Db {
    /// Insert a reminder unless one with the same dedupe key exists; whether it was inserted.
    pub fn insert_reminder(&self, r: &ReminderRow) -> Result<bool> {
        let body = json(&r.reminder)?;
        let n = self.w().execute(
            "INSERT OR IGNORE INTO reminders (id, kind, source_id, status, due_us, next_us, delivered_us, dedupe, created_at, body)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                r.reminder.id,
                r.reminder.kind,
                r.reminder.source_id,
                r.reminder.status,
                r.due_us,
                r.next_us,
                r.delivered_us,
                r.dedupe,
                r.reminder.created_at,
                body
            ],
        )?;
        Ok(n > 0)
    }

    /// Update status, attempt time, delivery time and body.
    pub fn update_reminder(&self, r: &ReminderRow) -> Result<()> {
        let body = json(&r.reminder)?;
        self.w().execute(
            "UPDATE reminders SET status = ?2, next_us = ?3, delivered_us = ?4, body = ?5 WHERE id = ?1",
            params![r.reminder.id, r.reminder.status, r.next_us, r.delivered_us, body],
        )?;
        Ok(())
    }

    pub fn get_reminder(&self, id: &str) -> Result<Option<ReminderRow>> {
        Ok(self
            .r()
            .query_row(
                &format!("SELECT {COLS} FROM reminders WHERE id = ?1"),
                params![id],
                row,
            )
            .optional()?)
    }

    /// Scheduled or held reminders whose next attempt is at or before `now_us`, oldest first.
    pub fn due_reminders(&self, now_us: i64) -> Result<Vec<ReminderRow>> {
        let c = self.r();
        let mut st = c.prepare(&format!(
            "SELECT {COLS} FROM reminders WHERE status IN ('scheduled', 'held') AND next_us <= ?1
             ORDER BY next_us, id"
        ))?;
        let v = st
            .query_map(params![now_us], row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(v)
    }

    /// Reminders of these statuses (all when empty), newest planned first.
    pub fn list_reminders(&self, statuses: &[&str], limit: usize) -> Result<Vec<ReminderRow>> {
        let c = self.r();
        let filter = if statuses.is_empty() {
            String::new()
        } else {
            let q: Vec<String> = statuses.iter().map(|s| format!("'{s}'")).collect();
            format!("WHERE status IN ({})", q.join(", "))
        };
        let mut st = c.prepare(&format!(
            "SELECT {COLS} FROM reminders {filter} ORDER BY due_us DESC, id DESC LIMIT ?1"
        ))?;
        let v = st
            .query_map(params![limit as i64], row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(v)
    }

    /// Nudges (not `explicit`) delivered in `[from_us, to_us)`.
    pub fn nudges_delivered(&self, from_us: i64, to_us: i64) -> Result<u32> {
        let n: i64 = self.r().query_row(
            "SELECT COUNT(*) FROM reminders WHERE kind != 'explicit' AND status = 'delivered'
             AND delivered_us >= ?1 AND delivered_us < ?2",
            params![from_us, to_us],
            |r| r.get(0),
        )?;
        Ok(n as u32)
    }

    /// When the newest reminder about this source was planned.
    pub fn last_reminder_due(&self, kind: &str, source_id: &str) -> Result<Option<i64>> {
        Ok(self.r().query_row(
            "SELECT MAX(due_us) FROM reminders WHERE kind = ?1 AND source_id = ?2",
            params![kind, source_id],
            |r| r.get::<_, Option<i64>>(0),
        )?)
    }

    pub fn goal_nudges(&self, goal_id: &str) -> Result<Option<GoalNudges>> {
        let body: Option<String> = self
            .r()
            .query_row(
                "SELECT body FROM goal_nudges WHERE goal_id = ?1",
                params![goal_id],
                |r| r.get(0),
            )
            .optional()?;
        match body {
            None => Ok(None),
            Some(b) => Ok(Some(
                serde_json::from_str(&b).map_err(|e| StoreError::Db(e.to_string()))?,
            )),
        }
    }

    pub fn put_goal_nudges(&self, goal_id: &str, g: &GoalNudges) -> Result<()> {
        let now = self.now();
        self.w().execute(
            "INSERT INTO goal_nudges (goal_id, body, updated_at) VALUES (?1, ?2, ?3)
             ON CONFLICT (goal_id) DO UPDATE SET body = ?2, updated_at = ?3",
            params![goal_id, json(g)?, now],
        )?;
        Ok(())
    }
}
