//! Undo log and project grants in `lh.db` (change undoable-actions; migration 0017).

use lh_proto::{ProjectGrant, UndoEntry};
use rusqlite::{OptionalExtension, params};

use super::{Db, Result, format_ts};

/// A new undo entry: what to store besides the generated id and times.
pub struct NewUndo {
    pub thread_id: String,
    pub turn_id: String,
    pub call_id: String,
    pub tool: String,
    pub summary: String,
    /// The inverse operation as JSON.
    pub op: String,
    /// How long the entry can be undone, in microseconds.
    pub window_us: i64,
}

const COLS: &str = "id, thread_id, turn_id, call_id, tool, summary, created_at, expires_at, undone_at, op, expires_us";

fn row(r: &rusqlite::Row<'_>) -> rusqlite::Result<(UndoEntry, String, i64)> {
    Ok((
        UndoEntry {
            id: r.get(0)?,
            thread_id: r.get(1)?,
            turn_id: r.get(2)?,
            call_id: r.get(3)?,
            tool: r.get(4)?,
            summary: r.get(5)?,
            created_at: r.get(6)?,
            expires_at: r.get(7)?,
            undone_at: r.get(8)?,
        },
        r.get(9)?,
        r.get(10)?,
    ))
}

impl Db {
    /// The store clock (tests set it), microseconds since the Unix epoch.
    pub fn clock_us(&self) -> i64 {
        (self.clock)()
    }

    /// Store an inverse operation; the entry with its id and expiry.
    pub fn insert_undo(&self, n: &NewUndo) -> Result<UndoEntry> {
        let id = uuid::Uuid::now_v7().to_string();
        let now = self.now();
        let expires_us = (self.clock)() + n.window_us;
        let expires_at = format_ts(expires_us);
        self.w().execute(
            "INSERT INTO undo_log (id, thread_id, turn_id, call_id, tool, summary, op, created_at, expires_us, expires_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                id,
                n.thread_id,
                n.turn_id,
                n.call_id,
                n.tool,
                n.summary,
                n.op,
                now,
                expires_us,
                expires_at
            ],
        )?;
        Ok(UndoEntry {
            id,
            thread_id: n.thread_id.clone(),
            turn_id: n.turn_id.clone(),
            call_id: n.call_id.clone(),
            tool: n.tool.clone(),
            summary: n.summary.clone(),
            created_at: now,
            expires_at,
            undone_at: None,
        })
    }

    /// An entry with its operation JSON and expiry (microseconds).
    pub fn get_undo(&self, id: &str) -> Result<Option<(UndoEntry, String, i64)>> {
        Ok(self
            .r()
            .query_row(
                &format!("SELECT {COLS} FROM undo_log WHERE id = ?1"),
                [id],
                row,
            )
            .optional()?)
    }

    /// Entries of a thread (all threads when `None`), newest first.
    pub fn list_undo(&self, thread_id: Option<&str>, limit: usize) -> Result<Vec<UndoEntry>> {
        let c = self.r();
        let mut st = c.prepare(&format!(
            "SELECT {COLS} FROM undo_log WHERE (?1 IS NULL OR thread_id = ?1)
             ORDER BY created_at DESC LIMIT ?2"
        ))?;
        let rows = st.query_map(params![thread_id, limit as i64], row)?;
        Ok(rows
            .collect::<rusqlite::Result<Vec<_>>>()?
            .into_iter()
            .map(|r| r.0)
            .collect())
    }

    /// Mark an entry undone unless it already is; whether it was marked now.
    pub fn mark_undone(&self, id: &str) -> Result<Option<String>> {
        let now = self.now();
        let n = self.w().execute(
            "UPDATE undo_log SET undone_at = ?2 WHERE id = ?1 AND undone_at IS NULL",
            params![id, now],
        )?;
        Ok((n > 0).then_some(now))
    }

    /// Drop entries that expired more than `keep_us` ago (their operations can no longer run).
    pub fn purge_undo(&self, keep_us: i64) -> Result<usize> {
        let cutoff = (self.clock)() - keep_us;
        Ok(self
            .w()
            .execute("DELETE FROM undo_log WHERE expires_us < ?1", [cutoff])?)
    }

    pub fn put_project_grant(&self, workspace_id: &str, tool: &str) -> Result<()> {
        let now = self.now();
        self.w().execute(
            "INSERT OR IGNORE INTO project_grants (workspace_id, tool, granted_at) VALUES (?1, ?2, ?3)",
            params![workspace_id, tool, now],
        )?;
        Ok(())
    }

    pub fn has_project_grant(&self, workspace_id: &str, tool: &str) -> Result<bool> {
        Ok(self
            .r()
            .query_row(
                "SELECT 1 FROM project_grants WHERE workspace_id = ?1 AND tool = ?2",
                [workspace_id, tool],
                |_| Ok(()),
            )
            .optional()?
            .is_some())
    }

    pub fn project_grants(&self, workspace_id: &str) -> Result<Vec<ProjectGrant>> {
        let c = self.r();
        let mut st = c.prepare(
            "SELECT workspace_id, tool, granted_at FROM project_grants WHERE workspace_id = ?1 ORDER BY granted_at",
        )?;
        let rows = st.query_map([workspace_id], |r| {
            Ok(ProjectGrant {
                workspace_id: r.get(0)?,
                tool: r.get(1)?,
                granted_at: r.get(2)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// Whether a grant existed and was removed.
    pub fn delete_project_grant(&self, workspace_id: &str, tool: &str) -> Result<bool> {
        Ok(self.w().execute(
            "DELETE FROM project_grants WHERE workspace_id = ?1 AND tool = ?2",
            [workspace_id, tool],
        )? > 0)
    }
}
