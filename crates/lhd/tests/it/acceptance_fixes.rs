//! Scenarios of change fix-acceptance-2026-12-03 over HTTP with the scripted fake model:
//! `memory_remember` does not store the same fact twice, people resolve by first name,
//! facts about other people become private person facts (tool, extraction, project memory
//! guard, the `privatize-people` cleanup), calendar attendees without email match by name.

use crate::common;

use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};

use lh_calendar::fake::{FakeCalDav, FakeSource};
use lh_calendar::{Attendee, CalendarInfo, Event, Status, When};
use lh_platform::calendar::{Access, FakeEventStore};
use lh_platform::secrets::MemoryStore;
use lh_proto::people::{PersonDetail, Resolved};
use lh_proto::{
    CandidateList, EventKind, FactList, MemoryCandidate, MemoryFact, PeopleFactsPrivatized,
};
use serde_json::{Value, json};

use common::{Harness, is_end};

const M: &str = "fake/m";

/// 2026-12-03T12:00 Europe/Moscow.
fn thursday() -> i64 {
    "2026-12-03T09:00:00Z"
        .parse::<jiff::Timestamp>()
        .unwrap()
        .as_microsecond()
}

fn settings(extract: bool) -> String {
    format!(
        "memory:\n  engine: sqlite\n  extract: {extract}\n  extract_model: fake/extract\ntime:\n  tz: Europe/Moscow\ndefault_model: {M}\nmodules:\n  productivity:\n    enabled: true\n"
    )
}

async fn start(extract: bool, events: Option<Vec<Event>>) -> Harness {
    let home = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(home.path().join("config")).unwrap();
    std::fs::write(home.path().join("config/settings.yaml"), settings(extract)).unwrap();
    let clock = Arc::new(AtomicI64::new(thursday()));
    let (model, calls) = common::fake_model();
    common::start_opts(home, common::test_tools, model, calls, move |mut o| {
        o.clock = Arc::new(move || clock.load(Ordering::SeqCst));
        match events {
            Some(ev) => {
                let dav = Arc::new(FakeSource::new(
                    vec![CalendarInfo {
                        source_id: "work".into(),
                        name: "Work".into(),
                        color: None,
                    }],
                    ev,
                ));
                o.with_calendar(lhd::calendar::Backends {
                    event_store: Arc::new(FakeEventStore::new(
                        Access::NotDetermined,
                        Access::FullAccess,
                    )),
                    secrets: Arc::new(MemoryStore::new()),
                    caldav: Arc::new(FakeCalDav::new(dav, "pw")),
                    timing: lhd::calendar::Timing::default(),
                })
            }
            None => o,
        }
    })
    .await
}

async fn ok<T: serde::de::DeserializeOwned>(r: reqwest::Response) -> T {
    let s = r.status();
    let t = r.text().await.unwrap();
    assert!(s.is_success(), "{s}: {t}");
    serde_json::from_str(&t).unwrap_or_else(|e| panic!("{e}: {t}"))
}

async fn post(h: &Harness, path: &str, body: Value) -> reqwest::Response {
    h.post(path).json(&body).send().await.unwrap()
}

async fn get<T: serde::de::DeserializeOwned>(h: &Harness, path: &str) -> T {
    ok(h.get(path).send().await.unwrap()).await
}

fn enc(s: &str) -> String {
    s.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

async fn person(h: &Harness, body: Value) -> PersonDetail {
    ok(post(h, "/v1/people", body).await).await
}

async fn facts(h: &Harness, query: &str) -> Vec<MemoryFact> {
    get::<FactList>(h, &format!("/v1/memory/facts{query}"))
        .await
        .facts
}

/// One `memory_remember` call after «запомни» in a new thread: the «Сделано» line and the
/// result (no card: change undoable-actions).
async fn remember(h: &Harness, args: Value) -> (String, Value) {
    let t = h.create().await;
    h.say(&t.id, "запомни", Some(M)).await;
    h.calls
        .next()
        .await
        .call_tools(&[("r1", "memory_remember", args)]);
    let c = h.calls.next().await;
    let (content, is_error) = c.result("r1");
    assert!(!is_error, "{content}");
    c.answer(&["ок"]);
    let evs = h.wait_until(&t.id, is_end).await;
    assert!(
        !evs.iter()
            .any(|e| e.kind.type_name() == "approval_requested"),
        "no card"
    );
    let line = evs
        .iter()
        .find_map(|e| match &e.kind {
            EventKind::ActionDone { summary, .. } => Some(summary.clone()),
            _ => None,
        })
        .unwrap_or_default();
    (line, serde_json::from_str(&content).unwrap())
}

/// memory-facts "Remembering the same fact twice stores it once".
#[tokio::test]
async fn remembering_the_same_fact_twice_stores_it_once() {
    let h = start(false, None).await;
    let (_, first) = remember(&h, json!({"text": "Пишу отчёты по ГОСТ"})).await;
    assert!(first["already_remembered"].is_null(), "{first}");
    let (line, again) = remember(&h, json!({"text": "Пишет отчёты по ГОСТ"})).await;
    assert_eq!(again["already_remembered"], json!(true), "{again}");
    assert!(line.starts_with("Уже помню: "), "{line}");
    assert_eq!(again["fact_id"], first["fact_id"]);
    assert!(
        again["message"].as_str().unwrap().contains("уже помню"),
        "{again}"
    );
    let all = facts(&h, "?history=true").await;
    assert_eq!(all.len(), 1, "one fact: {all:#?}");
    // a different fact is still stored
    let (_, other) = remember(&h, json!({"text": "Не пишу отчёты по ГОСТ"})).await;
    assert!(other["already_remembered"].is_null(), "{other}");
    assert_eq!(facts(&h, "").await.len(), 2);
}

/// memory-facts "Remembered fact about a person goes to the person, private".
#[tokio::test]
async fn remembered_fact_about_a_person_goes_to_the_person() {
    let h = start(false, None).await;
    let ivan = person(&h, json!({"name": "Иван Петров"})).await;
    let (card, r) = remember(
        &h,
        json!({"text": "Иван Петров ищет дизайнера", "kind": "fact"}),
    )
    .await;
    assert_eq!(card, "Запомнил: Иван Петров ищет дизайнера");
    assert_eq!(r["person"]["id"], json!(ivan.person.id));
    let f: MemoryFact = get(
        &h,
        &format!("/v1/memory/facts/{}", r["fact_id"].as_str().unwrap()),
    )
    .await;
    assert!(
        f.private && f.kind == "person" && f.scope == "user",
        "{f:#?}"
    );
    assert!(f.entities.contains(&ivan.person.id), "{f:#?}");
    let d: PersonDetail = get(&h, &format!("/v1/people/{}", ivan.person.id)).await;
    assert!(d.facts.iter().any(|x| x.id == f.id), "on the person page");
    // the person page already says it: not stored again
    let (_, again) = remember(
        &h,
        json!({"text": "Ищет дизайнера", "entities": ["Иван Петров"]}),
    )
    .await;
    assert_eq!(again["already_remembered"], json!(true), "{again}");
}

/// memory-facts "Project memory never stores a public fact about a person".
#[tokio::test]
async fn project_memory_never_stores_a_public_fact_about_a_person() {
    let h = start(false, None).await;
    person(&h, json!({"name": "Иван Петров"})).await;
    let f: MemoryFact = ok(post(
        &h,
        "/v1/memory/facts",
        json!({"text": "Иван Петров — ищет дизайнера", "scope": "project:p1"}),
    )
    .await)
    .await;
    assert!(f.private, "{f:#?}");
    let own: MemoryFact = ok(post(
        &h,
        "/v1/memory/facts",
        json!({"text": "Сборка через make", "scope": "project:p1"}),
    )
    .await)
    .await;
    assert!(!own.private);
}

/// memory-facts "Cleanup marks old person facts in project memory private".
#[tokio::test]
async fn cleanup_marks_old_person_facts_in_project_memory_private() {
    let h = start(false, None).await;
    // written before the person existed, as on the Air
    let old: MemoryFact = ok(post(
        &h,
        "/v1/memory/facts",
        json!({"text": "Иван Петров — ищет дизайнера; телефон: +7 900 000-00-00", "scope": "project:p1"}),
    )
    .await)
    .await;
    assert!(!old.private);
    let keep: MemoryFact = ok(post(
        &h,
        "/v1/memory/facts",
        json!({"text": "Сборка через make", "scope": "project:p1"}),
    )
    .await)
    .await;
    person(&h, json!({"name": "Иван Петров"})).await;
    let dry: PeopleFactsPrivatized =
        ok(post(&h, "/v1/memory/privatize-people", json!({})).await).await;
    assert!(!dry.applied);
    assert_eq!(
        dry.facts.iter().map(|f| f.id.as_str()).collect::<Vec<_>>(),
        [old.id.as_str()]
    );
    let f: MemoryFact = get(&h, &format!("/v1/memory/facts/{}", old.id)).await;
    assert!(!f.private, "a dry run changes nothing");
    let done: PeopleFactsPrivatized =
        ok(post(&h, "/v1/memory/privatize-people", json!({"apply": true})).await).await;
    assert!(done.applied && done.facts.len() == 1 && done.facts[0].private);
    let f: MemoryFact = get(&h, &format!("/v1/memory/facts/{}", old.id)).await;
    assert!(f.private);
    let k: MemoryFact = get(&h, &format!("/v1/memory/facts/{}", keep.id)).await;
    assert!(!k.private);
    let again: PeopleFactsPrivatized =
        ok(post(&h, "/v1/memory/privatize-people", json!({})).await).await;
    assert!(again.facts.is_empty());
}

/// memory-review "Extracted fact about a person becomes a private person fact".
#[tokio::test]
async fn extracted_fact_about_a_person_is_private() {
    let h = start(true, None).await;
    let ivan = person(&h, json!({"name": "Иван Петров"})).await;
    let t = h.create().await;
    h.say(&t.id, "встретил Ивана Петрова, он ищет дизайнера", Some(M))
        .await;
    h.calls.next().await.answer(&["Записал."]);
    h.wait_until(&t.id, is_end).await;
    let x = h.calls.next().await;
    x.answer(&[&json!({"candidates": [
        {"text": "Иван Петров — ищет дизайнера", "kind": "fact", "entities": [], "private": false, "replaces_fact_id": null}
    ]})
    .to_string()]);
    let mut c: Vec<MemoryCandidate> = Vec::new();
    for _ in 0..250 {
        c = get::<CandidateList>(&h, "/v1/memory/candidates")
            .await
            .candidates;
        if !c.is_empty() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert_eq!(c.len(), 1);
    assert!(c[0].private && c[0].kind == "person", "{c:#?}");
    assert!(c[0].entities.contains(&ivan.person.id), "{c:#?}");
}

/// people "First name resolves to the only person with it" and ambiguity over the API.
#[tokio::test]
async fn first_name_resolves_over_the_api() {
    let h = start(false, None).await;
    let ivan = person(&h, json!({"name": "Иван Петров"})).await;
    let d: PersonDetail = get(&h, &format!("/v1/people/{}", enc("Иван"))).await;
    assert_eq!(d.person.id, ivan.person.id);
    let r: Resolved = get(&h, &format!("/v1/people/resolve?name={}", enc("Ивана"))).await;
    assert_eq!((r.status.as_str(), r.candidates.len()), ("one", 1));
    person(&h, json!({"name": "Иван Сидоров"})).await;
    let resp = h
        .get(&format!("/v1/people/{}", enc("Иван")))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 409);
    let e: lh_proto::ApiError = resp.json().await.unwrap();
    assert_eq!(e.error.code, "ambiguous");
    assert!(
        e.error.message.contains("Иван Сидоров"),
        "{}",
        e.error.message
    );
    let r: Resolved = get(&h, &format!("/v1/people/resolve?name={}", enc("Иван"))).await;
    assert_eq!((r.status.as_str(), r.candidates.len()), ("many", 2));
}

/// people "Attendee without email matches by name".
#[tokio::test]
async fn attendee_without_email_matches_by_name() {
    let ts = |s: &str| s.parse::<jiff::Timestamp>().unwrap();
    let ev = |title: &str, start: &str, name: &str| Event {
        calendar: "work".into(),
        uid: format!("{title}@x"),
        instance: start.into(),
        title: title.into(),
        location: None,
        when: When::Timed {
            start: ts(start),
            end: ts(start),
        },
        tz: None,
        status: Status::Confirmed,
        transparency: None,
        recurring: false,
        attendees: vec![Attendee {
            name: Some(name.into()),
            email: None,
        }],
    };
    let h = start(
        false,
        Some(vec![
            ev("Кофе", "2026-11-30T08:00:00Z", "Ваня"),
            ev("Чужая", "2026-12-01T08:00:00Z", "Пётр"),
        ]),
    )
    .await;
    ok::<Value>(post(&h, "/v1/calendar/accounts", json!({"kind": "caldav", "url": "https://dav.example.com/", "username": "me", "password": "pw"})).await).await;
    ok::<Value>(
        h.get("/v1/calendar/events?from=2026-11-01&to=2026-12-31")
            .send()
            .await
            .unwrap(),
    )
    .await;
    let p = person(&h, json!({"name": "Иван Петров", "aliases": ["Ваня"]})).await;
    let d: PersonDetail = get(&h, &format!("/v1/people/{}", p.person.id)).await;
    assert!(d.emails.is_empty());
    assert_eq!(d.person.last_contact.as_deref(), Some("2026-11-30"));
    assert_eq!(d.person.contact_count, 1);
}
