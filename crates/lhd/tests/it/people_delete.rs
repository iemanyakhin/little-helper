//! people-delete scenarios over HTTP with a fixed clock: a deleted person leaves people,
//! memory and interactions at once (facts erased with every version, shared interactions kept
//! without them, waiting items unlinked); restore within the window brings everything back;
//! `now` and the end of the window leave nothing to restore. Both memory engines.

use crate::common;

use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};

use lh_proto::people::{DeletedPeople, InteractionView, PersonDeleted, PersonDetail};
use lh_proto::{FactList, MemoryFact, TaskItem};
use serde_json::{Value, json};

use common::Harness;

const DAY_US: i64 = 86_400_000_000;

fn yaml(engine: &str) -> String {
    format!(
        "memory:\n  engine: {engine}\n  extract: false\ntime:\n  tz: Europe/Moscow\ndefault_model: fake/m\nmodules:\n  productivity:\n    enabled: true\n"
    )
}

/// The harness and its clock (2026-12-03T09:00Z), which a test can step.
async fn start(engine: &str) -> (Harness, Arc<AtomicI64>) {
    let home = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(home.path().join("config")).unwrap();
    std::fs::write(home.path().join("config/settings.yaml"), yaml(engine)).unwrap();
    let clock = Arc::new(AtomicI64::new(
        "2026-12-03T09:00:00Z"
            .parse::<jiff::Timestamp>()
            .unwrap()
            .as_microsecond(),
    ));
    let c = clock.clone();
    let (model, calls) = common::fake_model();
    let h = common::start_opts(home, common::test_tools, model, calls, move |mut o| {
        o.clock = Arc::new(move || c.load(Ordering::SeqCst));
        o
    })
    .await;
    (h, clock)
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

async fn delete(h: &Harness, path: &str) -> reqwest::Response {
    h.http
        .delete(h.url(path))
        .bearer_auth(&h.token)
        .send()
        .await
        .unwrap()
}

async fn status(h: &Harness, path: &str) -> u16 {
    h.get(path).send().await.unwrap().status().as_u16()
}

async fn person(h: &Harness, body: Value) -> PersonDetail {
    ok(post(h, "/v1/people", body).await).await
}

async fn note(h: &Harness, id: &str, text: &str) -> MemoryFact {
    ok(post(
        h,
        &format!("/v1/people/{id}/notes"),
        json!({ "text": text }),
    )
    .await)
    .await
}

async fn meet(h: &Harness, people: &[&str]) -> InteractionView {
    ok(post(
        h,
        "/v1/people/interactions",
        json!({"people": people, "kind": "meeting", "date": "2026-11-20", "note": "обед"}),
    )
    .await)
    .await
}

async fn facts(h: &Harness) -> Vec<String> {
    let l: FactList = get(h, "/v1/memory/facts").await;
    l.facts.into_iter().map(|f| f.text).collect()
}

/// Марина (merged with «Мариша») with two facts (one edited: two versions), a meeting with
/// her alone, a meeting with her and Олег, a waiting item on her, and a fact about Олег.
struct World {
    marina: PersonDetail,
    oleg: PersonDetail,
    old_version: String,
    alone: InteractionView,
    shared: InteractionView,
    waiting: TaskItem,
}

async fn world(h: &Harness) -> World {
    let marina = person(h, json!({"name": "Марина Соколова"})).await;
    let marisha = person(h, json!({"name": "Мариша"})).await;
    let oleg = person(h, json!({"name": "Олег"})).await;
    let f = note(h, &marina.person.id, "Ищет дизайнера для лендинга").await;
    let edited: MemoryFact = ok(h
        .http
        .patch(h.url(&format!("/v1/memory/facts/{}", f.id)))
        .bearer_auth(&h.token)
        .json(&json!({"text": "Ищет дизайнера для сайта"}))
        .send()
        .await
        .unwrap())
    .await;
    assert_ne!(edited.id, f.id, "an edit is a new version");
    note(h, &marisha.person.id, "Любит рано вставать").await;
    note(h, &oleg.person.id, "Играет на гитаре").await;
    let alone = meet(h, &["Мариша"]).await;
    let shared = meet(h, &["Марина Соколова", "Олег"]).await;
    let r = post(
        h,
        &format!("/v1/people/{}/merge", marina.person.id),
        json!({"from": "Мариша"}),
    )
    .await;
    assert!(r.status().is_success());
    let waiting: TaskItem = ok(post(
        h,
        "/v1/tasks",
        json!({"title": "Прислать бриф", "list": "waiting", "waiting_on": "Марина Соколова"}),
    )
    .await)
    .await;
    let waiting: TaskItem = get(h, &format!("/v1/tasks/{}", waiting.id)).await;
    assert_eq!(
        waiting.waiting_person_id.as_deref(),
        Some(marina.person.id.as_str())
    );
    World {
        marina,
        oleg,
        old_version: f.id,
        alone,
        shared,
        waiting,
    }
}

/// people-delete "Delete a person erases their data", then "Restore within the window".
async fn delete_and_restore(engine: &str) {
    let (h, _) = start(engine).await;
    let w = world(&h).await;
    let d: PersonDeleted = ok(delete(&h, "/v1/people/Марина%20Соколова").await).await;
    assert_eq!(d.id, w.marina.person.id);
    assert_eq!(d.name, "Марина Соколова");
    assert_eq!(
        (d.facts, d.interactions_removed, d.interactions_detached),
        (2, 1, 1),
        "{d:?}"
    );
    assert!(d.restore_until.is_some());

    // gone everywhere
    assert_eq!(
        status(&h, &format!("/v1/people/{}", w.marina.person.id)).await,
        404
    );
    assert_eq!(
        status(&h, "/v1/people/Мариша").await,
        404,
        "the merged one too"
    );
    let left = facts(&h).await;
    assert_eq!(left, ["Играет на гитаре"], "{left:?}");
    assert_eq!(
        status(&h, &format!("/v1/memory/facts/{}", w.old_version)).await,
        404,
        "every version is erased"
    );
    let oleg: PersonDetail = get(&h, &format!("/v1/people/{}", w.oleg.person.id)).await;
    assert_eq!(oleg.interactions.len(), 1, "the shared meeting stays");
    assert_eq!(oleg.interactions[0].id, w.shared.id);
    assert_eq!(oleg.interactions[0].people.len(), 1, "without Марина");
    let it: TaskItem = get(&h, &format!("/v1/tasks/{}", w.waiting.id)).await;
    assert_eq!(it.waiting_person_id, None, "unlinked");
    assert_eq!(
        it.waiting_on.as_deref(),
        Some("Марина Соколова"),
        "the item stays"
    );
    let del: DeletedPeople = get(&h, "/v1/people/deleted").await;
    assert_eq!(del.people.len(), 1);
    assert_eq!(del.people[0].id, w.marina.person.id);

    // restore
    let back: PersonDetail = ok(post(
        &h,
        &format!("/v1/people/{}/restore", w.marina.person.id),
        json!({}),
    )
    .await)
    .await;
    assert_eq!(back.person.id, w.marina.person.id);
    assert_eq!(back.merged.len(), 1, "the merge is back");
    let mut texts: Vec<&str> = back.facts.iter().map(|f| f.text.as_str()).collect();
    texts.sort();
    assert_eq!(texts, ["Ищет дизайнера для сайта", "Любит рано вставать"]);
    let mut ids: Vec<&str> = back.interactions.iter().map(|i| i.id.as_str()).collect();
    ids.sort();
    let mut want = [w.alone.id.as_str(), w.shared.id.as_str()];
    want.sort();
    assert_eq!(ids, want);
    let shared = back
        .interactions
        .iter()
        .find(|i| i.id == w.shared.id)
        .unwrap();
    assert_eq!(
        shared.people.len(),
        2,
        "Марина is back in the shared meeting"
    );
    assert_eq!(
        status(&h, &format!("/v1/memory/facts/{}", w.old_version)).await,
        200,
        "history is back"
    );
    let it: TaskItem = get(&h, &format!("/v1/tasks/{}", w.waiting.id)).await;
    assert_eq!(
        it.waiting_person_id.as_deref(),
        Some(w.marina.person.id.as_str())
    );
    let del: DeletedPeople = get(&h, "/v1/people/deleted").await;
    assert!(del.people.is_empty());
    // a second restore finds nothing
    let r = post(
        &h,
        &format!("/v1/people/{}/restore", w.marina.person.id),
        json!({}),
    )
    .await;
    assert_eq!(r.status(), 404);
}

#[tokio::test]
async fn delete_a_person_erases_their_data_and_restore_within_the_window() {
    delete_and_restore("sqlite").await;
}

#[tokio::test]
async fn delete_and_restore_with_the_relate_engine() {
    delete_and_restore("relate").await;
}

/// people-delete "Delete at once leaves nothing to restore".
#[tokio::test]
async fn delete_at_once_leaves_nothing_to_restore() {
    let (h, _) = start("sqlite").await;
    let w = world(&h).await;
    let d: PersonDeleted =
        ok(delete(&h, &format!("/v1/people/{}?now=true", w.marina.person.id)).await).await;
    assert_eq!(d.restore_until, None);
    let del: DeletedPeople = get(&h, "/v1/people/deleted").await;
    assert!(del.people.is_empty());
    let r = post(
        &h,
        &format!("/v1/people/{}/restore", w.marina.person.id),
        json!({}),
    )
    .await;
    assert_eq!(r.status(), 404);
    assert_eq!(facts(&h).await, ["Играет на гитаре"]);
    let r = delete(&h, "/v1/people/Олег?now=maybe").await;
    assert_eq!(r.status(), 400);
}

/// people-delete "Restore window ends".
#[tokio::test]
async fn restore_window_ends() {
    let (h, clock) = start("sqlite").await;
    let w = world(&h).await;
    ok::<PersonDeleted>(delete(&h, &format!("/v1/people/{}", w.marina.person.id)).await).await;
    clock.fetch_add(6 * DAY_US, Ordering::SeqCst);
    let del: DeletedPeople = get(&h, "/v1/people/deleted").await;
    assert_eq!(del.people.len(), 1, "still restorable on day 6");
    clock.fetch_add(2 * DAY_US, Ordering::SeqCst);
    let del: DeletedPeople = get(&h, "/v1/people/deleted").await;
    assert!(del.people.is_empty(), "past the window");
    let r = post(
        &h,
        &format!("/v1/people/{}/restore", w.marina.person.id),
        json!({}),
    )
    .await;
    assert_eq!(r.status(), 404);
}

/// Unknown and ambiguous references are refused without deleting anything.
#[tokio::test]
async fn delete_needs_one_person() {
    let (h, _) = start("sqlite").await;
    person(&h, json!({"name": "Иван Петров", "aliases": ["Ваня"]})).await;
    person(&h, json!({"name": "Иван Сидоров", "aliases": ["Ваня"]})).await;
    assert_eq!(delete(&h, "/v1/people/Никто").await.status(), 404);
    assert_eq!(delete(&h, "/v1/people/Ваня").await.status(), 409);
    let l: lh_proto::people::PeopleList = get(&h, "/v1/people").await;
    assert_eq!(l.people.len(), 2);
}
