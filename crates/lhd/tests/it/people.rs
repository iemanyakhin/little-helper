//! people scenarios (change add-people-v0) over HTTP with a fixed clock and a fake (cloud)
//! model: aliases, merge/split with provenance, last contact computed by code, waiting items
//! linked to persons, capture review, privacy for cloud models, calendar attendees, Relate.

use crate::common;

use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::Duration;

use lh_calendar::fake::{FakeCalDav, FakeSource};
use lh_calendar::{Attendee, CalendarInfo, Event, Status, When};
use lh_platform::calendar::{Access, FakeEventStore};
use lh_platform::secrets::MemoryStore;
use lh_proto::people::{
    InteractionView, PeopleList, PeopleProposal, PersonDetail, ProposalAccepted, ProposalList,
    Resolved,
};
use lh_proto::{MemoryFact, TaskItem};
use serde_json::{Value, json};

use common::{Harness, is_end};

/// 2026-12-03T12:00 Europe/Moscow (Thursday).
fn thursday() -> i64 {
    "2026-12-03T09:00:00Z"
        .parse::<jiff::Timestamp>()
        .unwrap()
        .as_microsecond()
}

const SQLITE: &str = "memory:\n  engine: sqlite\n  extract: false\ntime:\n  tz: Europe/Moscow\ndefault_model: fake/m\nmodules:\n  productivity:\n    enabled: true\n";
const RELATE: &str = "memory:\n  engine: relate\n  extract: false\ntime:\n  tz: Europe/Moscow\ndefault_model: fake/m\nmodules:\n  productivity:\n    enabled: true\n";

fn home(yaml: &str) -> tempfile::TempDir {
    let home = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(home.path().join("config")).unwrap();
    std::fs::write(home.path().join("config/settings.yaml"), yaml).unwrap();
    home
}

async fn start_yaml(yaml: &str) -> Harness {
    start_with_calendar(yaml, None).await
}

async fn start_with_calendar(yaml: &str, events: Option<Vec<Event>>) -> Harness {
    let clock = Arc::new(AtomicI64::new(thursday()));
    let (model, calls) = common::fake_model();
    common::start_opts(
        home(yaml),
        common::test_tools,
        model,
        calls,
        move |mut o| {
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
        },
    )
    .await
}

async fn ok<T: serde::de::DeserializeOwned>(r: reqwest::Response) -> T {
    let s = r.status();
    let t = r.text().await.unwrap();
    assert!(s.is_success(), "{s}: {t}");
    serde_json::from_str(&t).unwrap_or_else(|e| panic!("{e}: {t}"))
}

async fn error_code(r: reqwest::Response) -> (u16, String, String) {
    let s = r.status().as_u16();
    let e: lh_proto::ApiError = r.json().await.unwrap();
    (s, e.error.code, e.error.message)
}

async fn post(h: &Harness, path: &str, body: Value) -> reqwest::Response {
    h.post(path).json(&body).send().await.unwrap()
}

async fn patch(h: &Harness, path: &str, body: Value) -> reqwest::Response {
    h.http
        .patch(h.url(path))
        .bearer_auth(&h.token)
        .json(&body)
        .send()
        .await
        .unwrap()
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

async fn show(h: &Harness, name: &str) -> PersonDetail {
    get(h, &format!("/v1/people/{}", enc(name))).await
}

/// people "Alias resolution" over the API.
#[tokio::test]
async fn alias_resolution() {
    let h = start_yaml(SQLITE).await;
    let ivan = person(
        &h,
        json!({"name": "Иван Петров", "aliases": ["Ваня", "Иван"]}),
    )
    .await;
    assert!(ivan.person.private, "a new person is private");
    let other = person(
        &h,
        json!({"name": "Иван Сидоров", "aliases": ["Иван"], "emails": ["Ivan@Sidorov.ru"]}),
    )
    .await;
    assert_eq!(show(&h, "ВАНЯ").await.person.id, ivan.person.id);
    assert_eq!(
        show(&h, "Ивана Петрова").await.person.id,
        ivan.person.id,
        "case form"
    );
    assert_eq!(show(&h, "ivan@sidorov.ru").await.person.id, other.person.id);
    let (s, code, msg) = error_code(
        h.get(&format!("/v1/people/{}", enc("Иван")))
            .send()
            .await
            .unwrap(),
    )
    .await;
    assert_eq!((s, code.as_str()), (409, "ambiguous"), "{msg}");
    assert!(
        msg.contains("Иван Петров") && msg.contains("Иван Сидоров"),
        "{msg}"
    );
    let (s, _, _) = error_code(
        h.get(&format!("/v1/people/{}", enc("Ванечка")))
            .send()
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(s, 404, "diminutives are never guessed");
    let r: Resolved = get(&h, &format!("/v1/people/resolve?name={}", enc("иван"))).await;
    assert_eq!((r.status.as_str(), r.candidates.len()), ("many", 2));
    // aliases are added and removed explicitly
    let d: PersonDetail = ok(post(
        &h,
        &format!("/v1/people/{}/aliases", ivan.person.id),
        json!({"add": ["Ванечка"], "remove": ["Иван"]}),
    )
    .await)
    .await;
    assert!(d.person.aliases.contains(&"Ванечка".to_string()));
    assert_eq!(show(&h, "Иван").await.person.id, other.person.id);
    let l: PeopleList = get(&h, "/v1/people?q=ван").await;
    assert_eq!(l.people.len(), 2);
}

/// people "Merge and split keep provenance".
#[tokio::test]
async fn merge_and_split_keep_provenance() {
    let h = start_yaml(SQLITE).await;
    let a = person(&h, json!({"name": "Иван Петров"})).await;
    let b = person(&h, json!({"name": "Ваня", "aliases": ["Ванечка"]})).await;
    let f: MemoryFact = ok(post(
        &h,
        &format!("/v1/people/{}/notes", b.person.id),
        json!({"text": "Ищет дизайнера"}),
    )
    .await)
    .await;
    assert!(f.private, "notes about people are private");
    let i: InteractionView = ok(post(
        &h,
        "/v1/people/interactions",
        json!({"people": ["Ваня"], "kind": "meeting", "date": "2026-11-20"}),
    )
    .await)
    .await;
    let m: PersonDetail = ok(post(
        &h,
        &format!("/v1/people/{}/merge", a.person.id),
        json!({"from": "Ванечка"}),
    )
    .await)
    .await;
    assert_eq!(m.person.id, a.person.id);
    assert_eq!(m.merged.len(), 1);
    assert_eq!(m.facts.len(), 1, "the fact follows the merge");
    assert_eq!(m.facts[0].source, lh_proto::FactSource::Manual);
    assert_eq!(m.interactions[0].id, i.id);
    assert_eq!(
        m.interactions[0].people[0].id, a.person.id,
        "shown as the root"
    );
    assert_eq!(show(&h, "Ванечка").await.person.id, a.person.id);
    let l: PeopleList = get(&h, "/v1/people").await;
    assert_eq!(l.people.len(), 1);
    let s: PersonDetail = ok(post(&h, "/v1/people/Ваня/split", json!({})).await).await;
    assert_eq!(s.person.id, b.person.id);
    assert_eq!(s.facts.len(), 1, "the fact goes back");
    assert_eq!(s.interactions.len(), 1);
    assert!(show(&h, &a.person.id).await.facts.is_empty());
}

/// people "Last contact is computed by code".
#[tokio::test]
async fn last_contact_with_fixed_clock() {
    let h = start_yaml(SQLITE).await;
    person(&h, json!({"name": "Олег"})).await;
    let l: PeopleList = get(&h, "/v1/people").await;
    assert_eq!(
        (l.today.as_str(), l.people[0].last_contact.clone()),
        ("2026-12-03", None)
    );
    for (date, when) in [
        (Some("2026-11-20"), None),
        (None, Some("вчера")),
        (Some("2026-12-10"), None),
    ] {
        ok::<InteractionView>(
            post(
                &h,
                "/v1/people/interactions",
                json!({"people": ["Олег"], "date": date, "when": when}),
            )
            .await,
        )
        .await;
    }
    let p = show(&h, "Олег").await.person;
    assert_eq!(p.last_contact.as_deref(), Some("2026-12-02"));
    assert_eq!(p.days_since_contact, Some(1));
    assert_eq!(p.contact_count, 2, "a future date is no contact yet");
    let (s, _, _) =
        error_code(post(&h, "/v1/people/interactions", json!({"people": ["Никто"]})).await).await;
    assert_eq!(s, 404);
}

/// people "Waiting items link to a person".
#[tokio::test]
async fn waiting_resolves_to_person() {
    let h = start_yaml(SQLITE).await;
    let oleg = person(&h, json!({"name": "Олег Иванов", "aliases": ["Олег"]})).await;
    let r = post(
        &h,
        "/v1/tasks",
        json!({"title": "Прислать смету", "list": "waiting", "waiting_on": "олег"}),
    )
    .await;
    assert_eq!(r.status(), 201);
    let it: TaskItem = r.json().await.unwrap();
    let it: TaskItem = get(&h, &format!("/v1/tasks/{}", it.id)).await;
    assert_eq!(it.waiting_on.as_deref(), Some("олег"), "the string stays");
    assert_eq!(
        it.waiting_person_id.as_deref(),
        Some(oleg.person.id.as_str())
    );
    let unknown: TaskItem = ok(post(
        &h,
        "/v1/tasks",
        json!({"title": "Ответ", "list": "waiting", "waiting_on": "Пётр"}),
    )
    .await)
    .await;
    assert_eq!(unknown.waiting_person_id, None);
    let d = show(&h, "Олег").await;
    assert_eq!(d.waiting.len(), 1);
    assert_eq!(d.person.open_waiting, 1);
    // linking by hand
    let p = person(&h, json!({"name": "Пётр"})).await;
    let linked: TaskItem = ok(patch(
        &h,
        &format!("/v1/tasks/{}", unknown.id),
        json!({"waiting_person_id": "Пётр"}),
    )
    .await)
    .await;
    assert_eq!(
        linked.waiting_person_id.as_deref(),
        Some(p.person.id.as_str())
    );
}

/// The waiting people line of the brief (productivity module on).
#[tokio::test]
async fn brief_names_people_with_waiting_items() {
    let h = start_yaml(SQLITE).await;
    person(&h, json!({"name": "Олег"})).await;
    ok::<TaskItem>(
        post(
            &h,
            "/v1/tasks",
            json!({"title": "Прислать смету", "list": "waiting", "waiting_on": "Олег"}),
        )
        .await,
    )
    .await;
    let req = {
        let r = h.post("/v1/briefs").json(&json!({})).send();
        tokio::spawn(r)
    };
    // the model phrases the brief; a failure falls back to the plain text
    if let Ok(c) = tokio::time::timeout(Duration::from_secs(5), h.calls.next()).await {
        c.fail(lh_models::ErrorKind::Network, "offline");
    }
    let r = req.await.unwrap().unwrap();
    let b: Value = ok(r).await;
    let text = b.to_string();
    assert!(
        text.contains("Ждём от людей") && text.contains("Олег — 1"),
        "{text}"
    );
}

fn capture_answer(names: &[&str]) -> String {
    json!({
        "kind": "meeting",
        "when": "вчера",
        "people": names.iter().map(|n| json!({"name": n})).collect::<Vec<_>>(),
        "note": "Встретились на митапе",
        "facts": [{"person": 0, "text": "Ищет дизайнера"}]
    })
    .to_string()
}

async fn capture(h: &Harness, text: &str, answer: String) -> PeopleProposal {
    let req = tokio::spawn(
        h.post("/v1/people/capture")
            .json(&json!({"text": text}))
            .send(),
    );
    let c = h.calls.next().await;
    c.answer(&[&answer]);
    ok(req.await.unwrap().unwrap()).await
}

/// people "Capture by phrase goes through review".
#[tokio::test]
async fn capture_review_flow_with_mock_model() {
    let h = start_yaml(SQLITE).await;
    let a = person(&h, json!({"name": "Иван Петров", "aliases": ["Иван"]})).await;
    let b = person(&h, json!({"name": "Иван Сидоров", "aliases": ["Иван"]})).await;
    let p = capture(
        &h,
        "вчера встретил Ивана и Машу на митапе, Иван ищет дизайнера",
        capture_answer(&["Иван", "Маша"]),
    )
    .await;
    assert_eq!(p.date, "2026-12-02", "the date is computed by code");
    assert_eq!(
        p.people[0].candidates.len(),
        2,
        "two Ivans: the user chooses"
    );
    assert_eq!(
        (p.people[1].id.clone(), p.people[1].candidates.len()),
        (None, 0),
        "Маша is new"
    );
    // nothing is stored before accept
    assert_eq!(get::<PeopleList>(&h, "/v1/people").await.people.len(), 2);
    let l: ProposalList = get(&h, "/v1/people/proposals").await;
    assert_eq!(l.proposals.len(), 1);
    let (s, code, _) = error_code(
        post(
            &h,
            &format!("/v1/people/proposals/{}/accept", p.id),
            json!({}),
        )
        .await,
    )
    .await;
    assert_eq!((s, code.as_str()), (409, "ambiguous"));
    let acc: ProposalAccepted = ok(post(
        &h,
        &format!("/v1/people/proposals/{}/accept", p.id),
        json!({"people": [{"id": b.person.id, "name": "Иван"}, {"name": "Маша"}]}),
    )
    .await)
    .await;
    assert_eq!(acc.created.len(), 1);
    assert_eq!(acc.interaction.date, "2026-12-02");
    assert!(acc.facts[0].private);
    let d = show(&h, &b.person.id).await;
    assert_eq!(d.facts[0].text, "Ищет дизайнера");
    assert_eq!(d.person.days_since_contact, Some(1));
    assert!(show(&h, &a.person.id).await.interactions.is_empty());
    assert!(
        get::<ProposalList>(&h, "/v1/people/proposals")
            .await
            .proposals
            .is_empty()
    );
    // a rejected proposal changes nothing
    let p = capture(&h, "говорил с Машей", capture_answer(&["Маша"])).await;
    ok::<Value>(
        post(
            &h,
            &format!("/v1/people/proposals/{}/reject", p.id),
            json!({}),
        )
        .await,
    )
    .await;
    assert_eq!(show(&h, "Маша").await.interactions.len(), 1);
}

async fn tool_result(h: &Harness, tool: &str, args: Value) -> (String, bool) {
    let th = h.create().await;
    h.say(&th.id, "кто это?", Some("fake/m")).await;
    let c = h.calls.next().await;
    c.call_tools(&[("c1", tool, args)]);
    let c = h.calls.next().await;
    let r = c.result("c1");
    c.answer(&["ok"]);
    h.wait_event(&th.id, is_end).await;
    r
}

/// people "Private by default": cloud models see no private person or fact.
#[tokio::test]
async fn privacy_for_cloud_models() {
    let h = start_yaml(SQLITE).await;
    let p = person(&h, json!({"name": "Иван"})).await;
    ok::<MemoryFact>(
        post(
            &h,
            &format!("/v1/people/{}/notes", p.person.id),
            json!({"text": "Болеет"}),
        )
        .await,
    )
    .await;
    let (out, err) = tool_result(&h, "person_show", json!({"name": "Иван"})).await;
    assert!(err && out.contains("private"), "{out}");
    let (out, _) = tool_result(&h, "people_search", json!({})).await;
    assert!(
        !out.contains("Иван") && out.contains("private_hidden"),
        "{out}"
    );
    // the user marks the person non-private; the private fact still stays local
    ok::<PersonDetail>(
        patch(
            &h,
            &format!("/v1/people/{}", p.person.id),
            json!({"private": false}),
        )
        .await,
    )
    .await;
    ok::<MemoryFact>(
        post(
            &h,
            &format!("/v1/people/{}/notes", p.person.id),
            json!({"text": "Любит чай", "private": false}),
        )
        .await,
    )
    .await;
    let (out, err) = tool_result(&h, "person_show", json!({"name": "Иван"})).await;
    assert!(!err, "{out}");
    assert!(
        out.contains("Любит чай") && !out.contains("Болеет"),
        "{out}"
    );
    assert!(out.contains("1 личных фактов скрыто"), "{out}");
    // the memory block of a cloud call never has private facts (existing rule) and MCP
    // shows no private facts either: person facts are private by default
    let facts: lh_proto::FactList = get(&h, "/v1/memory/facts").await;
    let private: Vec<bool> = facts.facts.iter().map(|f| f.private).collect();
    assert_eq!(private.iter().filter(|p| **p).count(), 1);
}

/// people "Interaction tool asks first".
#[tokio::test]
async fn interaction_add_needs_approval() {
    let h = start_yaml(SQLITE).await;
    person(&h, json!({"name": "Олег", "private": false})).await;
    let th = h.create().await;
    h.say(
        &th.id,
        "запиши, что вчера созванивался с Олегом",
        Some("fake/m"),
    )
    .await;
    let c = h.calls.next().await;
    c.call_tools(&[(
        "c1",
        "interaction_add",
        json!({"people": ["Олега"], "kind": "conversation", "when": "вчера"}),
    )]);
    let c = h.calls.next().await;
    let (out, err) = c.result("c1");
    assert!(!err, "{out}");
    c.answer(&["ok"]);
    let evs = h.wait_until(&th.id, is_end).await;
    let d = show(&h, "Олег").await;
    assert_eq!(d.interactions.len(), 1);
    assert_eq!(d.interactions[0].date, "2026-12-02");
    assert!(matches!(
        d.interactions[0].source,
        lh_proto::people::InteractionSource::Chat { .. }
    ));
    // no card; undo deletes the record (change undoable-actions)
    assert!(
        !evs.iter()
            .any(|e| e.kind.type_name() == "approval_requested")
    );
    let undo_id = evs
        .iter()
        .find_map(|e| match &e.kind {
            lh_proto::EventKind::ActionDone {
                summary, undo_id, ..
            } => {
                assert_eq!(summary, "Записал встречу: Олег");
                undo_id.clone()
            }
            _ => None,
        })
        .unwrap();
    let r = h.post(&format!("/v1/undo/{undo_id}")).send().await.unwrap();
    assert_eq!(r.status(), 200);
    assert_eq!(show(&h, "Олег").await.interactions.len(), 0);
}

/// people "Calendar meetings count as contacts" (attendee emails).
#[tokio::test]
async fn calendar_attendees_count() {
    let ts = |s: &str| s.parse::<jiff::Timestamp>().unwrap();
    let ev = |title: &str, start: &str, email: &str| Event {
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
            name: Some("Anna K".into()),
            email: Some(email.into()),
        }],
    };
    let h = start_with_calendar(
        SQLITE,
        Some(vec![
            ev("Ревью", "2026-11-23T08:00:00Z", "anna@example.com"),
            ev("Планирование", "2026-12-08T08:00:00Z", "anna@example.com"),
            ev("Чужая", "2026-12-01T08:00:00Z", "bob@example.com"),
        ]),
    )
    .await;
    ok::<Value>(post(&h, "/v1/calendar/accounts", json!({"kind": "caldav", "url": "https://dav.example.com/", "username": "me", "password": "pw"})).await).await;
    // fill the cache for the weeks around today
    ok::<Value>(
        h.get("/v1/calendar/events?from=2026-11-01&to=2026-12-31")
            .send()
            .await
            .unwrap(),
    )
    .await;
    person(&h, json!({"name": "Анна", "emails": ["Anna@Example.com"]})).await;
    let d = show(&h, "Анна").await;
    assert_eq!(d.person.last_contact.as_deref(), Some("2026-11-23"));
    assert_eq!(d.person.days_since_contact, Some(10));
    assert_eq!(d.upcoming.len(), 1);
    assert_eq!(d.upcoming[0].title, "Планирование");
    assert!(d.person.next_meeting.is_some());
}

/// people "Same behavior on both engines": the API on the Relate engine.
#[tokio::test]
async fn relate_engine_round_trip() {
    let h = start_yaml(RELATE).await;
    let a = person(&h, json!({"name": "Иван Петров", "aliases": ["Ваня"]})).await;
    let b = person(&h, json!({"name": "Ванечка"})).await;
    ok::<InteractionView>(
        post(
            &h,
            "/v1/people/interactions",
            json!({"people": ["Ванечка"], "date": "2026-11-30"}),
        )
        .await,
    )
    .await;
    let m: PersonDetail = ok(post(
        &h,
        &format!("/v1/people/{}/merge", a.person.id),
        json!({"from": b.person.id}),
    )
    .await)
    .await;
    assert_eq!(m.person.days_since_contact, Some(3));
    let s: PersonDetail =
        ok(post(&h, &format!("/v1/people/{}/split", b.person.id), json!({})).await).await;
    assert_eq!(s.interactions.len(), 1);
    assert_eq!(show(&h, "ваня").await.person.id, a.person.id);
}

/// people "@ persons in the composer": the picker lists people (private ones locked for a
/// cloud model) and a reference to a non-private person reaches the model as a card.
#[tokio::test]
async fn composer_person_refs() {
    let h = start_yaml(SQLITE).await;
    let open = person(&h, json!({"name": "Олег", "private": false})).await;
    let private = person(&h, json!({"name": "Ольга"})).await;
    let s: lh_proto::ContextSearch =
        get(&h, &format!("/v1/composer/context?q={}", enc("ол"))).await;
    let g = s
        .groups
        .iter()
        .find(|g| g.id == "people")
        .expect("people group");
    assert_eq!(g.title, "Люди");
    let locked: Vec<(&str, bool)> = g
        .items
        .iter()
        .map(|i| (i.title.as_str(), i.disabled))
        .collect();
    assert_eq!(locked, [("Олег", false), ("Ольга", true)]);
    let t = h.create().await;
    let r = post(
        &h,
        &format!("/v1/threads/{}/messages", t.id),
        json!({"text": "x", "context_refs": [{"kind": "person", "id": private.person.id}]}),
    )
    .await;
    assert_eq!(r.status(), 403);
    let r = post(&h, &format!("/v1/threads/{}/messages", t.id), json!({"text": "что сказать Олегу?", "context_refs": [{"kind": "person", "id": open.person.id}]})).await;
    assert!(r.status().is_success());
    let c = h.calls.next().await;
    let all: String = c.messages().into_iter().map(|(_, t)| t).collect();
    assert!(
        all.contains("Человек: Олег") && all.contains("контактов не было"),
        "{all}"
    );
    c.answer(&["ok"]);
}

/// people-ux-p1 "Prepare for a meeting": the meeting, facts, waiting items and the last
/// interactions are picked by code; the model only phrases the summary and the topics.
#[tokio::test]
async fn prepare_for_a_meeting() {
    let ts = |s: &str| s.parse::<jiff::Timestamp>().unwrap();
    let ev = Event {
        calendar: "work".into(),
        uid: "plan@x".into(),
        instance: "2026-12-08T08:00:00Z".into(),
        title: "Планирование".into(),
        location: None,
        when: When::Timed {
            start: ts("2026-12-08T08:00:00Z"),
            end: ts("2026-12-08T09:00:00Z"),
        },
        tz: None,
        status: Status::Confirmed,
        transparency: None,
        recurring: false,
        attendees: vec![Attendee {
            name: Some("Anna K".into()),
            email: Some("anna@example.com".into()),
        }],
    };
    let h = start_with_calendar(SQLITE, Some(vec![ev])).await;
    ok::<Value>(post(&h, "/v1/calendar/accounts", json!({"kind": "caldav", "url": "https://dav.example.com/", "username": "me", "password": "pw"})).await).await;
    ok::<Value>(
        h.get("/v1/calendar/events?from=2026-11-01&to=2026-12-31")
            .send()
            .await
            .unwrap(),
    )
    .await;
    let anna = person(
        &h,
        json!({"name": "Анна", "emails": ["anna@example.com"], "private": false}),
    )
    .await;
    let id = anna.person.id.clone();
    ok::<Value>(
        post(
            &h,
            &format!("/v1/people/{id}/notes"),
            json!({"text": "Анна ведёт отчёт Q4", "private": false}),
        )
        .await,
    )
    .await;
    ok::<Value>(
        post(
            &h,
            "/v1/people/interactions",
            json!({"people": [id], "kind": "conversation", "date": "2026-11-30", "note": "обсудили сроки"}),
        )
        .await,
    )
    .await;
    ok::<TaskItem>(
        post(
            &h,
            "/v1/tasks",
            json!({"title": "Цифры по бюджету", "list": "waiting", "waiting_on": "Анна"}),
        )
        .await,
    )
    .await;
    let req = tokio::spawn(h.post(&format!("/v1/people/{id}/prepare")).send());
    let c = h.calls.next().await;
    let asked = serde_json::to_string(&c.req.messages).unwrap();
    for part in [
        "отчёт Q4",
        "обсудили сроки",
        "Цифры по бюджету",
        "Планирование",
    ] {
        assert!(asked.contains(part), "{part} in {asked}");
    }
    c.answer(&[
        &json!({"summary": "Анна ведёт отчёт Q4.", "topics": ["бюджет", "сроки"]}).to_string(),
    ]);
    let p: lh_proto::people::PersonPrep = ok(req.await.unwrap().unwrap()).await;
    assert_eq!(
        p.meeting.as_ref().map(|m| m.title.as_str()),
        Some("Планирование")
    );
    assert_eq!(p.facts.len(), 1);
    assert_eq!(p.waiting.len(), 1);
    assert_eq!(p.recent.len(), 1);
    assert_eq!(p.summary.as_deref(), Some("Анна ведёт отчёт Q4."));
    assert_eq!(p.topics, vec!["бюджет", "сроки"]);
    assert_eq!(p.model.as_deref(), Some("fake/m"));

    // a private person is not sent to a cloud model: the lists alone, with a note
    let olga = person(&h, json!({"name": "Ольга"})).await;
    assert!(olga.person.private);
    let r = tokio::time::timeout(
        Duration::from_secs(10),
        h.post(&format!("/v1/people/{}/prepare", olga.person.id))
            .send(),
    )
    .await
    .expect("no model call for a private person")
    .unwrap();
    let p: lh_proto::people::PersonPrep = ok(r).await;
    assert!(p.summary.is_none() && p.model.is_none());
    assert!(p.note.unwrap().contains("личный"));
}

/// today-meeting-prep "Today's meetings name the known people": by attendee email or an exact
/// name, persons only, today only, cancelled meetings left out.
#[tokio::test]
async fn todays_meetings_name_the_known_people() {
    let ts = |s: &str| s.parse::<jiff::Timestamp>().unwrap();
    let ev = |title: &str, start: &str, who: Attendee, status: Status| Event {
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
        status,
        transparency: None,
        recurring: false,
        attendees: vec![who],
    };
    let mail = |m: &str| Attendee {
        name: None,
        email: Some(m.into()),
    };
    let named = |n: &str| Attendee {
        name: Some(n.into()),
        email: None,
    };
    let h = start_with_calendar(
        SQLITE,
        Some(vec![
            ev(
                "Созвон",
                "2026-12-03T10:00:00Z",
                mail("anna@example.com"),
                Status::Confirmed,
            ),
            ev(
                "Обед",
                "2026-12-03T11:00:00Z",
                named("Олег"),
                Status::Confirmed,
            ),
            ev(
                "Чужая",
                "2026-12-03T12:00:00Z",
                mail("bob@example.com"),
                Status::Confirmed,
            ),
            ev(
                "Отменили",
                "2026-12-03T13:00:00Z",
                mail("anna@example.com"),
                Status::Cancelled,
            ),
            ev(
                "Завтра",
                "2026-12-04T10:00:00Z",
                mail("anna@example.com"),
                Status::Confirmed,
            ),
            ev(
                "Совет",
                "2026-12-03T14:00:00Z",
                named("Acme"),
                Status::Confirmed,
            ),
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
    let anna = person(&h, json!({"name": "Анна", "emails": ["anna@example.com"]})).await;
    let oleg = person(&h, json!({"name": "Олег"})).await;
    person(&h, json!({"name": "Acme", "kind": "org"})).await;
    let d: lh_proto::people::DayMeetings = get(&h, "/v1/people/meetings").await;
    assert_eq!(d.date, "2026-12-03");
    let got: Vec<(&str, Vec<&str>)> = d
        .meetings
        .iter()
        .map(|m| {
            (
                m.title.as_str(),
                m.people.iter().map(|p| p.id.as_str()).collect(),
            )
        })
        .collect();
    assert_eq!(
        got,
        [
            ("Созвон", vec![anna.person.id.as_str()]),
            ("Обед", vec![oleg.person.id.as_str()])
        ]
    );
    assert_eq!(d.meetings[0].uid, "Созвон@x");
    let d: lh_proto::people::DayMeetings = get(&h, "/v1/people/meetings?date=2026-12-04").await;
    assert_eq!(d.meetings.len(), 1);
    let (s, _, _) = error_code(
        h.get("/v1/people/meetings?date=завтра")
            .send()
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(s, 400);
}
