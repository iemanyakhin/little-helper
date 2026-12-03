//! SQLite engine (design §3): tables `facts`, `entities`, `fact_entities`, `supersedes` in
//! `memory.db`. Used by tests and when `memory.engine: sqlite`.

use std::path::Path;
use std::sync::Mutex;

use rusqlite::{Connection, OptionalExtension, params};

use crate::lock::{self, StoreLock};
use crate::people::{Entity, EntityKind, Interaction, InteractionKind};
use crate::{Error, Fact, Filter, Kind, MemoryGraph, NewFact, Result, Source};

/// File name of the SQLite store inside `<data>/memory/`.
pub const FILE_NAME: &str = "memory.db";

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS facts (
    id TEXT PRIMARY KEY,
    text TEXT NOT NULL,
    kind TEXT NOT NULL,
    scope TEXT NOT NULL,
    valid_from TEXT NOT NULL,
    valid_to TEXT,
    recorded_at TEXT NOT NULL,
    source_thread TEXT,
    source_seq INTEGER,
    confidence REAL NOT NULL,
    private INTEGER NOT NULL DEFAULT 0,
    pinned INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS facts_current ON facts (valid_to);
CREATE TABLE IF NOT EXISTS entities (name TEXT PRIMARY KEY);
CREATE TABLE IF NOT EXISTS fact_entities (
    fact_id TEXT NOT NULL REFERENCES facts(id) ON DELETE CASCADE,
    entity TEXT NOT NULL REFERENCES entities(name),
    PRIMARY KEY (fact_id, entity)
);
CREATE INDEX IF NOT EXISTS fact_entities_entity ON fact_entities (entity);
CREATE TABLE IF NOT EXISTS supersedes (
    new_id TEXT NOT NULL REFERENCES facts(id) ON DELETE CASCADE,
    old_id TEXT NOT NULL REFERENCES facts(id) ON DELETE CASCADE,
    PRIMARY KEY (new_id, old_id)
);
CREATE INDEX IF NOT EXISTS supersedes_old ON supersedes (old_id);
CREATE TABLE IF NOT EXISTS entity_nodes (
    id TEXT PRIMARY KEY,
    kind TEXT NOT NULL,
    name TEXT NOT NULL,
    aliases TEXT NOT NULL,
    emails TEXT NOT NULL,
    private INTEGER NOT NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    merged_into TEXT,
    merged_at TEXT
);
CREATE TABLE IF NOT EXISTS interactions (
    id TEXT PRIMARY KEY,
    kind TEXT NOT NULL,
    date TEXT NOT NULL,
    note TEXT NOT NULL,
    source TEXT NOT NULL,
    private INTEGER NOT NULL,
    recorded_at TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS interaction_people (
    interaction_id TEXT NOT NULL REFERENCES interactions(id) ON DELETE CASCADE,
    entity_id TEXT NOT NULL,
    pos INTEGER NOT NULL,
    PRIMARY KEY (interaction_id, entity_id)
);
CREATE INDEX IF NOT EXISTS interaction_people_entity ON interaction_people (entity_id);
";

pub struct SqliteGraph {
    conn: Mutex<Connection>,
    _lock: StoreLock,
}

fn db(e: rusqlite::Error) -> Error {
    Error::Store(e.to_string())
}

const COLS: &str = "id, text, kind, scope, valid_from, valid_to, recorded_at, source_thread, \
    source_seq, confidence, private, pinned, \
    (SELECT old_id FROM supersedes WHERE new_id = facts.id LIMIT 1), \
    (SELECT new_id FROM supersedes WHERE old_id = facts.id LIMIT 1)";

fn row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Fact> {
    let kind: String = r.get(2)?;
    let thread: Option<String> = r.get(7)?;
    let seq: Option<i64> = r.get(8)?;
    Ok(Fact {
        id: r.get(0)?,
        text: r.get(1)?,
        kind: Kind::parse(&kind).unwrap_or(Kind::Other),
        entities: Vec::new(),
        scope: r.get(3)?,
        valid_from: r.get(4)?,
        valid_to: r.get(5)?,
        recorded_at: r.get(6)?,
        source: match thread {
            Some(thread_id) => Source::Thread {
                thread_id,
                seq: seq.unwrap_or(0) as u64,
            },
            None => Source::Manual,
        },
        confidence: r.get(9)?,
        private: r.get(10)?,
        pinned: r.get(11)?,
        supersedes: r.get(12)?,
        superseded_by: r.get(13)?,
    })
}

fn with_entities(c: &Connection, mut f: Fact) -> rusqlite::Result<Fact> {
    let mut st =
        c.prepare_cached("SELECT entity FROM fact_entities WHERE fact_id = ?1 ORDER BY entity")?;
    f.entities = st
        .query_map([&f.id], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(f)
}

fn get(c: &Connection, id: &str) -> rusqlite::Result<Option<Fact>> {
    let f = c
        .query_row(
            &format!("SELECT {COLS} FROM facts WHERE id = ?1"),
            [id],
            row,
        )
        .optional()?;
    f.map(|f| with_entities(c, f)).transpose()
}

fn insert(c: &Connection, f: &Fact) -> rusqlite::Result<()> {
    let (thread, seq) = match &f.source {
        Source::Manual => (None, None),
        Source::Thread { thread_id, seq } => (Some(thread_id.as_str()), Some(*seq as i64)),
    };
    c.execute(
        "INSERT INTO facts (id, text, kind, scope, valid_from, valid_to, recorded_at, \
         source_thread, source_seq, confidence, private, pinned) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
        params![
            f.id,
            f.text,
            f.kind.as_str(),
            f.scope,
            f.valid_from,
            f.valid_to,
            f.recorded_at,
            thread,
            seq,
            f.confidence,
            f.private,
            f.pinned
        ],
    )?;
    for e in &f.entities {
        c.execute("INSERT OR IGNORE INTO entities (name) VALUES (?1)", [e])?;
        c.execute(
            "INSERT OR IGNORE INTO fact_entities (fact_id, entity) VALUES (?1, ?2)",
            params![f.id, e],
        )?;
    }
    Ok(())
}

fn json_col<T: serde::de::DeserializeOwned>(
    r: &rusqlite::Row<'_>,
    i: usize,
) -> rusqlite::Result<T> {
    let t: String = r.get(i)?;
    serde_json::from_str(&t).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(i, rusqlite::types::Type::Text, Box::new(e))
    })
}

fn to_json<T: serde::Serialize>(v: &T) -> rusqlite::Result<String> {
    serde_json::to_string(v).map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))
}

fn entity_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Entity> {
    let kind: String = r.get(1)?;
    Ok(Entity {
        id: r.get(0)?,
        kind: EntityKind::parse(&kind).unwrap_or(EntityKind::Topic),
        name: r.get(2)?,
        aliases: json_col(r, 3)?,
        emails: json_col(r, 4)?,
        private: r.get(5)?,
        created_at: r.get(6)?,
        updated_at: r.get(7)?,
        merged_into: r.get(8)?,
        merged_at: r.get(9)?,
    })
}

fn interaction_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Interaction> {
    let kind: String = r.get(1)?;
    let people: Option<String> = r.get(7)?;
    Ok(Interaction {
        id: r.get(0)?,
        kind: InteractionKind::parse(&kind).unwrap_or(InteractionKind::Conversation),
        date: r.get(2)?,
        note: r.get(3)?,
        source: json_col(r, 4)?,
        private: r.get(5)?,
        recorded_at: r.get(6)?,
        people: people
            .unwrap_or_default()
            .split(',')
            .filter(|p| !p.is_empty())
            .map(str::to_string)
            .collect(),
    })
}

impl SqliteGraph {
    /// Open (creating) `path`, taking the store lock first.
    pub fn open(path: &Path) -> Result<SqliteGraph> {
        let lock = lock::acquire(path)?;
        let c = Connection::open(path).map_err(db)?;
        c.busy_timeout(std::time::Duration::from_secs(5))
            .map_err(db)?;
        c.pragma_update(None, "journal_mode", "WAL").map_err(db)?;
        // FULL: an acknowledged write survives a crash or power loss (spec: Durability).
        c.pragma_update(None, "synchronous", "FULL").map_err(db)?;
        c.pragma_update(None, "foreign_keys", "ON").map_err(db)?;
        c.execute_batch(SCHEMA).map_err(db)?;
        Ok(SqliteGraph {
            conn: Mutex::new(c),
            _lock: lock,
        })
    }

    fn c(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.conn.lock().expect("memory db")
    }
}

impl MemoryGraph for SqliteGraph {
    fn engine(&self) -> &'static str {
        "sqlite"
    }

    fn add(&self, f: NewFact, now: &str) -> Result<Fact> {
        let f = f.validated()?.into_fact(crate::new_id(), now);
        let mut c = self.c();
        let tx = c.transaction().map_err(db)?;
        insert(&tx, &f).map_err(db)?;
        tx.commit().map_err(db)?;
        Ok(f)
    }

    fn get(&self, id: &str) -> Result<Option<Fact>> {
        get(&self.c(), id).map_err(db)
    }

    fn list(&self, filter: &Filter) -> Result<Vec<Fact>> {
        let c = self.c();
        let (sql, arg): (String, Option<&str>) = match (&filter.as_of, filter.include_history) {
            (Some(t), _) => (
                format!(
                    "SELECT {COLS} FROM facts WHERE valid_from <= ?1 AND (valid_to IS NULL OR valid_to > ?1)"
                ),
                Some(t.as_str()),
            ),
            (None, false) => (
                format!("SELECT {COLS} FROM facts WHERE valid_to IS NULL"),
                None,
            ),
            (None, true) => (format!("SELECT {COLS} FROM facts"), None),
        };
        let mut st = c.prepare(&sql).map_err(db)?;
        let rows: Vec<Fact> = match arg {
            Some(a) => st.query_map([a], row),
            None => st.query_map([], row),
        }
        .map_err(db)?
        .collect::<rusqlite::Result<_>>()
        .map_err(db)?;
        let facts = rows
            .into_iter()
            .map(|f| with_entities(&c, f))
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(db)?;
        Ok(filter.apply(facts))
    }

    fn supersede(&self, old: &str, new: NewFact, now: &str) -> Result<Fact> {
        let new = new.validated()?;
        let mut c = self.c();
        let tx = c.transaction().map_err(db)?;
        let o = get(&tx, old)
            .map_err(db)?
            .ok_or_else(|| Error::NotFound(old.into()))?;
        if !o.is_current() {
            return Err(Error::NotCurrent(old.into()));
        }
        let mut f = new.into_fact(crate::new_id(), now);
        // an edit never moves a fact to another scope
        f.scope = o.scope.clone();
        tx.execute(
            "UPDATE facts SET valid_to = ?2 WHERE id = ?1",
            params![old, now],
        )
        .map_err(db)?;
        insert(&tx, &f).map_err(db)?;
        tx.execute(
            "INSERT INTO supersedes (new_id, old_id) VALUES (?1, ?2)",
            params![f.id, old],
        )
        .map_err(db)?;
        tx.commit().map_err(db)?;
        f.supersedes = Some(old.into());
        Ok(f)
    }

    fn end(&self, id: &str, now: &str) -> Result<Fact> {
        let c = self.c();
        let f = get(&c, id)
            .map_err(db)?
            .ok_or_else(|| Error::NotFound(id.into()))?;
        if !f.is_current() {
            return Err(Error::NotCurrent(id.into()));
        }
        c.execute(
            "UPDATE facts SET valid_to = ?2 WHERE id = ?1",
            params![id, now],
        )
        .map_err(db)?;
        get(&c, id)
            .map_err(db)?
            .ok_or_else(|| Error::NotFound(id.into()))
    }

    fn erase(&self, id: &str) -> Result<()> {
        let mut c = self.c();
        let f = get(&c, id)
            .map_err(db)?
            .ok_or_else(|| Error::NotFound(id.into()))?;
        let ids: Vec<String> = crate::chain(&f, |i| get(&c, i).map_err(db))?
            .into_iter()
            .map(|f| f.id)
            .collect();
        let tx = c.transaction().map_err(db)?;
        for i in &ids {
            tx.execute("DELETE FROM facts WHERE id = ?1", [i])
                .map_err(db)?;
        }
        tx.execute(
            "DELETE FROM entities WHERE name NOT IN (SELECT entity FROM fact_entities)",
            [],
        )
        .map_err(db)?;
        tx.commit().map_err(db)?;
        Ok(())
    }

    fn set_flags(&self, id: &str, pinned: Option<bool>, private: Option<bool>) -> Result<Fact> {
        let c = self.c();
        if get(&c, id).map_err(db)?.is_none() {
            return Err(Error::NotFound(id.into()));
        }
        if let Some(p) = pinned {
            c.execute("UPDATE facts SET pinned = ?2 WHERE id = ?1", params![id, p])
                .map_err(db)?;
        }
        if let Some(p) = private {
            c.execute(
                "UPDATE facts SET private = ?2 WHERE id = ?1",
                params![id, p],
            )
            .map_err(db)?;
        }
        get(&c, id)
            .map_err(db)?
            .ok_or_else(|| Error::NotFound(id.into()))
    }

    fn import(&self, facts: &[Fact]) -> Result<()> {
        let mut c = self.c();
        crate::check_import(facts, |id| Ok(get(&c, id).map_err(db)?.is_some()))?;
        let tx = c.transaction().map_err(db)?;
        for f in facts {
            insert(&tx, f).map_err(db)?;
        }
        for f in facts {
            if let Some(old) = &f.supersedes {
                tx.execute(
                    "INSERT OR IGNORE INTO supersedes (new_id, old_id) VALUES (?1, ?2)",
                    params![f.id, old],
                )
                .map_err(db)?;
            }
        }
        tx.commit().map_err(db)?;
        Ok(())
    }

    fn put_entities(&self, entities: &[Entity]) -> Result<()> {
        let mut c = self.c();
        let tx = c.transaction().map_err(db)?;
        for e in entities {
            tx.execute(
                "INSERT OR REPLACE INTO entity_nodes (id, kind, name, aliases, emails, private, \
                 created_at, updated_at, merged_into, merged_at) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![
                    e.id,
                    e.kind.as_str(),
                    e.name,
                    to_json(&e.aliases).map_err(db)?,
                    to_json(&e.emails).map_err(db)?,
                    e.private,
                    e.created_at,
                    e.updated_at,
                    e.merged_into,
                    e.merged_at
                ],
            )
            .map_err(db)?;
        }
        tx.commit().map_err(db)
    }

    fn entities(&self) -> Result<Vec<Entity>> {
        let c = self.c();
        let mut st = c
            .prepare(
                "SELECT id, kind, name, aliases, emails, private, created_at, updated_at, \
                 merged_into, merged_at FROM entity_nodes ORDER BY id",
            )
            .map_err(db)?;
        st.query_map([], entity_row)
            .map_err(db)?
            .collect::<rusqlite::Result<_>>()
            .map_err(db)
    }

    fn delete_entities(&self, ids: &[String]) -> Result<()> {
        let mut c = self.c();
        let tx = c.transaction().map_err(db)?;
        for id in ids {
            tx.execute("DELETE FROM entity_nodes WHERE id = ?1", [id])
                .map_err(db)?;
        }
        tx.commit().map_err(db)
    }

    fn put_interactions(&self, interactions: &[Interaction]) -> Result<()> {
        let mut c = self.c();
        let tx = c.transaction().map_err(db)?;
        for i in interactions {
            tx.execute("DELETE FROM interactions WHERE id = ?1", [&i.id])
                .map_err(db)?;
            tx.execute(
                "INSERT INTO interactions (id, kind, date, note, source, private, recorded_at) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    i.id,
                    i.kind.as_str(),
                    i.date,
                    i.note,
                    to_json(&i.source).map_err(db)?,
                    i.private,
                    i.recorded_at
                ],
            )
            .map_err(db)?;
            for (pos, p) in i.people.iter().enumerate() {
                tx.execute(
                    "INSERT OR IGNORE INTO interaction_people (interaction_id, entity_id, pos) \
                     VALUES (?1, ?2, ?3)",
                    params![i.id, p, pos as i64],
                )
                .map_err(db)?;
            }
        }
        tx.commit().map_err(db)
    }

    fn interactions(&self) -> Result<Vec<Interaction>> {
        let c = self.c();
        let mut st = c
            .prepare(
                "SELECT id, kind, date, note, source, private, recorded_at, \
                 (SELECT group_concat(entity_id, ',') FROM \
                    (SELECT entity_id FROM interaction_people WHERE interaction_id = interactions.id \
                     ORDER BY pos)) \
                 FROM interactions ORDER BY id",
            )
            .map_err(db)?;
        st.query_map([], interaction_row)
            .map_err(db)?
            .collect::<rusqlite::Result<_>>()
            .map_err(db)
    }

    fn delete_interactions(&self, ids: &[String]) -> Result<()> {
        let mut c = self.c();
        let tx = c.transaction().map_err(db)?;
        for id in ids {
            tx.execute("DELETE FROM interactions WHERE id = ?1", [id])
                .map_err(db)?;
        }
        tx.commit().map_err(db)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn same_behavior_on_both_engines() {
        // The SQLite half of the scenario; lh-memory-relate runs the same suite on Relate.
        crate::contract::run_all(&|dir| {
            Ok(Box::new(super::SqliteGraph::open(
                &dir.join(super::FILE_NAME),
            )?))
        });
    }
}
