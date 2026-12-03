//! Relate engine of the memory graph (ADR 0002; add-memory-facts design §2): one single-file
//! `.rl` store per scope (`memory/user.rl`), parquet codec, owned by the daemon only.
//!
//! Graph model:
//! `(:Fact {name: id, text, kind, scope, valid_from, valid_to, recorded_at, source_thread,
//! source_seq, confidence, private, pinned})`, `(:Entity {name})`, `(:Fact)-[:ABOUT]->(:Entity)`,
//! `(:Fact)-[:SUPERSEDES]->(:Fact)`. Every label has a unique `name`; links are written with
//! `MERGE`. Times are stored as fixed-format RFC 3339 strings (they compare like instants).
//! Cypher never leaves this crate.
//!
//! People (change add-people-v0, design §3): typed entities are
//! `(:Node {name: id, kind, title, aliases: [..], emails: [..], private, created_at, updated_at,
//! merged_into, merged_at})` (`name` is the id, as for every label; the display name is
//! `title`), merges are also `(:Node)-[:MERGED_INTO]->(:Node)` edges, and interactions are
//! `(:Interaction {name: id, kind, date, note, source, private, recorded_at, people: [..]})`
//! with `(:Interaction)-[:WITH]->(:Node)` edges to the entities that exist.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use lh_memory::lock::{self, StoreLock};
use lh_memory::people::{Entity, EntityKind, Interaction, InteractionKind};
use lh_memory::{Error, Fact, Filter, Kind, MemoryGraph, NewFact, Result, Source};
use relate::{Connection, Database, OpenOptions, SnapshotCodecKind, Value};

/// File name of the user scope inside `<data>/memory/`.
pub const FILE_NAME: &str = "user.rl";

type Params = BTreeMap<String, Value>;

const SCHEMA: &[&str] = &[
    "CREATE CONSTRAINT fact_name IF NOT EXISTS FOR (f:Fact) REQUIRE f.name IS UNIQUE",
    "CREATE CONSTRAINT entity_name IF NOT EXISTS FOR (e:Entity) REQUIRE e.name IS UNIQUE",
    "CREATE CONSTRAINT node_name IF NOT EXISTS FOR (n:Node) REQUIRE n.name IS UNIQUE",
    "CREATE CONSTRAINT interaction_name IF NOT EXISTS FOR (i:Interaction) REQUIRE i.name IS UNIQUE",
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

fn list(v: &[String]) -> Value {
    Value::List(Arc::new(v.iter().map(s).collect()))
}

fn strings(v: &Value) -> Vec<String> {
    match v {
        Value::List(l) => l.iter().filter_map(text).collect(),
        _ => Vec::new(),
    }
}

fn flag(v: &Value) -> bool {
    matches!(v, Value::Bool(true))
}

const NODE_COLS: &str = "n.name, n.kind, n.title, n.aliases, n.emails, n.private, n.created_at, \
    n.updated_at, n.merged_into, n.merged_at";

fn node_row(r: &[Value]) -> Result<Entity> {
    let need = |i: usize| {
        text(&r[i]).ok_or_else(|| Error::Store(format!("node column {i} is not a string")))
    };
    Ok(Entity {
        id: need(0)?,
        kind: EntityKind::parse(&need(1)?).unwrap_or(EntityKind::Topic),
        name: need(2)?,
        aliases: strings(&r[3]),
        emails: strings(&r[4]),
        private: flag(&r[5]),
        created_at: need(6)?,
        updated_at: need(7)?,
        merged_into: text(&r[8]),
        merged_at: text(&r[9]),
    })
}

const INTERACTION_COLS: &str =
    "i.name, i.kind, i.date, i.note, i.source, i.private, i.recorded_at, i.people";

fn interaction_row(r: &[Value]) -> Result<Interaction> {
    let need = |i: usize| {
        text(&r[i]).ok_or_else(|| Error::Store(format!("interaction column {i} is not a string")))
    };
    Ok(Interaction {
        id: need(0)?,
        kind: InteractionKind::parse(&need(1)?).unwrap_or(InteractionKind::Conversation),
        date: need(2)?,
        note: need(3)?,
        source: serde_json::from_str(&need(4)?)
            .map_err(|e| Error::Store(format!("interaction source: {e}")))?,
        private: flag(&r[5]),
        recorded_at: need(6)?,
        people: strings(&r[7]),
    })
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
    fn put_entities(&self, entities: &[Entity]) -> Result<()> {
        tx(&mut self.c(), |c| RelateGraph::put_entities_in(c, entities))
    }

    fn entities(&self) -> Result<Vec<Entity>> {
        let r = self
            .c()
            .query(&format!(
                "MATCH (n:Node) RETURN {NODE_COLS} ORDER BY n.name"
            ))
            .map_err(err)?;
        r.rows.iter().map(|x| node_row(x)).collect()
    }

    fn delete_entities(&self, ids: &[String]) -> Result<()> {
        tx(&mut self.c(), |c| {
            c.query_with_params(
                "UNWIND $ids AS i MATCH (n:Node {name: i}) DETACH DELETE n",
                params(vec![("ids", list(ids))]),
            )
            .map_err(err)?;
            Ok(())
        })
    }

    fn put_interactions(&self, interactions: &[Interaction]) -> Result<()> {
        tx(&mut self.c(), |c| {
            for i in interactions {
                let source = serde_json::to_string(&i.source)
                    .map_err(|e| Error::Store(format!("interaction source: {e}")))?;
                c.query_with_params(
                    "MERGE (i:Interaction {name: $id}) SET i.kind = $kind, i.date = $date, \
                     i.note = $note, i.source = $source, i.private = $private, \
                     i.recorded_at = $ra, i.people = $people",
                    params(vec![
                        ("id", s(&i.id)),
                        ("kind", s(i.kind.as_str())),
                        ("date", s(&i.date)),
                        ("note", s(&i.note)),
                        ("source", s(source)),
                        ("private", Value::Bool(i.private)),
                        ("ra", s(&i.recorded_at)),
                        ("people", list(&i.people)),
                    ]),
                )
                .map_err(err)?;
                c.query_with_params(
                    "MATCH (i:Interaction {name: $id})-[r:WITH]->() DELETE r",
                    params(vec![("id", s(&i.id))]),
                )
                .map_err(err)?;
                c.query_with_params(
                    "MATCH (i:Interaction {name: $id}) UNWIND $people AS p \
                     MATCH (n:Node {name: p}) MERGE (i)-[:WITH]->(n)",
                    params(vec![("id", s(&i.id)), ("people", list(&i.people))]),
                )
                .map_err(err)?;
            }
            Ok(())
        })
    }

    fn interactions(&self) -> Result<Vec<Interaction>> {
        let r = self
            .c()
            .query(&format!(
                "MATCH (i:Interaction) RETURN {INTERACTION_COLS} ORDER BY i.name"
            ))
            .map_err(err)?;
        r.rows.iter().map(|x| interaction_row(x)).collect()
    }

    fn delete_interactions(&self, ids: &[String]) -> Result<()> {
        tx(&mut self.c(), |c| {
            c.query_with_params(
                "UNWIND $ids AS i MATCH (x:Interaction {name: i}) DETACH DELETE x",
                params(vec![("ids", list(ids))]),
            )
            .map_err(err)?;
            Ok(())
        })
    }
}

impl RelateGraph {
    fn put_entities_in(c: &mut Connection, entities: &[Entity]) -> Result<()> {
        for e in entities {
            c.query_with_params(
                "MERGE (n:Node {name: $id}) SET n.kind = $kind, n.title = $title, \
                 n.aliases = $aliases, n.emails = $emails, n.private = $private, \
                 n.created_at = $ca, n.updated_at = $ua, n.merged_into = $mi, n.merged_at = $ma",
                params(vec![
                    ("id", s(&e.id)),
                    ("kind", s(e.kind.as_str())),
                    ("title", s(&e.name)),
                    ("aliases", list(&e.aliases)),
                    ("emails", list(&e.emails)),
                    ("private", Value::Bool(e.private)),
                    ("ca", s(&e.created_at)),
                    ("ua", s(&e.updated_at)),
                    ("mi", opt_s(e.merged_into.as_deref())),
                    ("ma", opt_s(e.merged_at.as_deref())),
                ]),
            )
            .map_err(err)?;
            c.query_with_params(
                "MATCH (n:Node {name: $id})-[r:MERGED_INTO]->() DELETE r",
                params(vec![("id", s(&e.id))]),
            )
            .map_err(err)?;
            if let Some(t) = &e.merged_into {
                c.query_with_params(
                    "MATCH (n:Node {name: $id}), (t:Node {name: $t}) MERGE (n)-[:MERGED_INTO]->(t)",
                    params(vec![("id", s(&e.id)), ("t", s(t))]),
                )
                .map_err(err)?;
            }
        }
        Ok(())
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
