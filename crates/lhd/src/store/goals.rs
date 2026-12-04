//! Goals, key results, check-ins, analyses and reflections in `lh.db` (spec: goals;
//! migration 0011).

use lh_proto::goals::{Analysis, CheckIn, Goal, KeyResult, Reflection};
use rusqlite::{OptionalExtension, params};

use super::{Db, Result, StoreError};

const GOAL_COLS: &str = "id, title, level, area, framework, why, status, start_date, target, project_ids, next_action_id, if_then, review_rrule, created_at, updated_at, completed_at";
const KR_COLS: &str = "id, goal_id, kind, title, unit, start, target, current, done, position, created_at, updated_at, done_at, due_date";
const CHECKIN_COLS: &str = "id, goal_id, kr_id, value, done, date, note, created_at";
const ANALYSIS_COLS: &str = "id, goal_id, status, model, proposal, warnings, created_at";
const REFLECTION_COLS: &str =
    "id, goal_id, date, kind, answers, summary, model, warnings, created_at";

fn json_err(i: usize, e: serde_json::Error) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(i, rusqlite::types::Type::Text, Box::new(e))
}

fn to_json<T: serde::Serialize>(v: &T) -> Result<String> {
    serde_json::to_string(v).map_err(|e| StoreError::Db(e.to_string()))
}

fn from_json<T: serde::de::DeserializeOwned>(
    r: &rusqlite::Row<'_>,
    i: usize,
) -> rusqlite::Result<T> {
    let s: String = r.get(i)?;
    serde_json::from_str(&s).map_err(|e| json_err(i, e))
}

fn goal_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Goal> {
    let target: Option<String> = r.get(8)?;
    Ok(Goal {
        id: r.get(0)?,
        title: r.get(1)?,
        level: r.get(2)?,
        area: r.get(3)?,
        framework: r.get(4)?,
        why: r.get(5)?,
        status: r.get(6)?,
        start_date: r.get(7)?,
        target: match target {
            Some(t) => Some(serde_json::from_str(&t).map_err(|e| json_err(8, e))?),
            None => None,
        },
        project_ids: from_json(r, 9)?,
        next_action_id: r.get(10)?,
        if_then: from_json(r, 11)?,
        review_rrule: r.get(12)?,
        created_at: r.get(13)?,
        updated_at: r.get(14)?,
        completed_at: r.get(15)?,
    })
}

fn kr_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<KeyResult> {
    Ok(KeyResult {
        id: r.get(0)?,
        goal_id: r.get(1)?,
        kind: r.get(2)?,
        title: r.get(3)?,
        unit: r.get(4)?,
        start: r.get(5)?,
        target: r.get(6)?,
        current: r.get(7)?,
        done: r.get::<_, i64>(8)? != 0,
        position: r.get(9)?,
        created_at: r.get(10)?,
        updated_at: r.get(11)?,
        done_at: r.get(12)?,
        due_date: r.get(13)?,
    })
}

fn checkin_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<CheckIn> {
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
}

fn analysis_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Analysis> {
    Ok(Analysis {
        id: r.get(0)?,
        goal_id: r.get(1)?,
        status: r.get(2)?,
        model: r.get(3)?,
        proposal: from_json(r, 4)?,
        warnings: from_json(r, 5)?,
        created_at: r.get(6)?,
    })
}

fn reflection_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Reflection> {
    Ok(Reflection {
        id: r.get(0)?,
        goal_id: r.get(1)?,
        date: r.get(2)?,
        kind: r.get(3)?,
        answers: from_json(r, 4)?,
        summary: r.get(5)?,
        model: r.get(6)?,
        warnings: from_json(r, 7)?,
        created_at: r.get(8)?,
    })
}

fn put_goal(c: &rusqlite::Connection, g: &Goal) -> Result<()> {
    let target = g.target.as_ref().map(to_json).transpose()?;
    c.execute(
        &format!(
            "INSERT INTO goals ({GOAL_COLS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)
             ON CONFLICT (id) DO UPDATE SET title = excluded.title, level = excluded.level,
             area = excluded.area, framework = excluded.framework, why = excluded.why,
             status = excluded.status, start_date = excluded.start_date, target = excluded.target,
             project_ids = excluded.project_ids, next_action_id = excluded.next_action_id,
             if_then = excluded.if_then, review_rrule = excluded.review_rrule,
             updated_at = excluded.updated_at, completed_at = excluded.completed_at"
        ),
        params![
            g.id,
            g.title,
            g.level,
            g.area,
            g.framework,
            g.why,
            g.status,
            g.start_date,
            target,
            to_json(&g.project_ids)?,
            g.next_action_id,
            to_json(&g.if_then)?,
            g.review_rrule,
            g.created_at,
            g.updated_at,
            g.completed_at
        ],
    )?;
    Ok(())
}

fn put_kr(c: &rusqlite::Connection, k: &KeyResult) -> Result<()> {
    c.execute(
        &format!(
            "INSERT INTO goal_key_results ({KR_COLS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)
             ON CONFLICT (id) DO UPDATE SET kind = excluded.kind, title = excluded.title,
             unit = excluded.unit, start = excluded.start, target = excluded.target,
             current = excluded.current, done = excluded.done, position = excluded.position,
             updated_at = excluded.updated_at, done_at = excluded.done_at,
             due_date = excluded.due_date"
        ),
        params![
            k.id,
            k.goal_id,
            k.kind,
            k.title,
            k.unit,
            k.start,
            k.target,
            k.current,
            k.done as i64,
            k.position,
            k.created_at,
            k.updated_at,
            k.done_at,
            k.due_date
        ],
    )?;
    Ok(())
}

/// Everything one goal write changes, applied in one transaction.
#[derive(Debug, Clone, Default)]
pub struct GoalWrite {
    pub goal: Option<Goal>,
    pub key_results: Vec<KeyResult>,
    pub delete_key_results: Vec<String>,
    pub checkin: Option<CheckIn>,
    /// A check-in removed again (undo, change undoable-actions).
    pub delete_checkin: Option<String>,
    pub analysis: Option<Analysis>,
    pub reflection: Option<Reflection>,
}

impl Db {
    pub fn get_goal(&self, id: &str) -> Result<Option<Goal>> {
        Ok(self
            .r()
            .query_row(
                &format!("SELECT {GOAL_COLS} FROM goals WHERE id = ?1"),
                [id],
                goal_row,
            )
            .optional()?)
    }

    /// Goals, oldest first; `None` = every status.
    pub fn list_goals(&self, status: Option<&str>) -> Result<Vec<Goal>> {
        let c = self.r();
        let mut st = c.prepare(&format!(
            "SELECT {GOAL_COLS} FROM goals WHERE ?1 IS NULL OR status = ?1 ORDER BY created_at, id"
        ))?;
        let rows = st.query_map([status], goal_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn goal_key_results(&self, goal_id: &str) -> Result<Vec<KeyResult>> {
        let c = self.r();
        let mut st = c.prepare(&format!(
            "SELECT {KR_COLS} FROM goal_key_results WHERE goal_id = ?1 ORDER BY position, created_at"
        ))?;
        let rows = st.query_map([goal_id], kr_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Check-ins of a goal, oldest first.
    pub fn goal_checkins(&self, goal_id: &str) -> Result<Vec<CheckIn>> {
        let c = self.r();
        let mut st = c.prepare(&format!(
            "SELECT {CHECKIN_COLS} FROM goal_checkins WHERE goal_id = ?1 ORDER BY date, created_at"
        ))?;
        let rows = st.query_map([goal_id], checkin_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Analyses of a goal, newest first.
    pub fn goal_analyses(&self, goal_id: &str) -> Result<Vec<Analysis>> {
        let c = self.r();
        let mut st = c.prepare(&format!(
            "SELECT {ANALYSIS_COLS} FROM goal_analyses WHERE goal_id = ?1 ORDER BY created_at DESC"
        ))?;
        let rows = st.query_map([goal_id], analysis_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Reflections of a goal, newest first.
    pub fn goal_reflections(&self, goal_id: &str) -> Result<Vec<Reflection>> {
        let c = self.r();
        let mut st = c.prepare(&format!(
            "SELECT {REFLECTION_COLS} FROM goal_reflections WHERE goal_id = ?1 ORDER BY date DESC, created_at DESC"
        ))?;
        let rows = st.query_map([goal_id], reflection_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Apply a goal write in one transaction.
    pub fn write_goal(&self, w: &GoalWrite) -> Result<()> {
        let mut c = self.w();
        let tx = c.transaction()?;
        if let Some(g) = &w.goal {
            put_goal(&tx, g)?;
        }
        for id in &w.delete_key_results {
            tx.execute("DELETE FROM goal_key_results WHERE id = ?1", [id])?;
        }
        for k in &w.key_results {
            put_kr(&tx, k)?;
        }
        if let Some(ci) = &w.checkin {
            tx.execute(
                &format!(
                    "INSERT INTO goal_checkins ({CHECKIN_COLS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)"
                ),
                params![
                    ci.id,
                    ci.goal_id,
                    ci.kr_id,
                    ci.value,
                    ci.done.map(|d| d as i64),
                    ci.date,
                    ci.note,
                    ci.created_at
                ],
            )?;
        }
        if let Some(id) = &w.delete_checkin {
            tx.execute("DELETE FROM goal_checkins WHERE id = ?1", [id])?;
        }
        if let Some(a) = &w.analysis {
            tx.execute(
                &format!(
                    "INSERT INTO goal_analyses ({ANALYSIS_COLS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                     ON CONFLICT (id) DO UPDATE SET status = excluded.status"
                ),
                params![
                    a.id,
                    a.goal_id,
                    a.status,
                    a.model,
                    to_json(&a.proposal)?,
                    to_json(&a.warnings)?,
                    a.created_at
                ],
            )?;
        }
        if let Some(r) = &w.reflection {
            tx.execute(
                &format!(
                    "INSERT INTO goal_reflections ({REFLECTION_COLS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)"
                ),
                params![
                    r.id,
                    r.goal_id,
                    r.date,
                    r.kind,
                    to_json(&r.answers)?,
                    r.summary,
                    r.model,
                    to_json(&r.warnings)?,
                    r.created_at
                ],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Delete a goal and its children; whether it existed.
    pub fn delete_goal(&self, id: &str) -> Result<bool> {
        Ok(self.w().execute("DELETE FROM goals WHERE id = ?1", [id])? > 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn goal_round_trip_and_cascade() {
        let t = tempfile::tempdir().unwrap();
        let db = Db::open(&t.path().join("lh.db"), Arc::new(|| 1_000_000)).unwrap();
        let g = Goal {
            id: "g1".into(),
            title: "Бег".into(),
            level: "year".into(),
            area: "personal".into(),
            framework: "woop".into(),
            why: None,
            status: "active".into(),
            start_date: "2026-12-01".into(),
            target: None,
            project_ids: vec!["p1".into()],
            next_action_id: None,
            if_then: vec![],
            review_rrule: None,
            created_at: "a".into(),
            updated_at: "a".into(),
            completed_at: None,
        };
        let k = KeyResult {
            id: "k1".into(),
            goal_id: "g1".into(),
            kind: "metric".into(),
            title: "км".into(),
            unit: None,
            start: Some(0.0),
            target: Some(21.0),
            current: Some(3.0),
            done: false,
            position: 0,
            created_at: "a".into(),
            updated_at: "a".into(),
            done_at: None,
            due_date: None,
        };
        db.write_goal(&GoalWrite {
            goal: Some(g.clone()),
            key_results: vec![k.clone()],
            ..GoalWrite::default()
        })
        .unwrap();
        assert_eq!(db.get_goal("g1").unwrap(), Some(g));
        assert_eq!(db.goal_key_results("g1").unwrap(), vec![k]);
        assert!(db.delete_goal("g1").unwrap());
        assert!(db.goal_key_results("g1").unwrap().is_empty());
    }
}
