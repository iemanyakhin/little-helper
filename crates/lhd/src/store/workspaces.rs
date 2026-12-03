//! The registry of workspace projects, outcome links and thread links in `lh.db` (specs:
//! projects, workspace-links; migration 0014). `.lh/project.yaml` stays the source of truth;
//! these rows cache it and hold what is local to this machine.

use lh_proto::Thread;
use rusqlite::{OptionalExtension, params};

use super::{Db, Result, StoreError};

/// A registry row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceRow {
    pub id: String,
    pub name: String,
    pub path: String,
    pub template: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    pub last_opened_at: Option<String>,
    /// Pending post-create commands.
    pub post_create: Vec<String>,
}

const COLS: &str = "id, name, path, template, created_at, updated_at, last_opened_at, post_create";

fn row(r: &rusqlite::Row<'_>) -> rusqlite::Result<WorkspaceRow> {
    let pc: String = r.get(7)?;
    Ok(WorkspaceRow {
        id: r.get(0)?,
        name: r.get(1)?,
        path: r.get(2)?,
        template: r.get(3)?,
        created_at: r.get(4)?,
        updated_at: r.get(5)?,
        last_opened_at: r.get(6)?,
        post_create: serde_json::from_str(&pc).map_err(|e| {
            rusqlite::Error::FromSqlConversionFailure(7, rusqlite::types::Type::Text, Box::new(e))
        })?,
    })
}

fn json(v: &[String]) -> String {
    serde_json::to_string(v).expect("json")
}

impl Db {
    pub fn insert_workspace(&self, w: &WorkspaceRow) -> Result<()> {
        self.w().execute(
            &format!("INSERT INTO workspaces ({COLS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)"),
            params![
                w.id,
                w.name,
                w.path,
                w.template,
                w.created_at,
                w.updated_at,
                w.last_opened_at,
                json(&w.post_create)
            ],
        )?;
        Ok(())
    }

    pub fn get_workspace(&self, id: &str) -> Result<Option<WorkspaceRow>> {
        Ok(self
            .r()
            .query_row(
                &format!("SELECT {COLS} FROM workspaces WHERE id = ?1"),
                [id],
                row,
            )
            .optional()?)
    }

    pub fn workspace_by_path(&self, path: &str) -> Result<Option<WorkspaceRow>> {
        Ok(self
            .r()
            .query_row(
                &format!("SELECT {COLS} FROM workspaces WHERE path = ?1"),
                [path],
                row,
            )
            .optional()?)
    }

    /// Last opened first, then newest.
    pub fn list_workspaces(&self) -> Result<Vec<WorkspaceRow>> {
        let c = self.r();
        let mut st = c.prepare(&format!(
            "SELECT {COLS} FROM workspaces
             ORDER BY COALESCE(last_opened_at, created_at) DESC, id DESC"
        ))?;
        let rows = st.query_map([], row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn set_workspace_name(&self, id: &str, name: &str, now: &str) -> Result<()> {
        self.w().execute(
            "UPDATE workspaces SET name = ?2, updated_at = ?3 WHERE id = ?1",
            params![id, name, now],
        )?;
        Ok(())
    }

    pub fn set_workspace_opened(&self, id: &str, now: &str) -> Result<()> {
        self.w().execute(
            "UPDATE workspaces SET last_opened_at = ?2 WHERE id = ?1",
            params![id, now],
        )?;
        Ok(())
    }

    pub fn set_workspace_post_create(&self, id: &str, cmds: &[String]) -> Result<()> {
        self.w().execute(
            "UPDATE workspaces SET post_create = ?2 WHERE id = ?1",
            params![id, json(cmds)],
        )?;
        Ok(())
    }

    /// Remove from the registry (links and thread links go with it).
    pub fn delete_workspace(&self, id: &str) -> Result<bool> {
        Ok(self
            .w()
            .execute("DELETE FROM workspaces WHERE id = ?1", [id])?
            > 0)
    }

    /// Link an outcome (replacing its earlier link).
    pub fn link_outcome(&self, workspace_id: &str, project_id: &str, now: &str) -> Result<()> {
        self.w().execute(
            "INSERT INTO workspace_outcomes (project_id, workspace_id, linked_at) VALUES (?1, ?2, ?3)
             ON CONFLICT (project_id) DO UPDATE SET workspace_id = excluded.workspace_id,
             linked_at = excluded.linked_at",
            params![project_id, workspace_id, now],
        )?;
        Ok(())
    }

    pub fn unlink_outcome(&self, workspace_id: &str, project_id: &str) -> Result<bool> {
        Ok(self.w().execute(
            "DELETE FROM workspace_outcomes WHERE project_id = ?1 AND workspace_id = ?2",
            params![project_id, workspace_id],
        )? > 0)
    }

    /// Outcome ids linked to a workspace, oldest link first.
    pub fn workspace_outcomes(&self, workspace_id: &str) -> Result<Vec<String>> {
        let c = self.r();
        let mut st = c.prepare(
            "SELECT project_id FROM workspace_outcomes WHERE workspace_id = ?1
             ORDER BY linked_at, project_id",
        )?;
        let rows = st.query_map([workspace_id], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Every outcome link: `(project_id, workspace_id)`.
    pub fn outcome_links(&self) -> Result<Vec<(String, String)>> {
        let c = self.r();
        let mut st = c.prepare("SELECT project_id, workspace_id FROM workspace_outcomes")?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Link the thread to a workspace project (`None` clears). `Ok(false)`: unknown project.
    pub fn set_thread_workspace(
        &self,
        thread_id: &str,
        workspace_id: Option<&str>,
    ) -> Result<bool> {
        let c = self.w();
        if let Some(w) = workspace_id {
            let found: Option<String> = c
                .query_row("SELECT id FROM workspaces WHERE id = ?1", [w], |r| r.get(0))
                .optional()?;
            if found.is_none() {
                return Ok(false);
            }
        }
        let n = c.execute(
            "UPDATE threads SET workspace_id = ?2 WHERE id = ?1",
            params![thread_id, workspace_id],
        )?;
        if n == 0 {
            return Err(StoreError::NotFound(thread_id.to_string()));
        }
        Ok(true)
    }

    /// The effective project of a thread (spec: workspace-links): its own, else its outcome's.
    pub fn thread_workspace(&self, thread_id: &str) -> Result<Option<WorkspaceRow>> {
        let id: Option<String> = self
            .r()
            .query_row(
                "SELECT COALESCE(t.workspace_id, o.workspace_id) FROM threads t
                 LEFT JOIN workspace_outcomes o ON o.project_id = t.project_id
                 WHERE t.id = ?1",
                [thread_id],
                |r| r.get(0),
            )
            .optional()?
            .flatten();
        match id {
            Some(id) => self.get_workspace(&id),
            None => Ok(None),
        }
    }

    /// Threads linked to the workspace or to one of its outcomes, pinned first, then newest;
    /// archived and deleted threads are left out (change add-chat-organization).
    pub fn workspace_threads(&self, workspace_id: &str, limit: usize) -> Result<Vec<Thread>> {
        let c = self.r();
        let mut st = c.prepare(&format!(
            "SELECT {} FROM {} WHERE (t.workspace_id = ?1 OR t.project_id IN
             (SELECT project_id FROM workspace_outcomes WHERE workspace_id = ?1))
             AND t.archived_at IS NULL AND t.deleted_at IS NULL
             ORDER BY t.pinned DESC, t.updated_at DESC, t.id DESC LIMIT ?2",
            super::THREAD_COLS,
            super::THREAD_FROM
        ))?;
        let rows = st.query_map(params![workspace_id, limit as i64], super::row_thread)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}
