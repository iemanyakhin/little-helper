//! Capture proposals of people waiting for review in `lh.db` (change add-people-v0;
//! migration 0015). Accepted or rejected proposals are deleted.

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
}
