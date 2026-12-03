//! Spike of change add-people-v0 (design §1): import a COPY of a backup export
//! (`facts.jsonl`) into fresh Relate and SQLite stores, migrate entity names to typed entities,
//! add aliases and check resolution on both engines. Never touches a real data directory.
//!
//! `LH_PEOPLE_SPIKE_EXPORT=/tmp/copy-of-backup cargo test -p lh-memory-relate --test people_spike -- --ignored --nocapture`

use lh_memory::people::{Directory, EntityKind, Resolution, migrate_names};
use lh_memory::{Filter, MemoryGraph};

fn run(g: &dyn MemoryGraph, facts: &[lh_memory::Fact]) {
    g.import(facts).expect("import the copy");
    let now = "2026-12-03T05:00:00.000000Z";
    let all = g
        .list(&Filter {
            include_history: true,
            ..Filter::default()
        })
        .unwrap();
    let made = migrate_names(&Directory::new(g.entities().unwrap()), &all, now);
    eprintln!("[{}] {} facts, new entities:", g.engine(), all.len());
    for e in &made {
        eprintln!("  {} {} private={}", e.kind.as_str(), e.name, e.private);
    }
    g.put_entities(&made).unwrap();
    let again = migrate_names(&Directory::new(g.entities().unwrap()), &all, now);
    assert!(again.is_empty(), "migration is idempotent");
    let d = Directory::new(g.entities().unwrap());
    for e in d.roots(None) {
        let about = all
            .iter()
            .filter(|f| f.is_current() && d.fact_is_about(&e.id, f))
            .count();
        eprintln!("  {} «{}»: {about} current facts", e.kind.as_str(), e.name);
        assert_eq!(
            d.resolve(&e.name.to_uppercase(), None),
            Resolution::One(e.id.clone())
        );
    }
    // alias round trip on the migrated store
    if let Some(mut e) = d
        .roots(Some(EntityKind::Topic))
        .first()
        .map(|e| (*e).clone())
    {
        e.aliases.push("Тестовый псевдоним".into());
        g.put_entities(&[e.clone().validated().unwrap()]).unwrap();
        let d = Directory::new(g.entities().unwrap());
        assert_eq!(
            d.resolve("тестовый ПСЕВДОНИМ", None).one(),
            Some(e.id.as_str())
        );
    }
}

#[test]
#[ignore = "needs LH_PEOPLE_SPIKE_EXPORT (a copy of a backup export)"]
fn spike_on_export_copy() {
    let dir = std::env::var("LH_PEOPLE_SPIKE_EXPORT").expect("LH_PEOPLE_SPIKE_EXPORT");
    let text = std::fs::read_to_string(std::path::Path::new(&dir).join("facts.jsonl")).unwrap();
    let facts = lh_memory::export::parse_facts(&text).unwrap();
    let t = tempfile::tempdir().unwrap();
    let rel = lh_memory_relate::RelateGraph::open(&t.path().join("user.rl")).unwrap();
    run(&rel, &facts);
    let sql = lh_memory::sqlite::SqliteGraph::open(&t.path().join("memory.db")).unwrap();
    run(&sql, &facts);
}
