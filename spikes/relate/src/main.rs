//! Relate spike for Hearth L2 (semantic facts).
//!
//! Subcommands:
//!   load   <store> [facts]   create schema + synthetic bitemporal graph, checkpoint
//!   bench  <store> [runs]    open, verify counts, p50/p95 for the four queries
//!   reopen <store>           open time + integrity check after a restart
//!   md-demo <dir> seed|supersede   small markdown-codec store (for git diff)
//!
//! The store layout follows the path: `*.rl` = single file, anything else = directory.
//! Env `SPIKE_CODEC=parquet|json|markdown` picks the codec for a new store.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use relate::{Connection, Database, OpenOptions, SnapshotCodecKind, Value};

type Params = BTreeMap<String, Value>;

const ENTITY_KINDS: [&str; 4] = ["person", "project", "org", "concept"];
const BATCH: usize = 5_000;

// ---------- tiny deterministic RNG (no deps) ----------
struct Lcg(u64);
impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        self.0 >> 33
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

fn s(v: impl Into<String>) -> Value {
    Value::String(v.into().into())
}
fn map(pairs: Vec<(&str, Value)>) -> Value {
    Value::Map(Arc::new(pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect()))
}
fn list(v: Vec<Value>) -> Value {
    Value::List(Arc::new(v))
}
fn params(pairs: Vec<(&str, Value)>) -> Params {
    pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect()
}

/// Day offset since 2020-01-01 -> ISO datetime string (UTC).
fn iso(day: u64) -> String {
    // civil-from-days (Howard Hinnant)
    let z = 18262 + day as i64 + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}T09:00:00Z")
}

fn open(path: &str) -> relate::Result<Database> {
    let mut opts = OpenOptions::default();
    opts.snapshot_codec = match std::env::var("SPIKE_CODEC").as_deref() {
        Ok("json") => Some(SnapshotCodecKind::Json),
        Ok("markdown") => Some(SnapshotCodecKind::Markdown),
        Ok("parquet") => Some(SnapshotCodecKind::Parquet),
        _ => None,
    };
    Database::open_with(path, opts)
}

fn dir_size(p: &Path) -> u64 {
    if p.is_file() {
        return p.metadata().map(|m| m.len()).unwrap_or(0);
    }
    let mut total = 0;
    if let Ok(rd) = std::fs::read_dir(p) {
        for e in rd.flatten() {
            total += dir_size(&e.path());
        }
    }
    total
}

fn count(conn: &mut Connection, q: &str) -> relate::Result<i64> {
    let r = conn.query(q)?;
    Ok(match &r.rows[0][0] {
        Value::Int(n) => *n,
        other => panic!("unexpected count value {other:?}"),
    })
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

// ---------- load ----------
fn load(path: &str, n_facts: usize) -> relate::Result<()> {
    let n_entities = n_facts / 5; // 5 facts per entity -> 20k for 100k
    let n_prefs = 500;
    let mut rng = Lcg(42);

    let t_all = Instant::now();
    let t = Instant::now();
    let db = open(path)?;
    let mut c = db.connect()?;
    println!("open (new store): {:.1} ms", ms(t.elapsed()));

    for stmt in [
        "CREATE CONSTRAINT entity_name IF NOT EXISTS FOR (e:Entity) REQUIRE e.name IS UNIQUE",
        "CREATE CONSTRAINT fact_name IF NOT EXISTS FOR (f:Fact) REQUIRE f.name IS UNIQUE",
        "CREATE CONSTRAINT person_name IF NOT EXISTS FOR (p:Person) REQUIRE p.name IS UNIQUE",
        "CREATE CONSTRAINT pref_name IF NOT EXISTS FOR (p:Preference) REQUIRE p.name IS UNIQUE",
    ] {
        c.query(stmt)?;
    }

    let mut edges = 0usize;

    // Person + preferences
    let t = Instant::now();
    c.query("CREATE (:Person {name: 'user'})")?;
    let rows: Vec<Value> = (0..n_prefs)
        .map(|i| {
            map(vec![
                ("name", s(format!("pref-{i}"))),
                ("text", s(format!("prefers option {i} for topic {}", i % 37))),
                ("vf", s(iso(rng.below(2000)))),
                ("conf", Value::Float(0.5 + (i % 50) as f64 / 100.0)),
            ])
        })
        .collect();
    c.query_with_params(
        "MATCH (u:Person {name: 'user'}) UNWIND $rows AS r \
         CREATE (u)-[:PREFERS {valid_from: datetime(r.vf), confidence: r.conf, source: 'seed'}]->\
                (:Preference {name: r.name, text: r.text})",
        params(vec![("rows", list(rows))]),
    )?;
    edges += n_prefs;
    println!("person+prefs: {:.1} ms", ms(t.elapsed()));

    // Entities
    let t = Instant::now();
    let ids: Vec<usize> = (0..n_entities).collect();
    for chunk in ids.chunks(BATCH) {
        let rows = chunk
            .iter()
            .map(|&i| map(vec![("name", s(format!("ent-{i}"))), ("kind", s(ENTITY_KINDS[i % 4]))]))
            .collect();
        c.query_with_params(
            "UNWIND $rows AS r CREATE (:Entity {name: r.name, kind: r.kind})",
            params(vec![("rows", list(rows))]),
        )?;
    }
    println!("entities ({n_entities}): {:.1} ms", ms(t.elapsed()));

    // Facts: fact i belongs to entity i % E; slot = i / E (0..5).
    // Slot 0 is superseded by slot 1 (20% of facts are historical).
    let t = Instant::now();
    let mut vf: Vec<u64> = (0..n_facts).map(|_| rng.below(1500)).collect();
    for i in 0..n_entities {
        vf[i + n_entities] = vf[i] + 1 + rng.below(500);
    }
    let all: Vec<usize> = (0..n_facts).collect();
    for chunk in all.chunks(BATCH) {
        let rows = chunk
            .iter()
            .map(|&i| {
                let ent = i % n_entities;
                let slot = i / n_entities;
                let vt = if slot == 0 { s(iso(vf[i + n_entities])) } else { Value::Null };
                map(vec![
                    ("name", s(format!("fact-{i}"))),
                    ("entity", s(format!("ent-{ent}"))),
                    (
                        "text",
                        s(format!(
                            "ent-{ent} attribute {} has value v{i} (synthetic fact text of moderate length)",
                            slot.min(1)
                        )),
                    ),
                    ("vf", s(iso(vf[i]))),
                    ("vt", vt),
                    ("ra", s(iso(vf[i] + rng.below(3)))),
                    ("src", s(format!("evt-{}", 1_000_000 + i))),
                    ("conf", Value::Float(0.6 + (i % 40) as f64 / 100.0)),
                ])
            })
            .collect();
        c.query_with_params(
            "UNWIND $rows AS r MATCH (e:Entity {name: r.entity}) \
             CREATE (e)-[:HAS_FACT]->(:Fact {name: r.name, text: r.text, \
               valid_from: datetime(r.vf), \
               valid_to: CASE WHEN r.vt IS NULL THEN null ELSE datetime(r.vt) END, \
               recorded_at: datetime(r.ra), source_event: r.src, confidence: r.conf})",
            params(vec![("rows", list(rows))]),
        )?;
    }
    edges += n_facts;
    println!("facts ({n_facts}) + HAS_FACT: {:.1} ms", ms(t.elapsed()));

    // SUPERSEDES: slot1 -> slot0
    let t = Instant::now();
    for chunk in ids.chunks(BATCH) {
        let rows = chunk
            .iter()
            .map(|&i| {
                map(vec![
                    ("new", s(format!("fact-{}", i + n_entities))),
                    ("old", s(format!("fact-{i}"))),
                ])
            })
            .collect();
        c.query_with_params(
            "UNWIND $rows AS r MATCH (n:Fact {name: r.new}), (o:Fact {name: r.old}) \
             CREATE (n)-[:SUPERSEDES]->(o)",
            params(vec![("rows", list(rows))]),
        )?;
    }
    edges += n_entities;
    println!("SUPERSEDES ({n_entities}): {:.1} ms", ms(t.elapsed()));

    // RELATED_TO: 4 random out-edges per entity
    let t = Instant::now();
    let n_rel = n_entities * 4;
    let rels: Vec<(usize, usize)> = (0..n_rel)
        .map(|k| {
            let a = k / 4;
            let mut b = rng.below(n_entities as u64) as usize;
            if b == a {
                b = (b + 1) % n_entities;
            }
            (a, b)
        })
        .collect();
    for chunk in rels.chunks(BATCH) {
        let rows = chunk
            .iter()
            .map(|&(a, b)| {
                map(vec![
                    ("a", s(format!("ent-{a}"))),
                    ("b", s(format!("ent-{b}"))),
                    ("type", s(["works_with", "part_of", "mentions", "depends_on"][(a + b) % 4])),
                ])
            })
            .collect();
        c.query_with_params(
            "UNWIND $rows AS r MATCH (a:Entity {name: r.a}), (b:Entity {name: r.b}) \
             CREATE (a)-[:RELATED_TO {type: r.type}]->(b)",
            params(vec![("rows", list(rows))]),
        )?;
    }
    edges += n_rel;
    println!("RELATED_TO ({n_rel}): {:.1} ms", ms(t.elapsed()));

    let load_ms = ms(t_all.elapsed());
    let t = Instant::now();
    db.checkpoint()?;
    println!("checkpoint: {:.1} ms", ms(t.elapsed()));
    let (logical, _) = db.memory_usage()?;
    let nodes = count(&mut c, "MATCH (n) RETURN count(n)")?;
    let rels = count(&mut c, "MATCH ()-[r]->() RETURN count(r)")?;
    drop(c);
    let t = Instant::now();
    drop(db);
    println!("close: {:.1} ms", ms(t.elapsed()));
    println!(
        "SUMMARY load: nodes={nodes} rels={rels} (expected edges {edges}) load_ms={load_ms:.0} \
         total_ms={:.0} logical_mb={:.1} disk_mb={:.1}",
        ms(t_all.elapsed()),
        logical as f64 / 1e6,
        dir_size(Path::new(path)) as f64 / 1e6
    );
    Ok(())
}

// ---------- bench ----------
fn pct(mut v: Vec<f64>) -> (f64, f64, f64) {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let p = |q: f64| v[((v.len() as f64 - 1.0) * q).round() as usize];
    (p(0.5), p(0.95), *v.last().unwrap())
}

fn time_query(
    c: &mut Connection,
    rng: &mut Lcg,
    name: &str,
    q: &str,
    mk: &dyn Fn(&mut Lcg) -> Params,
    runs: usize,
) -> relate::Result<()> {
    c.query_with_params(q, mk(rng))?; // warm-up (plan cache)
    let mut lat = Vec::with_capacity(runs);
    let mut rows = 0usize;
    for _ in 0..runs {
        let p = mk(rng);
        let t = Instant::now();
        let r = c.query_with_params(q, p)?;
        lat.push(ms(t.elapsed()));
        rows += r.rows.len();
    }
    let (p50, p95, max) = pct(lat);
    println!(
        "SUMMARY {name}: p50={p50:.3} ms p95={p95:.3} ms max={max:.3} ms (runs={runs}, avg rows={:.1})",
        rows as f64 / runs as f64
    );
    Ok(())
}

fn bench(path: &str, runs: usize) -> relate::Result<()> {
    let t = Instant::now();
    let db = open(path)?;
    let mut c = db.connect()?;
    println!("open (existing): {:.1} ms", ms(t.elapsed()));
    let n_ent = count(&mut c, "MATCH (e:Entity) RETURN count(e)")? as u64;
    let mut rng = Lcg(7);
    let ent = move |r: &mut Lcg| params(vec![("e", s(format!("ent-{}", r.below(n_ent))))]);

    time_query(&mut c, &mut rng, "current_facts",
        "MATCH (e:Entity {name: $e})-[:HAS_FACT]->(f:Fact) WHERE f.valid_to IS NULL \
         RETURN f.name, f.text, f.valid_from, f.confidence",
        &ent, runs)?;

    time_query(&mut c, &mut rng, "as_of_entity",
        "MATCH (e:Entity {name: $e})-[:HAS_FACT]->(f:Fact) \
         WHERE f.valid_from <= datetime($t) AND (f.valid_to IS NULL OR f.valid_to > datetime($t)) \
         RETURN f.name, f.text",
        &|r: &mut Lcg| {
            let mut p = ent(r);
            p.insert("t".into(), s(iso(r.below(2000))));
            p
        }, runs)?;

    time_query(&mut c, &mut rng, "as_of_global_count",
        "MATCH (f:Fact) \
         WHERE f.valid_from <= datetime($t) AND (f.valid_to IS NULL OR f.valid_to > datetime($t)) \
         RETURN count(f)",
        &|r: &mut Lcg| params(vec![("t", s(iso(r.below(2000))))]), 20)?;

    time_query(&mut c, &mut rng, "two_hop",
        "MATCH (e:Entity {name: $e})-[:RELATED_TO*1..2]-(x:Entity) WHERE x <> e \
         RETURN DISTINCT x.name",
        &ent, runs)?;

    time_query(&mut c, &mut rng, "two_hop_with_current_facts",
        "MATCH (e:Entity {name: $e})-[:RELATED_TO*1..2]-(x:Entity)-[:HAS_FACT]->(f:Fact) \
         WHERE f.valid_to IS NULL RETURN x.name, f.text LIMIT 200",
        &ent, runs)?;

    // Supersede in an explicit transaction (2 statements; full durability = fsync per commit)
    let mut lat = Vec::with_capacity(runs);
    for k in 0..runs {
        let e = format!("ent-{}", rng.below(n_ent));
        let now = iso(2200 + k as u64);
        let t = Instant::now();
        c.begin()?;
        let r = c.query_with_params(
            "MATCH (e:Entity {name: $e})-[:HAS_FACT]->(old:Fact) WHERE old.valid_to IS NULL \
             WITH e, old ORDER BY old.valid_from DESC LIMIT 1 \
             SET old.valid_to = datetime($now) \
             CREATE (e)-[:HAS_FACT]->(new:Fact {name: $new, text: $text, valid_from: datetime($now), \
                     recorded_at: datetime($now), source_event: $src, confidence: 1.0})-[:SUPERSEDES]->(old) \
             RETURN old.name",
            params(vec![
                ("e", s(e.clone())),
                ("now", s(now)),
                ("new", s(format!("fact-sup-{k}"))),
                ("text", s(format!("{e} corrected value #{k}"))),
                ("src", s(format!("evt-sup-{k}"))),
            ]),
        )?;
        assert_eq!(r.rows.len(), 1, "supersede matched no current fact");
        let chk = c.query_with_params(
            "MATCH (n:Fact {name: $new})-[:SUPERSEDES]->(o:Fact) RETURN o.valid_to IS NOT NULL",
            params(vec![("new", s(format!("fact-sup-{k}")))]),
        )?;
        assert_eq!(chk.rows[0][0], Value::Bool(true));
        c.commit()?;
        lat.push(ms(t.elapsed()));
    }
    let (p50, p95, max) = pct(lat);
    println!("SUMMARY supersede_tx: p50={p50:.3} ms p95={p95:.3} ms max={max:.3} ms (runs={runs})");

    // rollback sanity
    c.begin()?;
    c.query("MATCH (f:Fact {name: 'fact-sup-0'}) DETACH DELETE f")?;
    c.rollback()?;
    let still = count(&mut c, "MATCH (f:Fact {name: 'fact-sup-0'}) RETURN count(f)")?;
    println!("rollback keeps fact-sup-0: {}", still == 1);

    let (logical, _) = db.memory_usage()?;
    println!("SUMMARY bench: logical_mb={:.1}", logical as f64 / 1e6);
    Ok(())
}

// ---------- reopen ----------
fn reopen(path: &str) -> relate::Result<()> {
    let t = Instant::now();
    let db = open(path)?;
    let open_ms = ms(t.elapsed());
    let mut c = db.connect()?;
    let t = Instant::now();
    let facts = count(&mut c, "MATCH (f:Fact) RETURN count(f)")?;
    let first_q = ms(t.elapsed());
    let ents = count(&mut c, "MATCH (e:Entity) RETURN count(e)")?;
    let rels = count(&mut c, "MATCH ()-[r]->() RETURN count(r)")?;
    let current = count(&mut c, "MATCH (f:Fact) WHERE f.valid_to IS NULL RETURN count(f)")?;
    let sup = count(&mut c, "MATCH (:Fact)-[s:SUPERSEDES]->(:Fact) RETURN count(s)")?;
    let bench_writes = count(
        &mut c,
        "MATCH (n:Fact)-[:SUPERSEDES]->(o:Fact) WHERE n.name STARTS WITH 'fact-sup-' \
         AND o.valid_to IS NOT NULL RETURN count(n)",
    )?;
    let r = c.query(
        "MATCH (f:Fact {name: 'fact-12345'}) RETURN f.valid_from, f.valid_to, f.recorded_at, f.confidence",
    )?;
    println!("sample fact-12345: {:?}", r.rows.first());
    println!(
        "SUMMARY reopen: open_ms={open_ms:.0} first_query_ms={first_q:.1} facts={facts} entities={ents} \
         rels={rels} current={current} supersedes={sup} bench_supersedes_intact={bench_writes}"
    );
    Ok(())
}

// ---------- markdown demo ----------
fn md_demo(dir: &str, step: &str) -> relate::Result<()> {
    let mut opts = OpenOptions::default();
    opts.snapshot_codec = Some(SnapshotCodecKind::Markdown);
    let db = Database::open_with(dir, opts)?;
    let mut c = db.connect()?;
    if step == "seed" {
        c.query(
            "CREATE (u:Person {name: 'user'}),
                    (p:Preference {name: 'pref-coffee', text: 'prefers black coffee'}),
                    (u)-[:PREFERS {valid_from: datetime('2025-03-01T09:00:00Z'), confidence: 1.0, source: 'evt-1'}]->(p),
                    (h:Entity {name: 'hearth', kind: 'project'}),
                    (r:Entity {name: 'relate', kind: 'concept'}),
                    (h)-[:RELATED_TO {type: 'depends_on'}]->(r),
                    (h)-[:HAS_FACT]->(:Fact {name: 'fact-1', text: 'Hearth stores L2 in SQLite', valid_from: datetime('2026-11-01T09:00:00Z'), recorded_at: datetime('2026-11-01T09:00:00Z'), source_event: 'evt-10', confidence: 0.8}),
                    (h)-[:HAS_FACT]->(:Fact {name: 'fact-2', text: 'Hearth daemon is written in Rust', valid_from: datetime('2026-10-01T09:00:00Z'), recorded_at: datetime('2026-10-01T09:00:00Z'), source_event: 'evt-11', confidence: 1.0})",
        )?;
    } else {
        c.begin()?;
        c.query(
            "MATCH (h:Entity {name: 'hearth'})-[:HAS_FACT]->(old:Fact {name: 'fact-1'})
             SET old.valid_to = datetime('2026-12-01T09:00:00Z')
             CREATE (h)-[:HAS_FACT]->(new:Fact {name: 'fact-3', text: 'Hearth stores L2 in Relate', valid_from: datetime('2026-12-01T09:00:00Z'), recorded_at: datetime('2026-12-01T09:00:00Z'), source_event: 'evt-42', confidence: 0.9})-[:SUPERSEDES]->(old)",
        )?;
        c.commit()?;
    }
    db.checkpoint()?;
    println!("md-demo {step}: done");
    Ok(())
}

fn main() -> relate::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let cmd = args.get(1).map(String::as_str).unwrap_or("");
    let path = args.get(2).cloned().unwrap_or_else(|| "data/facts.rl".into());
    let n = |d: usize| args.get(3).and_then(|v| v.parse().ok()).unwrap_or(d);
    match cmd {
        "load" => load(&path, n(100_000)),
        "bench" => bench(&path, n(200)),
        "reopen" => reopen(&path),
        "md-demo" => md_demo(&path, args.get(3).map(String::as_str).unwrap_or("seed")),
        _ => {
            eprintln!("usage: relate-spike load|bench|reopen <store> [n] | md-demo <dir> seed|supersede");
            std::process::exit(2);
        }
    }
}
