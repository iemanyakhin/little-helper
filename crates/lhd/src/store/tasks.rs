//! Task items, projects, clarify suggestions and correction examples in `lh.db`
//! (spec: tasks-clarify; migration 0005).

use lh_proto::{ClarifyFields, ClarifySuggestion, Project, SuggestedDate, TaskItem};
use rusqlite::{OptionalExtension, params};

use super::{Db, Result, StoreError};

/// Correction examples kept (oldest removed first).
pub const MAX_EXAMPLES: usize = 200;

const ITEM_COLS: &str = "id, title, notes, status, contexts, project_id, energy, estimate_min, due, waiting_on, inbox_id, created_at, updated_at, completed_at, defer_until, waiting_person_id, planned_start, blocked_by";
const PROJECT_COLS: &str = "id, outcome, status, created_at, updated_at, completed_at";

fn json_err(i: usize, e: serde_json::Error) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(i, rusqlite::types::Type::Text, Box::new(e))
}

fn to_json<T: serde::Serialize>(v: &T) -> Result<String> {
    serde_json::to_string(v).map_err(|e| StoreError::Db(e.to_string()))
}

fn date_col(r: &rusqlite::Row<'_>, i: usize) -> rusqlite::Result<Option<SuggestedDate>> {
    match r.get::<_, Option<String>>(i)? {
        Some(d) => Ok(Some(serde_json::from_str(&d).map_err(|e| json_err(i, e))?)),
        None => Ok(None),
    }
}

fn item_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<TaskItem> {
    let contexts: String = r.get(4)?;
    Ok(TaskItem {
        id: r.get(0)?,
        title: r.get(1)?,
        notes: r.get(2)?,
        status: r.get(3)?,
        contexts: serde_json::from_str(&contexts).map_err(|e| json_err(4, e))?,
        project_id: r.get(5)?,
        energy: r.get(6)?,
        estimate_min: r
            .get::<_, Option<i64>>(7)?
            .map(|n| n.clamp(0, u32::MAX as i64) as u32),
        due: date_col(r, 8)?,
        defer_until: date_col(r, 14)?,
        waiting_on: r.get(9)?,
        waiting_person_id: r.get(15)?,
        inbox_id: r.get(10)?,
        created_at: r.get(11)?,
        updated_at: r.get(12)?,
        completed_at: r.get(13)?,
        planned_start: r.get(16)?,
        blocked_by: {
            let b: String = r.get(17)?;
            serde_json::from_str(&b).map_err(|e| json_err(17, e))?
        },
    })
}

fn project_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Project> {
    Ok(Project {
        id: r.get(0)?,
        outcome: r.get(1)?,
        status: r.get(2)?,
        created_at: r.get(3)?,
        updated_at: r.get(4)?,
        completed_at: r.get(5)?,
    })
}

fn suggestion_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<ClarifySuggestion> {
    let s: String = r.get(0)?;
    serde_json::from_str(&s).map_err(|e| json_err(0, e))
}

/// A correction: the Inbox text, what the model proposed and what the user accepted.
#[derive(Debug, Clone, PartialEq)]
pub struct Example {
    pub text: String,
    pub suggested: ClarifyFields,
    pub accepted: ClarifyFields,
}

/// Everything one accept writes, applied in one transaction.
#[derive(Debug, Clone)]
pub struct AcceptPlan {
    pub inbox_id: String,
    /// `processed` or `trashed`.
    pub inbox_status: String,
    pub stamp: String,
    /// Projects created by the accept (one per new outcome).
    pub new_projects: Vec<Project>,
    /// One per part that is not trash (spec: tasks-clarify, "Accept all parts at once").
    pub items: Vec<TaskItem>,
    /// One per edited part.
    pub examples: Vec<Example>,
}

/// Insert or replace a project row.
fn put_project(c: &rusqlite::Connection, p: &Project) -> Result<()> {
    c.execute(
        &format!(
            "INSERT INTO task_projects ({PROJECT_COLS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT (id) DO UPDATE SET outcome = excluded.outcome, status = excluded.status,
             updated_at = excluded.updated_at, completed_at = excluded.completed_at"
        ),
        params![
            p.id,
            p.outcome,
            p.status,
            p.created_at,
            p.updated_at,
            p.completed_at
        ],
    )?;
    Ok(())
}

/// Insert or replace a task item row.
fn put_item(c: &rusqlite::Connection, it: &TaskItem) -> Result<()> {
    let due = it.due.as_ref().map(to_json).transpose()?;
    let defer = it.defer_until.as_ref().map(to_json).transpose()?;
    c.execute(
        &format!(
            "INSERT INTO task_items ({ITEM_COLS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18)
             ON CONFLICT (id) DO UPDATE SET title = excluded.title, notes = excluded.notes,
             status = excluded.status, contexts = excluded.contexts, project_id = excluded.project_id,
             energy = excluded.energy, estimate_min = excluded.estimate_min, due = excluded.due,
             waiting_on = excluded.waiting_on, updated_at = excluded.updated_at,
             completed_at = excluded.completed_at, defer_until = excluded.defer_until,
             waiting_person_id = excluded.waiting_person_id,
             planned_start = excluded.planned_start, blocked_by = excluded.blocked_by"
        ),
        params![
            it.id,
            it.title,
            it.notes,
            it.status,
            to_json(&it.contexts)?,
            it.project_id,
            it.energy,
            it.estimate_min,
            due,
            it.waiting_on,
            it.inbox_id,
            it.created_at,
            it.updated_at,
            it.completed_at,
            defer,
            it.waiting_person_id,
            it.planned_start,
            to_json(&it.blocked_by)?
        ],
    )?;
    Ok(())
}

impl Db {
    pub fn get_task(&self, id: &str) -> Result<Option<TaskItem>> {
        Ok(self
            .r()
            .query_row(
                &format!("SELECT {ITEM_COLS} FROM task_items WHERE id = ?1"),
                [id],
                item_row,
            )
            .optional()?)
    }

    pub fn get_project(&self, id: &str) -> Result<Option<Project>> {
        Ok(self
            .r()
            .query_row(
                &format!("SELECT {PROJECT_COLS} FROM task_projects WHERE id = ?1"),
                [id],
                project_row,
            )
            .optional()?)
    }

    /// Items of a project, oldest first.
    pub fn project_tasks(&self, project_id: &str) -> Result<Vec<TaskItem>> {
        let c = self.r();
        let mut st = c.prepare(&format!(
            "SELECT {ITEM_COLS} FROM task_items WHERE project_id = ?1 ORDER BY created_at, id"
        ))?;
        let rows = st.query_map([project_id], item_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Items with `waiting_person_id` filled from `waiting_on` by the person resolver (change
    /// add-people-v0: exact name or alias of exactly one person; kept when already set,
    /// cleared when `waiting_on` is empty).
    pub fn link_waiting(&self, items: &[TaskItem]) -> Vec<TaskItem> {
        items
            .iter()
            .map(|it| {
                let mut it = it.clone();
                match it.waiting_on.as_deref() {
                    None => it.waiting_person_id = None,
                    Some(w) if it.waiting_person_id.is_none() => {
                        it.waiting_person_id = self.resolve_person(w);
                    }
                    Some(_) => {}
                }
                it
            })
            .collect()
    }

    /// Write these projects, then these items (insert or replace), in one transaction.
    pub fn save_tasks(&self, projects: &[Project], items: &[TaskItem]) -> Result<()> {
        let items = self.link_waiting(items);
        let items = &items[..];
        let mut c = self.w();
        let tx = c.transaction()?;
        for p in projects {
            put_project(&tx, p)?;
        }
        for it in items {
            put_item(&tx, it)?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Delete a task item; whether it existed.
    pub fn delete_task(&self, id: &str) -> Result<bool> {
        Ok(self
            .w()
            .execute("DELETE FROM task_items WHERE id = ?1", [id])?
            > 0)
    }

    /// Delete a project (its items stay, without a project); whether it existed.
    pub fn delete_project(&self, id: &str) -> Result<bool> {
        Ok(self
            .w()
            .execute("DELETE FROM task_projects WHERE id = ?1", [id])?
            > 0)
    }

    pub fn put_suggestion(&self, s: &ClarifySuggestion) -> Result<()> {
        self.w().execute(
            "INSERT INTO clarify_suggestions (inbox_id, suggestion, created_at) VALUES (?1, ?2, ?3)
             ON CONFLICT (inbox_id) DO UPDATE SET suggestion = excluded.suggestion, created_at = excluded.created_at",
            params![s.inbox_id, to_json(s)?, s.created_at],
        )?;
        Ok(())
    }

    pub fn get_suggestion(&self, inbox_id: &str) -> Result<Option<ClarifySuggestion>> {
        Ok(self
            .r()
            .query_row(
                "SELECT suggestion FROM clarify_suggestions WHERE inbox_id = ?1",
                [inbox_id],
                suggestion_row,
            )
            .optional()?)
    }

    /// Remove a suggestion; whether there was one.
    pub fn delete_suggestion(&self, inbox_id: &str) -> Result<bool> {
        Ok(self.w().execute(
            "DELETE FROM clarify_suggestions WHERE inbox_id = ?1",
            [inbox_id],
        )? > 0)
    }

    /// Suggestions of items still in the Inbox, in capture order (stale ones included; the
    /// caller compares texts).
    pub fn list_suggestions(&self) -> Result<Vec<ClarifySuggestion>> {
        let c = self.r();
        let mut st = c.prepare(
            "SELECT s.suggestion FROM clarify_suggestions s JOIN inbox_items i ON i.id = s.inbox_id
             WHERE i.status = 'inbox' ORDER BY i.created_at, i.id",
        )?;
        let rows = st.query_map([], suggestion_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Task items with this status (all with `None`), oldest first.
    pub fn list_tasks(&self, status: Option<&str>) -> Result<Vec<TaskItem>> {
        let c = self.r();
        let mut st = c.prepare(&format!(
            "SELECT {ITEM_COLS} FROM task_items WHERE ?1 IS NULL OR status = ?1 ORDER BY created_at, id"
        ))?;
        let rows = st.query_map([status], item_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Projects with this status (all with `None`), oldest first.
    pub fn list_projects(&self, status: Option<&str>) -> Result<Vec<Project>> {
        let c = self.r();
        let mut st = c.prepare(&format!(
            "SELECT {PROJECT_COLS} FROM task_projects WHERE ?1 IS NULL OR status = ?1 ORDER BY created_at, id"
        ))?;
        let rows = st.query_map([status], project_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Contexts of open items (`next`, `waiting`), most used first.
    pub fn contexts_in_use(&self) -> Result<Vec<String>> {
        let c = self.r();
        let mut st =
            c.prepare("SELECT contexts FROM task_items WHERE status IN ('next', 'waiting')")?;
        let rows = st.query_map([], |r| r.get::<_, String>(0))?;
        let mut counts: Vec<(String, usize)> = Vec::new();
        for r in rows {
            let list: Vec<String> = serde_json::from_str(&r?).unwrap_or_default();
            for ctx in list {
                match counts.iter_mut().find(|(c, _)| *c == ctx) {
                    Some((_, n)) => *n += 1,
                    None => counts.push((ctx, 1)),
                }
            }
        }
        counts.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        Ok(counts.into_iter().map(|(c, _)| c).collect())
    }

    /// The `n` most recent correction examples, newest first.
    pub fn recent_examples(&self, n: usize) -> Result<Vec<Example>> {
        let c = self.r();
        let mut st = c.prepare(
            "SELECT text, suggested, final FROM clarify_examples ORDER BY created_at DESC, id DESC LIMIT ?1",
        )?;
        let rows = st.query_map([n as i64], |r| {
            let s: String = r.get(1)?;
            let f: String = r.get(2)?;
            Ok(Example {
                text: r.get(0)?,
                suggested: serde_json::from_str(&s).map_err(|e| json_err(1, e))?,
                accepted: serde_json::from_str(&f).map_err(|e| json_err(2, e))?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn count_examples(&self) -> Result<usize> {
        let n: i64 = self
            .r()
            .query_row("SELECT COUNT(*) FROM clarify_examples", [], |r| r.get(0))?;
        Ok(n as usize)
    }

    /// Apply an accept: the new project, the task item, the Inbox status, the example, and the
    /// removal of the suggestion. `false` (nothing written) when the Inbox item is no longer in
    /// the Inbox.
    pub fn apply_accept(&self, p: &AcceptPlan) -> Result<bool> {
        let linked = self.link_waiting(&p.items);
        let mut c = self.w();
        let tx = c.transaction()?;
        let n = tx.execute(
            "UPDATE inbox_items SET status = ?2, updated_at = ?3 WHERE id = ?1 AND status = 'inbox'",
            params![p.inbox_id, p.inbox_status, p.stamp],
        )?;
        if n == 0 {
            return Ok(false);
        }
        for pr in &p.new_projects {
            put_project(&tx, pr)?;
        }
        for it in &linked {
            put_item(&tx, it)?;
        }
        for ex in &p.examples {
            tx.execute(
                "INSERT INTO clarify_examples (id, text, suggested, final, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    uuid::Uuid::now_v7().to_string(),
                    ex.text,
                    to_json(&ex.suggested)?,
                    to_json(&ex.accepted)?,
                    p.stamp
                ],
            )?;
        }
        if !p.examples.is_empty() {
            tx.execute(
                "DELETE FROM clarify_examples WHERE id NOT IN
                 (SELECT id FROM clarify_examples ORDER BY created_at DESC, id DESC LIMIT ?1)",
                [MAX_EXAMPLES as i64],
            )?;
        }
        tx.execute(
            "DELETE FROM clarify_suggestions WHERE inbox_id = ?1",
            [&p.inbox_id],
        )?;
        tx.commit()?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::super::{DB_FILE, system_clock};
    use super::*;
    use lh_proto::{InboxItem, InboxSource};

    fn inbox(d: &Db, id: &str) {
        let now = d.stamp();
        d.insert_inbox(&InboxItem {
            id: id.into(),
            text: "t".into(),
            status: "inbox".into(),
            source: InboxSource {
                channel: "cli".into(),
                reference: None,
            },
            created_at: now.clone(),
            updated_at: now,
            attachments: vec![],
            suggested_due: None,
            uncovered: None,
        })
        .unwrap();
    }

    fn fields(kind: &str) -> ClarifyFields {
        ClarifyFields {
            kind: kind.into(),
            ..ClarifyFields::default()
        }
    }

    #[test]
    fn accept_is_one_transaction_and_examples_are_capped() {
        let t = tempfile::tempdir().unwrap();
        let d = Db::open(&t.path().join(DB_FILE), system_clock()).unwrap();
        inbox(&d, "a");
        let s = ClarifySuggestion {
            inbox_id: "a".into(),
            for_text: "t".into(),
            fields: fields("action"),
            two_minute: false,
            project_id: None,
            reason: None,
            warnings: vec![],
            rule_options: vec![],
            model: "m".into(),
            created_at: d.stamp(),
            parts: vec![],
            incomplete: false,
        };
        d.put_suggestion(&s).unwrap();
        d.put_suggestion(&s).unwrap();
        assert_eq!(d.list_suggestions().unwrap(), vec![s.clone()]);
        let now = d.stamp();
        let project = Project {
            id: "p".into(),
            outcome: "Ремонт".into(),
            status: "active".into(),
            created_at: now.clone(),
            updated_at: now.clone(),
            completed_at: None,
        };
        let item = TaskItem {
            id: "x".into(),
            title: "Позвонить".into(),
            notes: None,
            status: "next".into(),
            contexts: vec!["@телефон".into()],
            project_id: Some("p".into()),
            energy: Some("low".into()),
            estimate_min: Some(10),
            due: None,
            defer_until: None,
            waiting_on: None,
            waiting_person_id: None,
            inbox_id: Some("a".into()),
            created_at: now.clone(),
            updated_at: now.clone(),
            completed_at: None,
            planned_start: None,
            blocked_by: Vec::new(),
        };
        let plan = AcceptPlan {
            inbox_id: "a".into(),
            inbox_status: "processed".into(),
            stamp: now,
            new_projects: vec![project.clone()],
            items: vec![item.clone()],
            examples: vec![Example {
                text: "t".into(),
                suggested: fields("action"),
                accepted: fields("project"),
            }],
        };
        assert!(d.apply_accept(&plan).unwrap());
        // the item left the Inbox: a second accept writes nothing
        assert!(!d.apply_accept(&plan).unwrap());
        assert_eq!(d.list_tasks(Some("next")).unwrap(), vec![item]);
        assert_eq!(d.list_projects(None).unwrap(), vec![project]);
        assert_eq!(d.get_suggestion("a").unwrap(), None);
        assert_eq!(d.get_inbox("a").unwrap().unwrap().status, "processed");
        assert_eq!(d.contexts_in_use().unwrap(), ["@телефон"]);
        assert_eq!(d.recent_examples(5).unwrap().len(), 1);
        for i in 0..MAX_EXAMPLES + 3 {
            let id = format!("b{i}");
            inbox(&d, &id);
            let p = AcceptPlan {
                inbox_id: id,
                inbox_status: "trashed".into(),
                stamp: d.stamp(),
                new_projects: vec![],
                items: vec![],
                examples: plan.examples.clone(),
            };
            assert!(d.apply_accept(&p).unwrap());
        }
        assert_eq!(d.count_examples().unwrap(), MAX_EXAMPLES);
    }

    #[test]
    fn suggestion_removed_with_the_inbox_item() {
        let t = tempfile::tempdir().unwrap();
        let d = Db::open(&t.path().join(DB_FILE), system_clock()).unwrap();
        inbox(&d, "a");
        d.put_suggestion(&ClarifySuggestion {
            inbox_id: "a".into(),
            for_text: "t".into(),
            fields: fields("trash"),
            two_minute: false,
            project_id: None,
            reason: None,
            warnings: vec![],
            rule_options: vec![],
            model: "m".into(),
            created_at: d.stamp(),
            parts: vec![],
            incomplete: false,
        })
        .unwrap();
        assert!(d.delete_inbox("a").unwrap());
        assert_eq!(d.get_suggestion("a").unwrap(), None);
    }

    /// tasks-lists "Items from an earlier version": schema 5 → 6 keeps items and projects.
    #[test]
    fn items_from_an_earlier_version() {
        let t = tempfile::tempdir().unwrap();
        let p = t.path().join(DB_FILE);
        {
            let c = rusqlite::Connection::open(&p).unwrap();
            for sql in [
                include_str!("../../migrations/0001_threads.sql"),
                include_str!("../../migrations/0002_memory_candidates.sql"),
                include_str!("../../migrations/0003_mcp.sql"),
                include_str!("../../migrations/0004_inbox.sql"),
                include_str!("../../migrations/0005_tasks_clarify.sql"),
            ] {
                c.execute_batch(sql).unwrap();
            }
            c.pragma_update(None, "user_version", 5).unwrap();
            c.execute_batch(
                "INSERT INTO task_projects (id, outcome, status, created_at, updated_at)
                 VALUES ('p', 'Ремонт', 'active', '2026-12-01T00:00:00.000000Z', '2026-12-01T00:00:00.000000Z');
                 INSERT INTO task_items (id, title, status, contexts, project_id, due, created_at, updated_at)
                 VALUES ('x', 'Позвонить', 'next', '[\"@телефон\"]', 'p',
                         '{\"text\":\"в пятницу\",\"value\":\"2026-12-04\"}',
                         '2026-12-01T00:00:00.000000Z', '2026-12-01T00:00:00.000000Z');",
            )
            .unwrap();
        }
        let d = Db::open(&p, system_clock()).unwrap();
        let items = d.list_tasks(None).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].title, "Позвонить");
        assert_eq!(items[0].contexts, ["@телефон"]);
        assert_eq!(
            items[0].due.as_ref().unwrap().value.as_deref(),
            Some("2026-12-04")
        );
        assert_eq!(items[0].defer_until, None);
        let projects = d.list_projects(None).unwrap();
        assert_eq!(projects.len(), 1);
        assert_eq!(projects[0].outcome, "Ремонт");
        assert_eq!(projects[0].completed_at, None);
        // and the new columns are written
        let mut it = items[0].clone();
        it.defer_until = it.due.clone();
        d.save_tasks(&[], &[it.clone()]).unwrap();
        assert_eq!(d.get_task("x").unwrap(), Some(it));
        assert!(d.delete_project("p").unwrap());
        assert_eq!(d.get_task("x").unwrap().unwrap().project_id, None);
    }
}
