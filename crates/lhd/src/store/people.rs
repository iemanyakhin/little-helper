//! Capture proposals of people waiting for review in `lh.db` (change add-people-v0;
//! migration 0015). Accepted or rejected proposals are deleted. Deleted persons wait in
//! `people_trash` for the restore window (change people-delete; migration 0018).

use lh_proto::people::PeopleProposal;
use rusqlite::{OptionalExtension, params};

use super::{Db, Result, StoreError};

fn parse(s: String) -> Result<PeopleProposal> {
    serde_json::from_str(&s).map_err(|e| StoreError::Db(format!("people proposal: {e}")))
}

impl Db {
    pub fn insert_people_proposal(&self, p: &PeopleProposal) -> Result<()> {
        let body = serde_json::to_string(p).map_err(|e| StoreError::Db(e.to_string()))?;
        self.w().execute(
            "INSERT INTO people_proposals (id, body, created_at) VALUES (?1, ?2, ?3)",
            params![p.id, body, p.created_at],
        )?;
        Ok(())
    }

    /// Oldest first.
    pub fn people_proposals(&self) -> Result<Vec<PeopleProposal>> {
        let c = self.r();
        let mut st = c.prepare("SELECT body FROM people_proposals ORDER BY created_at, id")?;
        let rows: Vec<String> = st
            .query_map([], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        rows.into_iter().map(parse).collect()
    }

    pub fn people_proposal(&self, id: &str) -> Result<Option<PeopleProposal>> {
        let body: Option<String> = self
            .r()
            .query_row(
                "SELECT body FROM people_proposals WHERE id = ?1",
                [id],
                |r| r.get(0),
            )
            .optional()?;
        body.map(parse).transpose()
    }

    /// Whether it existed.
    pub fn delete_people_proposal(&self, id: &str) -> Result<bool> {
        Ok(self
            .w()
            .execute("DELETE FROM people_proposals WHERE id = ?1", [id])?
            > 0)
    }

    /// Put a deleted person's data into the trash (replaces an older entry of the same id).
    pub fn insert_people_trash(&self, id: &str, name: &str, body: &str) -> Result<(i64, String)> {
        let us = (self.clock)();
        let at = super::format_ts(us);
        self.w().execute(
            "INSERT OR REPLACE INTO people_trash (id, name, body, deleted_us, deleted_at) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![id, name, body, us, at],
        )?;
        Ok((us, at))
    }

    /// `(id, name, deleted_us, deleted_at)`, newest first.
    pub fn people_trash(&self) -> Result<Vec<(String, String, i64, String)>> {
        let c = self.r();
        let mut st = c.prepare(
            "SELECT id, name, deleted_us, deleted_at FROM people_trash ORDER BY deleted_us DESC, id",
        )?;
        let rows = st
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }

    /// Take a trash entry out: `(body, deleted_us)`, or None when there is none.
    pub fn take_people_trash(&self, id: &str) -> Result<Option<(String, i64)>> {
        let w = self.w();
        let row: Option<(String, i64)> = w
            .query_row(
                "SELECT body, deleted_us FROM people_trash WHERE id = ?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        if row.is_some() {
            w.execute("DELETE FROM people_trash WHERE id = ?1", [id])?;
        }
        Ok(row)
    }

    /// Drop trash entries deleted more than `age_us` ago; their ids.
    pub fn purge_people_trash(&self, age_us: i64) -> Result<Vec<String>> {
        let before = (self.clock)() - age_us;
        let w = self.w();
        let mut st = w.prepare("SELECT id FROM people_trash WHERE deleted_us <= ?1")?;
        let ids: Vec<String> = st
            .query_map([before], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        drop(st);
        w.execute("DELETE FROM people_trash WHERE deleted_us <= ?1", [before])?;
        Ok(ids)
    }

    /// Unlink waiting items from these entities (the items and their `waiting_on` stay);
    /// the `(item id, entity id)` pairs unlinked.
    pub fn unlink_waiting_person(&self, ids: &[String]) -> Result<Vec<(String, String)>> {
        let w = self.w();
        let mut out = Vec::new();
        for id in ids {
            let mut st = w.prepare("SELECT id FROM task_items WHERE waiting_person_id = ?1")?;
            let items: Vec<String> = st
                .query_map([id], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            drop(st);
            w.execute(
                "UPDATE task_items SET waiting_person_id = NULL WHERE waiting_person_id = ?1",
                [id],
            )?;
            out.extend(items.into_iter().map(|i| (i, id.clone())));
        }
        Ok(out)
    }

    /// Link waiting items back (restore); items deleted or relinked since are left alone.
    pub fn relink_waiting_person(&self, links: &[(String, String)]) -> Result<()> {
        let w = self.w();
        for (item, person) in links {
            w.execute(
                "UPDATE task_items SET waiting_person_id = ?2 WHERE id = ?1 AND waiting_person_id IS NULL",
                params![item, person],
            )?;
        }
        Ok(())
    }
}
