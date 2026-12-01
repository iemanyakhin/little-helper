//! Scenario "Search latency" (spec: memory-retrieval, "Index maintenance and performance";
//! design §7): 200 queries over 100 000 synthetic current facts, p95 below 150 ms. Ignored by
//! default (it builds a large index); run it with
//! `cargo test -p lh-memory --test search_latency -- --ignored --nocapture`.

use std::time::{Duration, Instant};

use lh_memory::search::{SearchIndex, SearchOptions};
use lh_memory::{Fact, Kind, NewFact};

const FACTS: usize = 100_000;
const QUERIES: usize = 200;

const RU: &[&str] = &[
    "отчёт",
    "договор",
    "встреча",
    "проект",
    "кофе",
    "чай",
    "поездка",
    "город",
    "работа",
    "банк",
    "юрист",
    "врач",
    "спорт",
    "велосипед",
    "книга",
    "фильм",
    "музыка",
    "дом",
    "квартира",
    "машина",
    "собака",
    "кошка",
    "письмо",
    "звонок",
    "бюджет",
    "налог",
    "отпуск",
    "семья",
    "друг",
    "коллега",
    "клиент",
    "задача",
    "цель",
    "привычка",
    "утро",
    "вечер",
    "пятница",
    "оформлять",
    "писать",
    "читать",
    "любить",
    "жить",
    "работать",
    "звонить",
    "планировать",
];
const EN: &[&str] = &[
    "report", "contract", "meeting", "project", "coffee", "tea", "trip", "city", "bank", "lawyer",
    "doctor", "bike", "book", "movie", "music", "house", "car", "dog", "letter", "budget", "tax",
    "holiday", "family", "friend", "client", "task", "goal", "habit", "prefers", "writes", "reads",
    "likes", "lives", "works", "calls", "plans",
];

/// Small deterministic generator (no extra dependency).
struct Lcg(u64);

impl Lcg {
    fn next(&mut self, n: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.0 >> 33) % n as u64) as usize
    }

    fn words(&mut self, n: usize) -> String {
        (0..n)
            .map(|_| {
                if self.next(3) == 0 {
                    EN[self.next(EN.len())]
                } else {
                    RU[self.next(RU.len())]
                }
            })
            .collect::<Vec<_>>()
            .join(" ")
    }
}

#[test]
#[ignore = "benchmark: builds a 100k-fact index; run manually"]
fn search_latency() {
    let mut r = Lcg(42);
    let names: Vec<String> = (0..2_000).map(|i| format!("person{i}")).collect();
    let facts: Vec<Fact> = (0..FACTS)
        .map(|i| {
            let n = 5 + r.next(8);
            let text = r.words(n);
            let ent = names[r.next(names.len())].clone();
            NewFact::manual(&format!("{text} {i}"), Kind::Fact)
                .with_entities(&[&ent])
                .validated()
                .unwrap()
                .into_fact(
                    format!("fact-{i:06}"),
                    &format!("2026-01-01T00:00:{:02}.{i:06}Z", i % 60),
                )
        })
        .collect();
    let dir = tempfile::tempdir().unwrap();
    let t = Instant::now();
    let (idx, _) = SearchIndex::open(&dir.path().join("idx"), &facts).unwrap();
    println!("indexed {FACTS} facts in {:?}", t.elapsed());
    let o = SearchOptions {
        limit: 20,
        ..SearchOptions::default()
    };
    let mut times: Vec<Duration> = Vec::with_capacity(QUERIES);
    for q in 0..QUERIES {
        let n = 2 + r.next(4);
        let mut query = r.words(n);
        if q % 4 == 0 {
            query.push_str(&format!(" {}", names[r.next(names.len())]));
        }
        let t = Instant::now();
        let hits = idx.search(&query, &o).unwrap();
        times.push(t.elapsed());
        assert!(!hits.is_empty(), "{query}");
    }
    times.sort();
    let p50 = times[QUERIES / 2];
    let p95 = times[QUERIES * 95 / 100 - 1];
    println!(
        "search over {FACTS} facts: p50 {p50:?}, p95 {p95:?}, max {:?}",
        times[QUERIES - 1]
    );
    assert!(p95 < Duration::from_millis(150), "p95 {p95:?}");
}
