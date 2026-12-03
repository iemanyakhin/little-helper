//! tasks-capture scenarios over HTTP: Inbox storage, capture without a model, suggested dates
//! anchored at the capture time, CRUD, attachments, change events, module gating of
//! `inbox_add`.

use crate::common;

use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::{Duration, Instant};

use base64::Engine;
use futures::StreamExt;
use lh_proto::{EventKind, InboxChanged, InboxItem, InboxList};
use serde_json::{Value, json};

use common::{Harness, is_end};

const M: &str = "fake/m";

/// 2026-12-01T09:48 Europe/Moscow (Tuesday), µs since the epoch.
fn tuesday_us() -> i64 {
    "2026-12-01T06:48:00Z"
        .parse::<jiff::Timestamp>()
        .unwrap()
        .as_microsecond()
}

fn home_with_settings(yaml: &str) -> tempfile::TempDir {
    let home = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(home.path().join("config")).unwrap();
    std::fs::write(home.path().join("config/settings.yaml"), yaml).unwrap();
    home
}

const SETTINGS: &str = "memory:\n  engine: sqlite\ntime:\n  tz: Europe/Moscow\n";

/// A daemon in Moscow with a clock the test moves.
async fn start_at(now_us: i64) -> (Harness, Arc<AtomicI64>) {
    let clock = Arc::new(AtomicI64::new(now_us));
    let c = clock.clone();
    let (model, calls) = common::fake_model();
    let h = common::start_opts(
        home_with_settings(SETTINGS),
        common::test_tools,
        model,
        calls,
        move |mut o| {
            o.clock = Arc::new(move || c.load(Ordering::SeqCst));
            o
        },
    )
    .await;
    (h, clock)
}

async fn start() -> Harness {
    start_at(tuesday_us()).await.0
}

async fn capture(h: &Harness, body: Value) -> reqwest::Response {
    h.post("/v1/inbox").json(&body).send().await.unwrap()
}

async fn captured(h: &Harness, text: &str) -> InboxItem {
    let r = capture(h, json!({"text": text})).await;
    assert_eq!(r.status(), 201, "{}", r.text().await.unwrap_or_default());
    r.json().await.unwrap()
}

async fn list(h: &Harness, query: &str) -> Vec<InboxItem> {
    let r = h.get(&format!("/v1/inbox{query}")).send().await.unwrap();
    assert_eq!(r.status(), 200);
    r.json::<InboxList>().await.unwrap().items
}

async fn error_code(r: reqwest::Response) -> (u16, String) {
    let s = r.status().as_u16();
    let e: lh_proto::ApiError = r.json().await.unwrap();
    (s, e.error.code)
}

fn b64(bytes: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

/// tasks-capture "Item survives a restart".
#[tokio::test]
async fn item_survives_a_restart() {
    let home = home_with_settings(SETTINGS);
    let (model, calls) = common::fake_model();
    let opts = |m: Arc<dyn lhd::ModelClient>| {
        lhd::Options::new(home.path().join("data"), home.path().join("config"), m)
    };
    let d = lhd::Daemon::open(opts(model.clone())).unwrap();
    let it = d
        .inbox()
        .capture(lhd::inbox::Capture {
            text: "купить молоко".into(),
            channel: "cli".into(),
            ..Default::default()
        })
        .await
        .unwrap();
    d.shutdown().await;
    drop(d);
    let d = lhd::Daemon::open(opts(model)).unwrap();
    let got = d.inbox().get(&it.id).await.unwrap();
    assert_eq!(got, it);
    assert_eq!(got.status, "inbox");
    assert_eq!(got.source.channel, "cli");
    assert!(!calls.pending().await);
}

/// tasks-capture "Capture with no model configured".
#[tokio::test]
async fn capture_with_no_model_configured() {
    let h = start().await;
    let it = captured(&h, "купить подарок маме до пятницы").await;
    assert_eq!(it.status, "inbox");
    assert_eq!(it.text, "купить подарок маме до пятницы");
    assert_eq!(it.source.channel, "api");
    let s = it.suggested_due.unwrap();
    assert_eq!(s.value.as_deref(), Some("2026-12-04"));
    assert_eq!(s.text, "до пятницы");
    assert!(!h.calls.pending().await, "a model was called");
    // an uncovered phrase is recorded, still without a model call
    let it = captured(&h, "созвониться часа через два").await;
    assert_eq!(it.suggested_due, None);
    assert_eq!(it.uncovered.as_deref(), Some("часа через два"));
    assert!(!h.calls.pending().await, "a model was called");
}

/// tasks-capture "Capture is fast".
#[tokio::test]
async fn capture_is_fast() {
    let h = start().await;
    captured(&h, "разогрев").await;
    let mut times = Vec::new();
    for i in 0..10 {
        let t = Instant::now();
        captured(&h, &format!("мысль {i} завтра в 10")).await;
        times.push(t.elapsed());
    }
    times.sort();
    let median = times[times.len() / 2];
    assert!(median < Duration::from_millis(100), "median {median:?}");
}

/// tasks-capture "Weekday deadline", "Time of day" (over the API, zone from settings).
#[tokio::test]
async fn suggestions_use_the_settings_zone() {
    let h = start().await;
    let s = captured(&h, "позвонить Олегу завтра в 10")
        .await
        .suggested_due
        .unwrap();
    assert_eq!(s.value.as_deref(), Some("2026-12-02T10:00:00+03:00"));
    assert_eq!(s.granularity.as_deref(), Some("datetime"));
    assert_eq!(
        captured(&h, "идея: подкаст про GTD").await.suggested_due,
        None
    );
}

/// tasks-capture "Edit keeps the capture anchor".
#[tokio::test]
async fn edit_keeps_the_capture_anchor() {
    let (h, clock) = start_at(tuesday_us()).await;
    let it = captured(&h, "сделать дело").await;
    assert_eq!(it.suggested_due, None);
    clock.fetch_add(2 * 86_400 * 1_000_000, Ordering::SeqCst); // Thursday
    let r = h
        .http
        .patch(h.url(&format!("/v1/inbox/{}", it.id)))
        .bearer_auth(&h.token)
        .json(&json!({"text": "сделать завтра"}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
    let it2: InboxItem = r.json().await.unwrap();
    assert_eq!(it2.text, "сделать завтра");
    assert_eq!(
        it2.suggested_due.unwrap().value.as_deref(),
        Some("2026-12-02")
    );
    assert_eq!(it2.created_at, it.created_at);
    assert!(it2.updated_at > it.updated_at);
}

/// tasks-capture "Create, list, update, delete".
#[tokio::test]
async fn create_list_update_delete() {
    let h = start().await;
    let a = captured(&h, "первое").await;
    let b = captured(&h, "второе").await;
    assert_eq!(
        list(&h, "").await.iter().map(|i| &i.id).collect::<Vec<_>>(),
        [&a.id, &b.id]
    );
    let r = h
        .http
        .patch(h.url(&format!("/v1/inbox/{}", a.id)))
        .bearer_auth(&h.token)
        .json(&json!({"status": "processed"}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
    let r = h
        .http
        .delete(h.url(&format!("/v1/inbox/{}", b.id)))
        .bearer_auth(&h.token)
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
    assert!(list(&h, "").await.is_empty());
    let all = list(&h, "?status=all").await;
    assert_eq!(all.len(), 1);
    assert_eq!(
        (all[0].id.as_str(), all[0].status.as_str()),
        (a.id.as_str(), "processed")
    );
    assert_eq!(list(&h, "?status=processed").await.len(), 1);
    let r = h.get(&format!("/v1/inbox/{}", b.id)).send().await.unwrap();
    assert_eq!(error_code(r).await, (404, "not_found".into()));
    // invalid status
    let r = h
        .http
        .patch(h.url(&format!("/v1/inbox/{}", a.id)))
        .bearer_auth(&h.token)
        .json(&json!({"status": "done-ish"}))
        .send()
        .await
        .unwrap();
    assert_eq!(error_code(r).await, (400, "invalid_request".into()));
    let r = h.get("/v1/inbox?status=nope").send().await.unwrap();
    assert_eq!(error_code(r).await, (400, "invalid_request".into()));
}

/// tasks-capture "Empty capture refused".
#[tokio::test]
async fn empty_capture_refused() {
    let h = start().await;
    let r = capture(&h, json!({"text": "   "})).await;
    assert_eq!(error_code(r).await, (400, "invalid_request".into()));
    let r = h.post("/v1/inbox").body("not json").send().await.unwrap();
    assert_eq!(error_code(r).await, (400, "invalid_request".into()));
    assert!(list(&h, "?status=all").await.is_empty());
}

/// tasks-capture "Forged thread channel refused".
#[tokio::test]
async fn forged_thread_channel_refused() {
    let h = start().await;
    let r = capture(
        &h,
        json!({"text": "x", "source": {"channel": "thread", "ref": "t1"}}),
    )
    .await;
    assert_eq!(error_code(r).await, (400, "invalid_request".into()));
    let r = capture(&h, json!({"text": "x", "source": {"channel": "pigeon"}})).await;
    assert_eq!(error_code(r).await, (400, "invalid_request".into()));
    let r = capture(
        &h,
        json!({"text": "из телеграма", "source": {"channel": "telegram", "ref": "42"}}),
    )
    .await;
    assert_eq!(r.status(), 201);
    let it: InboxItem = r.json().await.unwrap();
    assert_eq!(it.source.channel, "telegram");
    assert_eq!(it.source.reference.as_deref(), Some("42"));
    assert!(list(&h, "?status=all").await.len() == 1);
}

/// tasks-capture "File attached".
#[tokio::test]
async fn file_attached() {
    let h = start().await;
    let bytes = b"%PDF-1.4 fake\x00\x01".to_vec();
    let r = capture(
        &h,
        json!({"text": "чек за ремонт", "attachments": [{"name": "../чек.pdf", "data_base64": b64(&bytes)}]}),
    )
    .await;
    assert_eq!(r.status(), 201);
    let it: InboxItem = r.json().await.unwrap();
    assert_eq!(it.attachments.len(), 1);
    let a = &it.attachments[0];
    assert_eq!(a.name, "чек.pdf");
    assert_eq!(a.size, bytes.len() as u64);
    assert_eq!(
        a.path,
        format!("modules/productivity/inbox/{}/чек.pdf", it.id)
    );
    assert_eq!(std::fs::read(h.data().join(&a.path)).unwrap(), bytes);
    // a file alone is a valid capture; bad base64 is refused
    let r = capture(
        &h,
        json!({"attachments": [{"name": "a.txt", "data_base64": b64(b"a")}]}),
    )
    .await;
    assert_eq!(r.status(), 201);
    let r = capture(
        &h,
        json!({"text": "x", "attachments": [{"name": "a.txt", "data_base64": "%%%"}]}),
    )
    .await;
    assert_eq!(error_code(r).await, (400, "invalid_request".into()));
}

/// tasks-capture "Too large refused".
#[tokio::test]
async fn too_large_refused() {
    let h = start().await;
    let half = vec![7u8; 13 * 1024 * 1024];
    let r = capture(
        &h,
        json!({"text": "большое", "attachments": [
            {"name": "a.bin", "data_base64": b64(&half)},
            {"name": "b.bin", "data_base64": b64(&half)}
        ]}),
    )
    .await;
    let s = r.status().as_u16();
    assert!(s == 400 || s == 413, "status {s}");
    assert!(list(&h, "?status=all").await.is_empty());
    let dir = h.data().join("modules/productivity/inbox");
    let left = std::fs::read_dir(&dir).map(|d| d.count()).unwrap_or(0);
    assert_eq!(left, 0, "files left in {}", dir.display());
}

/// tasks-capture "Delete removes files".
#[tokio::test]
async fn delete_removes_files() {
    let h = start().await;
    let r = capture(
        &h,
        json!({"text": "скан", "attachments": [{"name": "s.png", "data_base64": b64(b"png")}]}),
    )
    .await;
    let it: InboxItem = r.json().await.unwrap();
    let dir = h
        .data()
        .join(format!("modules/productivity/inbox/{}", it.id));
    assert!(dir.is_dir());
    // trashing keeps the files
    let r = h
        .http
        .patch(h.url(&format!("/v1/inbox/{}", it.id)))
        .bearer_auth(&h.token)
        .json(&json!({"status": "trashed"}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
    assert!(dir.is_dir());
    let r = h
        .http
        .delete(h.url(&format!("/v1/inbox/{}", it.id)))
        .bearer_auth(&h.token)
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
    assert!(!dir.exists());
}

/// tasks-capture "Event after a capture".
#[tokio::test]
async fn event_after_a_capture() {
    let h = start().await;
    let r = h.get("/v1/inbox/events").send().await.unwrap();
    assert_eq!(r.status(), 200);
    let mut s = r.bytes_stream().boxed();
    let it = captured(&h, "новая мысль").await;
    let mut buf = String::new();
    let ev: InboxChanged = tokio::time::timeout(common::WAIT, async {
        loop {
            if let Some(end) = buf.find("\n\n") {
                let block: String = buf.drain(..end + 2).collect();
                if block.contains("event: inbox_changed") {
                    let data = block
                        .lines()
                        .find_map(|l| l.strip_prefix("data: "))
                        .expect("data line");
                    return serde_json::from_str(data).unwrap();
                }
                continue;
            }
            let chunk = s.next().await.expect("stream ended").unwrap();
            buf.push_str(&String::from_utf8_lossy(&chunk));
        }
    })
    .await
    .expect("no inbox_changed event");
    assert_eq!(ev.change, "created");
    assert_eq!(ev.id, it.id);
    assert_eq!(ev.item.unwrap().text, "новая мысль");
}

async fn enable_module(h: &Harness) {
    let r = h
        .http
        .patch(h.url("/v1/settings"))
        .bearer_auth(&h.token)
        .json(&json!({"modules": {"productivity": {"enabled": true}}}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
}

/// tasks-capture "Captured while off, listed when on".
#[tokio::test]
async fn captured_while_off_listed_when_on() {
    let h = start().await;
    let it = captured(&h, "заметка при выключенном модуле").await;
    enable_module(&h).await;
    let l = list(&h, "").await;
    assert_eq!(l.len(), 1);
    assert_eq!(l[0].id, it.id);
}

fn names(c: &common::Call) -> Vec<String> {
    c.req.tools.iter().map(|t| t.name.clone()).collect()
}

/// tasks-capture "Tool hidden while off".
#[tokio::test]
async fn tool_hidden_while_off() {
    let h = start().await;
    let t = h.create().await;
    h.say(&t.id, "добавь в задачи купить хлеб", Some(M)).await;
    let c = h.calls.next().await;
    assert!(!names(&c).contains(&"inbox_add".to_string()));
    c.answer(&["ok"]);
    h.wait_until(&t.id, is_end).await;
    let m: lh_proto::ModuleList = h
        .get("/v1/modules")
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let tools = &m.modules[0].tools;
    assert!(
        tools.iter().any(|t| t.id == "inbox_add" && !t.active),
        "{tools:?}"
    );
}

/// tasks-capture "Tool adds an approved item".
#[tokio::test]
async fn tool_adds_an_approved_item() {
    let h = start().await;
    enable_module(&h).await;
    let t = h.create().await;
    h.say(
        &t.id,
        "добавь в задачи позвонить Олегу насчёт договора",
        Some(M),
    )
    .await;
    let c = h.calls.next().await;
    assert!(names(&c).contains(&"inbox_add".to_string()));
    c.call_tools(&[(
        "i1",
        "inbox_add",
        json!({"text": "позвонить Олегу насчёт договора завтра"}),
    )]);
    let evs = h
        .wait_event(
            &t.id,
            |k| matches!(k, EventKind::ApprovalRequested { call_id, .. } if call_id == "i1"),
        )
        .await;
    let details = evs
        .iter()
        .find_map(|e| match &e.kind {
            EventKind::ApprovalRequested { details, .. } => details.clone(),
            _ => None,
        })
        .unwrap_or_default();
    assert!(
        details.contains("Добавить во «Входящие»: позвонить Олегу насчёт договора завтра"),
        "{details}"
    );
    assert!(details.contains("предполагаемый срок"), "{details}");
    // nothing stored before the answer
    assert!(list(&h, "").await.is_empty());
    assert_eq!(h.approve(&t.id, "i1", "allow").await, 200);
    let c = h.calls.next().await;
    let (text, is_error) = c.result("i1");
    assert!(!is_error, "{text}");
    assert!(text.contains("2026-12-02"), "{text}");
    c.answer(&["Добавил"]);
    h.wait_until(&t.id, is_end).await;
    let l = list(&h, "").await;
    assert_eq!(l.len(), 1);
    assert_eq!(l[0].text, "позвонить Олегу насчёт договора завтра");
    assert_eq!(l[0].source.channel, "thread");
    assert_eq!(l[0].source.reference.as_deref(), Some(t.id.as_str()));
}
