//! Project milestones, proposed dependencies (change add-gantt) and meeting rules plus the
//! activity reads of the flows (change add-reflection-sankey) in `lh.db` (migration 0019).

use lh_proto::goals::CheckIn;
use lh_proto::plan::{LinkProposal, MeetingRule, Milestone};
use rusqlite::{OptionalExtension, params};

use super::{Db, Result};

const MS_COLS: &str = "id, project_id, title, date, done_at, created_at, updated_at";

fn ms_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Milestone> {
    Ok(Milestone {
        id: r.get(0)?,
        project_id: r.get(1)?,
        title: r.get(2)?,
        date: r.get(3)?,
        done_at: r.get(4)?,
        created_at: r.get(5)?,
        updated_at: r.get(6)?,
    })
}

fn rule_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<MeetingRule> {
    Ok(MeetingRule {
        id: r.get(0)?,
        kind: r.get(1)?,
        value: r.get(2)?,
        project: r.get(3)?,
        created_at: r.get(4)?,
    })
}

/// One user message of a thread: its time and the thread's project links.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatActivity {
    pub thread_id: String,
    pub ts: String,
    pub workspace_id: Option<String>,
    pub project_id: Option<String>,
}

impl Db {
    pub fn put_milestone(&self, m: &Milestone) -> Result<()> {
        self.w().execute(
            &format!(
                "INSERT INTO project_milestones ({MS_COLS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                 ON CONFLICT (id) DO UPDATE SET title = excluded.title, date = excluded.date,
                 done_at = excluded.done_at, updated_at = excluded.updated_at"
            ),
            params![
                m.id,
                m.project_id,
                m.title,
                m.date,
                m.done_at,
                m.created_at,
                m.updated_at
            ],
        )?;
        Ok(())
    }

    pub fn get_milestone(&self, id: &str) -> Result<Option<Milestone>> {
        Ok(self
            .r()
            .query_row(
                &format!("SELECT {MS_COLS} FROM project_milestones WHERE id = ?1"),
                [id],
                ms_row,
            )
            .optional()?)
    }

    /// Milestones of a project, by date.
    pub fn project_milestones(&self, project_id: &str) -> Result<Vec<Milestone>> {
        let c = self.r();
        let mut st = c.prepare(&format!(
            "SELECT {MS_COLS} FROM project_milestones WHERE project_id = ?1 ORDER BY date, id"
        ))?;
        let rows = st.query_map([project_id], ms_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn delete_milestone(&self, id: &str) -> Result<bool> {
        Ok(self
            .w()
            .execute("DELETE FROM project_milestones WHERE id = ?1", [id])?
            > 0)
    }

    pub fn put_link_proposal(&self, p: &LinkProposal, now: &str) -> Result<()> {
        self.w().execute(
            "INSERT INTO plan_link_proposals (task_id, blocked_by, reason, created_at)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (task_id, blocked_by) DO UPDATE SET reason = excluded.reason",
            params![p.task_id, p.blocked_by, p.reason, now],
        )?;
        Ok(())
    }

    pub fn delete_link_proposal(&self, task_id: &str, blocked_by: &str) -> Result<bool> {
        Ok(self.w().execute(
            "DELETE FROM plan_link_proposals WHERE task_id = ?1 AND blocked_by = ?2",
            params![task_id, blocked_by],
        )? > 0)
    }

    /// Every proposed dependency, oldest first.
    pub fn link_proposals(&self) -> Result<Vec<LinkProposal>> {
        let c = self.r();
        let mut st = c.prepare(
            "SELECT task_id, blocked_by, reason FROM plan_link_proposals ORDER BY created_at",
        )?;
        let rows = st.query_map([], |r| {
            Ok(LinkProposal {
                task_id: r.get(0)?,
                blocked_by: r.get(1)?,
                reason: r.get(2)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Insert a rule, replacing the one with the same kind and value.
    pub fn put_meeting_rule(&self, r: &MeetingRule) -> Result<()> {
        self.w().execute(
            "INSERT INTO meeting_rules (id, kind, value, project, created_at) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT (kind, value) DO UPDATE SET project = excluded.project,
             created_at = excluded.created_at",
            params![r.id, r.kind, r.value, r.project, r.created_at],
        )?;
        Ok(())
    }

    pub fn meeting_rules(&self) -> Result<Vec<MeetingRule>> {
        let c = self.r();
        let mut st = c.prepare(
            "SELECT id, kind, value, project, created_at FROM meeting_rules ORDER BY created_at, id",
        )?;
        let rows = st.query_map([], rule_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn delete_meeting_rule(&self, id: &str) -> Result<bool> {
        Ok(self
            .w()
            .execute("DELETE FROM meeting_rules WHERE id = ?1", [id])?
            > 0)
    }

    /// User messages written in `[from, to)` (journal timestamps, UTC), in threads that are
    /// not deleted.
    pub fn chat_activity(&self, from: &str, to: &str) -> Result<Vec<ChatActivity>> {
        let c = self.r();
        let mut st = c.prepare(
            "SELECT e.thread_id, e.ts, t.workspace_id, t.project_id FROM events e
             JOIN threads t ON t.id = e.thread_id
             WHERE e.type = 'user_message' AND e.ts >= ?1 AND e.ts < ?2 AND t.deleted_at IS NULL
             ORDER BY e.ts",
        )?;
        let rows = st.query_map(params![from, to], |r| {
            Ok(ChatActivity {
                thread_id: r.get(0)?,
                ts: r.get(1)?,
                workspace_id: r.get(2)?,
                project_id: r.get(3)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The goal of a key result.
    pub fn key_result_goal(&self, kr_id: &str) -> Result<Option<String>> {
        Ok(self
            .r()
            .query_row(
                "SELECT goal_id FROM goal_key_results WHERE id = ?1",
                [kr_id],
                |r| r.get(0),
            )
            .optional()?)
    }

    /// Check-ins dated `from..=to` (`YYYY-MM-DD`), of every goal.
    pub fn checkins_between(&self, from: &str, to: &str) -> Result<Vec<CheckIn>> {
        let c = self.r();
        let mut st = c.prepare(
            "SELECT id, goal_id, kr_id, value, done, date, note, created_at FROM goal_checkins
             WHERE date >= ?1 AND date <= ?2 ORDER BY date, created_at",
        )?;
        let rows = st.query_map(params![from, to], |r| {
            Ok(CheckIn {
                id: r.get(0)?,
                goal_id: r.get(1)?,
                kr_id: r.get(2)?,
                value: r.get(3)?,
                done: r.get::<_, Option<i64>>(4)?.map(|d| d != 0),
                date: r.get(5)?,
                note: r.get(6)?,
                created_at: r.get(7)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn milestones_and_rules_round_trip() {
        let t = tempfile::tempdir().unwrap();
        let db = Db::open(&t.path().join("lh.db"), std::sync::Arc::new(|| 1_000_000)).unwrap();
        db.w()
            .execute(
                "INSERT INTO task_projects (id, outcome, status, created_at, updated_at)
                 VALUES ('p', 'Кухня', 'active', 'a', 'a')",
                [],
            )
            .unwrap();
        let m = Milestone {
            id: "m1".into(),
            project_id: "p".into(),
            title: "Замер".into(),
            date: "2026-12-10".into(),
            done_at: None,
            created_at: "a".into(),
            updated_at: "a".into(),
        };
        db.put_milestone(&m).unwrap();
        assert_eq!(db.project_milestones("p").unwrap(), vec![m.clone()]);
        assert_eq!(db.get_milestone("m1").unwrap(), Some(m));
        let r = MeetingRule {
            id: "r1".into(),
            kind: "title".into(),
            value: "планёрка".into(),
            project: "tp:p".into(),
            created_at: "a".into(),
        };
        db.put_meeting_rule(&r).unwrap();
        db.put_meeting_rule(&MeetingRule {
            id: "r2".into(),
            project: "ws:w".into(),
            ..r.clone()
        })
        .unwrap();
        let rules = db.meeting_rules().unwrap();
        assert_eq!(rules.len(), 1, "same kind and value replaces");
        assert_eq!(rules[0].project, "ws:w");
        assert!(db.delete_milestone("m1").unwrap());
    }
}
