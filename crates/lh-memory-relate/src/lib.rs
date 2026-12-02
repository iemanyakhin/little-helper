//! Relate engine of the memory graph (ADR 0002; add-memory-facts design §2): one single-file
//! `.rl` store per scope (`memory/user.rl`), parquet codec, owned by the daemon only.
//!
//! Graph model:
//! `(:Fact {name: id, text, kind, scope, valid_from, valid_to, recorded_at, source_thread,
//! source_seq, confidence, private, pinned})`, `(:Entity {name})`, `(:Fact)-[:ABOUT]->(:Entity)`,
//! `(:Fact)-[:SUPERSEDES]->(:Fact)`. Every label has a unique `name`; links are written with
//! `MERGE`. Times are stored as fixed-format RFC 3339 strings (they compare like instants).
//! Cypher never leaves this crate.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use lh_memory::lock::{self, StoreLock};
use lh_memory::{Error, Fact, Filter, Kind, MemoryGraph, NewFact, Result, Source};
use relate::{Connection, Database, OpenOptions, SnapshotCodecKind, Value};

/// File name of the user scope inside `<data>/memory/`.
pub const FILE_NAME: &str = "user.rl";

type Params = BTreeMap<String, Value>;

const SCHEMA: &[&str] = &[
    "CREATE CONSTRAINT fact_name IF NOT EXISTS FOR (f:Fact) REQUIRE f.name IS UNIQUE",
    "CREATE CONSTRAINT entity_name IF NOT EXISTS FOR (e:Entity) REQUIRE e.name IS UNIQUE",
];

const COLS: &str = "f.name, f.text, f.kind, f.scope, f.valid_from, f.valid_to, f.recorded_at, \
    f.source_thread, f.source_seq, f.confidence, f.private, f.pinned, o.name, n.name";
const LINKS: &str =
    "OPTIONAL MATCH (f)-[:SUPERSEDES]->(o:Fact) OPTIONAL MATCH (n:Fact)-[:SUPERSEDES]->(f)";

pub struct RelateGraph {
    // Field order matters: the connection closes before the database, the lock last.
    conn: Mutex<Connection>,
    db: Database,
    _lock: StoreLock,
}

fn s(v: impl AsRef<str>) -> Value {
    Value::String(Arc::from(v.as_ref()))
}

fn opt_s(v: Option<&str>) -> Value {
    v.map_or(Value::Null, s)
}

fn params(pairs: Vec<(&str, Value)>) -> Params {
    pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect()
}

fn err(e: relate::Error) -> Error {
    Error::Store(e.to_string())
}

fn text(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.to_string()),
        _ => None,
    }
}

fn row(r: &[Value]) -> Result<Fact> {
    let need = |i: usize| {
        text(&r[i]).ok_or_else(|| Error::Store(format!("fact column {i} is not a string")))
    };
    let kind = need(2)?;
    Ok(Fact {
        id: need(0)?,
        text: need(1)?,
        kind: Kind::parse(&kind).unwrap_or(Kind::Other),
        entities: Vec::new(),
        scope: need(3)?,
        valid_from: need(4)?,
        valid_to: text(&r[5]),
        recorded_at: need(6)?,
        source: match text(&r[7]) {
            Some(thread_id) => Source::Thread {
                thread_id,
                seq: match r[8] {
                    Value::Int(n) => n.max(0) as u64,
                    _ => 0,
                },
            },
            None => Source::Manual,
        },
        confidence: match r[9] {
            Value::Float(x) => x,
            Value::Int(n) => n as f64,
            _ => 0.0,
        },
        private: matches!(r[10], Value::Bool(true)),
        pinned: matches!(r[11], Value::Bool(true)),
        supersedes: text(&r[12]),
        superseded_by: text(&r[13]),
    })
}

fn entities(c: &mut Connection, id: &str) -> Result<Vec<String>> {
    let r = c
        .query_with_params(
            "MATCH (f:Fact {name: $id})-[:ABOUT]->(e:Entity) RETURN e.name ORDER BY e.name",
            params(vec![("id", s(id))]),
        )
        .map_err(err)?;
    Ok(r.rows.iter().filter_map(|x| text(&x[0])).collect())
}

fn facts(c: &mut Connection, cypher: &str, p: Params) -> Result<Vec<Fact>> {
    let r = c.query_with_params(cypher, p).map_err(err)?;
    let mut out = Vec::with_capacity(r.rows.len());
    for x in &r.rows {
        let mut f = row(x)?;
        f.entities = entities(c, &f.id)?;
        out.push(f);
    }
    Ok(out)
}

fn get(c: &mut Connection, id: &str) -> Result<Option<Fact>> {
    Ok(facts(
        c,
        &format!("MATCH (f:Fact {{name: $id}}) {LINKS} RETURN {COLS}"),
        params(vec![("id", s(id))]),
    )?
    .into_iter()
    .next())
}

fn insert(c: &mut Connection, f: &Fact) -> Result<()> {
    let (thread, seq) = match &f.source {
        Source::Manual => (Value::Null, Value::Null),
        Source::Thread { thread_id, seq } => (s(thread_id), Value::Int(*seq as i64)),
    };
    c.query_with_params(
        "CREATE (:Fact {name: $id, text: $text, kind: $kind, scope: $scope, \
         valid_from: $vf, valid_to: $vt, recorded_at: $ra, source_thread: $thread, \
         source_seq: $seq, confidence: $conf, private: $private, pinned: $pinned})",
        params(vec![
            ("id", s(&f.id)),
            ("text", s(&f.text)),
            ("kind", s(f.kind.as_str())),
            ("scope", s(&f.scope)),
            ("vf", s(&f.valid_from)),
            ("vt", opt_s(f.valid_to.as_deref())),
            ("ra", s(&f.recorded_at)),
            ("thread", thread),
            ("seq", seq),
            ("conf", Value::Float(f.confidence)),
            ("private", Value::Bool(f.private)),
            ("pinned", Value::Bool(f.pinned)),
        ]),
    )
    .map_err(err)?;
    if !f.entities.is_empty() {
        c.query_with_params(
            "MATCH (f:Fact {name: $id}) UNWIND $ents AS e \
             MERGE (x:Entity {name: e}) MERGE (f)-[:ABOUT]->(x)",
            params(vec![
                ("id", s(&f.id)),
                (
                    "ents",
                    Value::List(Arc::new(f.entities.iter().map(s).collect())),
                ),
            ]),
        )
        .map_err(err)?;
    }
    Ok(())
}

/// Run `f` in a transaction: commit on `Ok`, roll back on `Err`.
fn tx<T>(c: &mut Connection, f: impl FnOnce(&mut Connection) -> Result<T>) -> Result<T> {
    c.begin().map_err(err)?;
    match f(c) {
        Ok(v) => {
            c.commit().map_err(err)?;
            Ok(v)
        }
        Err(e) => {
            let _ = c.rollback();
            Err(e)
        }
    }
}

impl RelateGraph {
    /// Open (creating) the store at `path` (a `.rl` file). Takes the store lock first; a store
    /// held by another process fails with [`Error::Locked`].
    pub fn open(path: &Path) -> Result<RelateGraph> {
        let lock = lock::acquire(path)?;
        let uri = path
            .to_str()
            .ok_or_else(|| Error::Store(format!("path is not UTF-8: {}", path.display())))?;
        let opts = OpenOptions {
            snapshot_codec: Some(SnapshotCodecKind::Parquet),
            // Full (also Relate's default) barriers the WAL before a commit is acknowledged.
            durability_mode: Some(relate::DurabilityMode::Full),
            ..OpenOptions::default()
        };
        let db = Database::open_with(uri, opts).map_err(|e| match e {
            relate::Error::Locked(detail) => Error::Locked {
                path: path.display().to_string(),
                detail: format!("Relate lock {detail} is held"),
            },
            other => err(other),
        })?;
        let mut c = db.connect().map_err(err)?;
        for stmt in SCHEMA {
            c.query(stmt).map_err(err)?;
        }
        Ok(RelateGraph {
            conn: Mutex::new(c),
            db,
            _lock: lock,
        })
    }

    fn c(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.conn.lock().expect("relate connection")
    }

    /// Write a snapshot now (normally done by Relate's timer and on close).
    pub fn checkpoint(&self) -> Result<()> {
        self.db.checkpoint().map_err(err)
    }
}

impl MemoryGraph for RelateGraph {
    fn engine(&self) -> &'static str {
        "relate"
    }

    fn add(&self, f: NewFact, now: &str) -> Result<Fact> {
        let f = f.validated()?.into_fact(lh_memory::new_id(), now);
        tx(&mut self.c(), |c| insert(c, &f))?;
        Ok(f)
    }

    fn get(&self, id: &str) -> Result<Option<Fact>> {
        get(&mut self.c(), id)
    }

    fn list(&self, filter: &Filter) -> Result<Vec<Fact>> {
        let mut c = self.c();
        let (cypher, p) = match (&filter.as_of, filter.include_history) {
            (Some(t), _) => (
                format!(
                    "MATCH (f:Fact) WHERE f.valid_from <= $t AND (f.valid_to IS NULL OR f.valid_to > $t) {LINKS} RETURN {COLS}"
                ),
                params(vec![("t", s(t))]),
            ),
            (None, false) => (
                format!("MATCH (f:Fact) WHERE f.valid_to IS NULL {LINKS} RETURN {COLS}"),
                Params::new(),
            ),
            (None, true) => (
                format!("MATCH (f:Fact) {LINKS} RETURN {COLS}"),
                Params::new(),
            ),
        };
        Ok(filter.apply(facts(&mut c, &cypher, p)?))
    }

    fn supersede(&self, old: &str, new: NewFact, now: &str) -> Result<Fact> {
        let new = new.validated()?;
        let mut c = self.c();
        tx(&mut c, |c| {
            let o = get(c, old)?.ok_or_else(|| Error::NotFound(old.into()))?;
            if !o.is_current() {
                return Err(Error::NotCurrent(old.into()));
            }
            let mut f = new.into_fact(lh_memory::new_id(), now);
            // an edit never moves a fact to another scope
            f.scope = o.scope.clone();
            c.query_with_params(
                "MATCH (o:Fact {name: $old}) SET o.valid_to = $now",
                params(vec![("old", s(old)), ("now", s(now))]),
            )
            .map_err(err)?;
            insert(c, &f)?;
            c.query_with_params(
                "MATCH (n:Fact {name: $new}), (o:Fact {name: $old}) MERGE (n)-[:SUPERSEDES]->(o)",
                params(vec![("new", s(&f.id)), ("old", s(old))]),
            )
            .map_err(err)?;
            f.supersedes = Some(old.into());
            Ok(f)
        })
    }

    fn end(&self, id: &str, now: &str) -> Result<Fact> {
        let mut c = self.c();
        tx(&mut c, |c| {
            let f = get(c, id)?.ok_or_else(|| Error::NotFound(id.into()))?;
            if !f.is_current() {
                return Err(Error::NotCurrent(id.into()));
            }
            c.query_with_params(
                "MATCH (f:Fact {name: $id}) SET f.valid_to = $now",
                params(vec![("id", s(id)), ("now", s(now))]),
            )
            .map_err(err)?;
            Ok(())
        })?;
        get(&mut c, id)?.ok_or_else(|| Error::NotFound(id.into()))
    }

    fn erase(&self, id: &str) -> Result<()> {
        let mut c = self.c();
        let f = get(&mut c, id)?.ok_or_else(|| Error::NotFound(id.into()))?;
        let ids: Vec<Value> = lh_memory::chain(&f, |i| get(&mut c, i))?
            .into_iter()
            .map(|f| s(f.id))
            .collect();
        tx(&mut c, |c| {
            c.query_with_params(
                "UNWIND $ids AS i MATCH (f:Fact {name: i}) DETACH DELETE f",
                params(vec![("ids", Value::List(Arc::new(ids)))]),
            )
            .map_err(err)?;
            c.query(
                "MATCH (e:Entity) OPTIONAL MATCH (e)<-[r:ABOUT]-(:Fact) \
                 WITH e, count(r) AS n WHERE n = 0 DELETE e",
            )
            .map_err(err)?;
            Ok(())
        })
    }

    fn set_flags(&self, id: &str, pinned: Option<bool>, private: Option<bool>) -> Result<Fact> {
        let mut c = self.c();
        if get(&mut c, id)?.is_none() {
            return Err(Error::NotFound(id.into()));
        }
        tx(&mut c, |c| {
            if let Some(p) = pinned {
                c.query_with_params(
                    "MATCH (f:Fact {name: $id}) SET f.pinned = $v",
                    params(vec![("id", s(id)), ("v", Value::Bool(p))]),
                )
                .map_err(err)?;
            }
            if let Some(p) = private {
                c.query_with_params(
                    "MATCH (f:Fact {name: $id}) SET f.private = $v",
                    params(vec![("id", s(id)), ("v", Value::Bool(p))]),
                )
                .map_err(err)?;
            }
            Ok(())
        })?;
        get(&mut c, id)?.ok_or_else(|| Error::NotFound(id.into()))
    }

    fn import(&self, facts: &[Fact]) -> Result<()> {
        let mut c = self.c();
        lh_memory::check_import(facts, |id| Ok(get(&mut c, id)?.is_some()))?;
        tx(&mut c, |c| {
            for f in facts {
                insert(c, f)?;
            }
            for f in facts {
                if let Some(old) = &f.supersedes {
                    c.query_with_params(
                        "MATCH (n:Fact {name: $new}), (o:Fact {name: $old}) MERGE (n)-[:SUPERSEDES]->(o)",
                        params(vec![("new", s(&f.id)), ("old", s(old))]),
                    )
                    .map_err(err)?;
                }
            }
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_behavior_on_both_engines() {
        // The Relate half of the scenario; lh-memory runs the same suite on SQLite.
        lh_memory::contract::run_all(&|dir| {
            Ok(Box::new(RelateGraph::open(
                &dir.join("memory").join(FILE_NAME),
            )?))
        });
    }

    #[test]
    fn locked_by_relate_itself() {
        // Another process opening the `.rl` directly (without our lock file) is detected too.
        let t = tempfile::tempdir().unwrap();
        let path = t.path().join(FILE_NAME);
        let _held = Database::open(path.to_str().unwrap()).unwrap();
        match RelateGraph::open(&path) {
            Err(Error::Locked { path: p, .. }) => assert!(p.ends_with(FILE_NAME)),
            Err(e) => panic!("expected Locked, got {e}"),
            Ok(_) => panic!("opened a store held by someone else"),
        }
    }
}
