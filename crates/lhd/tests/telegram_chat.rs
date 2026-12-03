//! telegram-chat scenarios against a mock Bot API and the scripted model: chat mode, the «?»
//! prefix, streamed edits at most once a second, approvals from inline buttons (owner only),
//! long answers split, model errors. Message texts must never reach the log.

mod common;
mod tg_mock;

use std::io::Write;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use common::{Harness, WAIT};
use lh_models::ErrorKind;
use lh_platform::secrets::{MemoryStore, SecretStore};
use lh_proto::telegram::TelegramPairing;
use lh_proto::{InboxItem, InboxList, ThreadList};
use serde_json::{Value, json};
use tg_mock::{Mock, TOKEN};

const OWNER: i64 = 1001;
const STRANGER: i64 = 2002;
const SETTINGS: &str = "memory:\n  engine: sqlite\n  extract: false\ntime:\n  tz: Europe/Moscow\ntelegram:\n  enabled: true\nmodules:\n  productivity:\n    enabled: true\ndefault_model: fake/m\n";
const NO_MODEL: &str =
    "memory:\n  engine: sqlite\ntime:\n  tz: Europe/Moscow\ntelegram:\n  enabled: true\n";

#[derive(Clone, Default)]
struct LogBuf(Arc<Mutex<Vec<u8>>>);

impl Write for LogBuf {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(b);
        Ok(b.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn log() -> &'static LogBuf {
    static LOG: OnceLock<LogBuf> = OnceLock::new();
    LOG.get_or_init(|| {
        let buf = LogBuf::default();
        let w = buf.clone();
        let _ = tracing_subscriber::fmt()
            .with_env_filter("lhd=trace")
            .with_ansi(false)
            .with_writer(move || w.clone())
            .try_init();
        buf
    })
}

fn log_text() -> String {
    String::from_utf8_lossy(&log().0.lock().unwrap()).into_owned()
}

async fn start(mock: &Mock, settings: &str) -> Harness {
    log();
    let home = tempfile::tempdir().unwrap();
    let config = home.path().join("config");
    std::fs::create_dir_all(&config).unwrap();
    std::fs::write(config.join("settings.yaml"), settings).unwrap();
    let secrets = MemoryStore::new();
    secrets.set(lhd::telegram::ACCOUNT, TOKEN).unwrap();
    let cfg = lhd::telegram::Config {
        api_base: mock.url.clone(),
        secrets: Arc::new(secrets),
        poll_timeout_s: 1,
        backoff_min: Duration::from_millis(100),
        backoff_max: Duration::from_millis(800),
        idle_recheck: Duration::from_millis(50),
    };
    let (model, calls) = common::fake_model();
    let h = common::start_opts(home, common::test_tools, model, calls, move |o| {
        o.with_telegram().with_telegram_config(cfg)
    })
    .await;
    // pair the owner
    let r = h.post("/v1/telegram/pair").send().await.unwrap();
    assert_eq!(r.status(), 201);
    let p: TelegramPairing = r.json().await.unwrap();
    mock.push_text(OWNER, &format!("/start {}", p.code));
    assert!(!mock.wait_sent(OWNER, 1, WAIT).await.is_empty());
    h
}

fn text(v: &Value) -> String {
    v["text"].as_str().unwrap_or("").to_string()
}

/// Send `msg` and wait for the next message to the owner; its text.
async fn say(mock: &Mock, msg: &str) -> String {
    let before = mock.sent_to(OWNER).len();
    mock.push_text(OWNER, msg);
    let sent = mock.wait_sent(OWNER, before + 1, WAIT).await;
    assert!(sent.len() > before, "no reply to {msg}");
    text(&sent[before].body)
}

async fn inbox(h: &Harness) -> Vec<InboxItem> {
    h.get("/v1/inbox?status=all")
        .send()
        .await
        .unwrap()
        .json::<InboxList>()
        .await
        .unwrap()
        .items
}

/// The last user text of a model call.
fn asked(c: &common::Call) -> String {
    c.messages()
        .into_iter()
        .rev()
        .find(|(r, _)| r == "user")
        .map(|m| m.1)
        .unwrap_or_default()
}

/// Wait until a message to the owner satisfies `pred`; all messages and edits so far.
async fn wait_text(mock: &Mock, pred: impl Fn(&str) -> bool) -> String {
    let end = Instant::now() + WAIT;
    loop {
        let all: Vec<String> = mock
            .sent_to(OWNER)
            .iter()
            .map(text)
            .chain(mock.edits_of(OWNER).iter().map(|r| text(&r.body)))
            .collect();
        if let Some(t) = all.iter().find(|t| pred(t)) {
            return t.clone();
        }
        assert!(Instant::now() < end, "no such message in {all:#?}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// telegram-chat "Chat mode toggle".
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn chat_mode_toggle() {
    let mock = Mock::start("lh_test_bot").await;
    let h = start(&mock, SETTINGS).await;
    assert!(
        say(&mock, "/chat on")
            .await
            .starts_with("Режим чата включён")
    );
    mock.push_text(OWNER, "как дела у проекта");
    let c = h.calls.next().await;
    assert_eq!(asked(&c), "как дела у проекта");
    c.answer(&["Всё идёт по плану."]);
    wait_text(&mock, |t| t.contains("Всё идёт по плану")).await;
    assert!(inbox(&h).await.is_empty(), "chat messages are not captured");
    // /capture still captures in chat mode
    assert!(
        say(&mock, "/capture купить хлеб")
            .await
            .starts_with("Во «Входящих»: купить хлеб")
    );
    assert!(
        say(&mock, "/chat off")
            .await
            .starts_with("Режим чата выключен")
    );
    assert!(
        say(&mock, "позвонить Олегу")
            .await
            .starts_with("Во «Входящих»")
    );
    let texts: Vec<String> = inbox(&h).await.into_iter().map(|i| i.text).collect();
    assert_eq!(texts, ["купить хлеб", "позвонить Олегу"]);
    assert!(!h.calls.pending().await, "no model call with chat mode off");
    // the day's thread holds the conversation
    let threads = h
        .get("/v1/threads")
        .send()
        .await
        .unwrap()
        .json::<ThreadList>()
        .await
        .unwrap()
        .threads;
    assert_eq!(threads.len(), 1);
    assert!(
        threads[0]
            .title
            .as_deref()
            .unwrap_or("")
            .starts_with("Чат в Телеграме, 20"),
        "{:?}",
        threads[0].title
    );
    assert!(
        !log_text().contains("как дела у проекта"),
        "text in the log"
    );
    assert!(
        !log_text().contains("Всё идёт по плану"),
        "answer in the log"
    );
}

/// telegram-chat "Question prefix".
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn question_prefix() {
    let mock = Mock::start("lh_test_bot").await;
    let h = start(&mock, SETTINGS).await;
    mock.push_text(OWNER, "? что у меня завтра");
    let c = h.calls.next().await;
    assert_eq!(asked(&c), "что у меня завтра");
    c.answer(&["Завтра свободно."]);
    let t = wait_text(&mock, |t| t.contains("Завтра свободно")).await;
    assert_eq!(t, "Завтра свободно\\.", "MarkdownV2-escaped");
    let first = mock
        .sent_to(OWNER)
        .into_iter()
        .find(|b| text(b).contains("Завтра"))
        .unwrap();
    assert_eq!(first["parse_mode"], "MarkdownV2");
    assert!(
        first["reply_parameters"]["message_id"].is_i64(),
        "a reply to the question"
    );
    assert!(inbox(&h).await.is_empty());
    // a second question goes to the same thread with the history
    mock.push_text(OWNER, "?а послезавтра");
    let c = h.calls.next().await;
    let msgs = c.messages();
    assert!(
        msgs.iter().any(|(_, t)| t == "что у меня завтра"),
        "{msgs:?}"
    );
    assert_eq!(asked(&c), "а послезавтра");
    c.answer(&["Тоже."]);
    wait_text(&mock, |t| t.contains("Тоже")).await;
    assert!(
        say(&mock, "?")
            .await
            .starts_with("Напишите вопрос после «?»")
    );
}

/// telegram-chat "Streaming edits are throttled".
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn streaming_edits_throttle() {
    let mock = Mock::start("lh_test_bot").await;
    let h = start(&mock, SETTINGS).await;
    let sent_before = mock.sent_to(OWNER).len();
    mock.push_text(OWNER, "? расскажи");
    let c = h.calls.next().await;
    let mut full = String::new();
    for i in 0..30 {
        let piece = format!("слово{i} ");
        full.push_str(&piece);
        c.delta(&piece);
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    c.answer(&["конец"]);
    full.push_str("конец");
    wait_text(&mock, |t| t.ends_with("конец")).await;
    let mut at: Vec<Instant> = mock
        .calls("sendMessage")
        .into_iter()
        .filter(|r| r.body["chat_id"] == OWNER)
        .skip(sent_before)
        .chain(mock.edits_of(OWNER))
        .map(|r| r.at)
        .collect();
    at.sort();
    assert!(at.len() >= 3, "the answer streamed in edits: {}", at.len());
    for w in at.windows(2) {
        let gap = w[1] - w[0];
        assert!(gap >= Duration::from_millis(950), "edits {gap:?} apart");
    }
    let last = mock.edits_of(OWNER).last().map(|r| text(&r.body)).unwrap();
    assert_eq!(last, full);
}

/// The approval message with its keyboard (the last message with one).
async fn approval_message(mock: &Mock) -> (i64, Value) {
    let end = Instant::now() + WAIT;
    loop {
        let found = mock
            .calls("sendMessage")
            .into_iter()
            .rev()
            .find(|r| r.body["chat_id"] == OWNER && r.body["reply_markup"].is_object());
        if let Some(r) = found {
            // the mock numbers messages in order: find this one's id from the request order
            let idx = mock
                .calls("sendMessage")
                .iter()
                .position(|x| x.at == r.at && x.body == r.body)
                .unwrap();
            return (1000 + idx as i64, r.body);
        }
        assert!(Instant::now() < end, "no approval request");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

fn button(body: &Value, row: usize, col: usize) -> String {
    body["reply_markup"]["inline_keyboard"][row][col]["callback_data"]
        .as_str()
        .unwrap()
        .to_string()
}

/// telegram-chat "Approval from the buttons" (allow, deny, a foreign chat ignored).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn approval_via_callback() {
    let mock = Mock::start("lh_test_bot").await;
    let h = start(&mock, SETTINGS).await;
    mock.push_text(OWNER, "? запиши заметку");
    h.calls
        .next()
        .await
        .call_tools(&[("w1", "note_write", json!({"text": "привет"}))]);
    let (id, body) = approval_message(&mock).await;
    assert!(
        text(&body).starts_with("Разрешить «Записать заметку»?"),
        "{}",
        text(&body)
    );
    let kb = &body["reply_markup"]["inline_keyboard"];
    assert_eq!(kb[0][0]["text"], "Разрешить");
    assert_eq!(kb[0][1]["text"], "Отклонить");
    assert_eq!(kb[1][0]["text"], "Разрешать сегодня");
    // a press from another chat changes nothing
    mock.push_callback(STRANGER, STRANGER, id, &button(&body, 0, 0));
    mock.push_callback(OWNER, STRANGER, id, &button(&body, 0, 0));
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert!(!h.calls.pending().await, "approval resolved by a stranger");
    assert!(h.tools.notes.lock().unwrap().is_empty());
    assert!(mock.calls("answerCallbackQuery").is_empty());
    // the owner allows
    mock.push_callback(OWNER, OWNER, id, &button(&body, 0, 0));
    let c = h.calls.next().await;
    assert_eq!(c.result("w1"), ("saved".to_string(), false));
    assert_eq!(*h.tools.notes.lock().unwrap(), ["привет"]);
    c.answer(&["Записал."]);
    wait_text(&mock, |t| t.ends_with("✓ Разрешено")).await;
    wait_text(&mock, |t| t.contains("Записал")).await;
    assert_eq!(mock.calls("answerCallbackQuery").len(), 1);
    // the owner denies the next one
    mock.push_text(OWNER, "? и ещё одну");
    h.calls
        .next()
        .await
        .call_tools(&[("w2", "note_write", json!({"text": "второй"}))]);
    let (id2, body2) = loop {
        let (i, b) = approval_message(&mock).await;
        if i != id {
            break (i, b);
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    };
    mock.push_callback(OWNER, OWNER, id2, &button(&body2, 0, 1));
    let c = h.calls.next().await;
    assert_eq!(c.result("w2"), ("denied by the user".to_string(), true));
    c.answer(&["Не стал."]);
    wait_text(&mock, |t| t.ends_with("✗ Отклонено")).await;
    assert_eq!(h.tools.notes.lock().unwrap().len(), 1);
    // a press on a resolved request is answered as stale
    let n = mock.calls("answerCallbackQuery").len();
    mock.push_callback(OWNER, OWNER, id2, &button(&body2, 0, 0));
    let end = Instant::now() + WAIT;
    while mock.calls("answerCallbackQuery").len() == n && Instant::now() < end {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let last = mock.calls("answerCallbackQuery").pop().unwrap();
    assert_eq!(last.body["text"], "Запрос уже неактуален");
}

/// telegram-chat "Long answer split".
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn long_reply_split() {
    let mock = Mock::start("lh_test_bot").await;
    let h = start(&mock, SETTINGS).await;
    let before = mock.sent_to(OWNER).len();
    mock.push_text(OWNER, "? длинно");
    let line = "Пункт плана (с точками и скобками).";
    let answer = vec![line; 300].join("\n");
    h.calls.next().await.answer(&[&answer]);
    let end = Instant::now() + WAIT;
    loop {
        let parts: Vec<String> = mock.sent_to(OWNER)[before..].iter().map(text).collect();
        if parts.len() >= 3 && parts.last().unwrap().ends_with("скобками\\)\\.") {
            break;
        }
        assert!(Instant::now() < end, "{} parts", parts.len());
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    for b in &mock.sent_to(OWNER)[before..] {
        assert!(text(b).encode_utf16().count() <= 4096);
    }
}

/// telegram-chat "Model unavailable".
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn model_unavailable() {
    let mock = Mock::start("lh_test_bot").await;
    let h = start(&mock, SETTINGS).await;
    mock.push_text(OWNER, "? привет");
    h.calls
        .next()
        .await
        .fail(ErrorKind::Network, "connection refused");
    let t = wait_text(&mock, |t| t.starts_with("Нет связи с сервисом модели")).await;
    assert_eq!(
        t,
        "Нет связи с сервисом модели. Проверьте интернет и повторите через минуту."
    );
    assert!(!t.contains("network"), "no raw class in the reply: {t}");
    // no model configured at all
    let mock2 = Mock::start("lh_test_bot").await;
    let _h2 = start(&mock2, NO_MODEL).await;
    let before = mock2.sent_to(OWNER).len();
    mock2.push_text(OWNER, "? привет");
    let sent = mock2.wait_sent(OWNER, before + 1, WAIT).await;
    assert!(
        text(&sent[before].body).starts_with("Ассистенту не задана модель"),
        "{}",
        text(&sent[before].body)
    );
    // English with ui.language: en
    let mock3 = Mock::start("lh_test_bot").await;
    let h3 = start(&mock3, &format!("{SETTINGS}ui:\n  language: en\n")).await;
    mock3.push_text(OWNER, "? hello");
    h3.calls.next().await.fail(ErrorKind::Auth, "bad key");
    let end = Instant::now() + WAIT;
    loop {
        if mock3.sent_to(OWNER).iter().any(|b| {
            text(b)
                == "The model refused access: the key is wrong or the sign-in expired. Sign in again or replace the key in Settings."
        }) {
            break;
        }
        assert!(Instant::now() < end, "{:#?}", mock3.sent_to(OWNER));
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// A sent message whose keyboard's first button has `label`: (message id, body).
async fn keyboard_message(mock: &Mock, label: &str) -> (i64, Value) {
    let end = Instant::now() + WAIT;
    loop {
        let all = mock.calls("sendMessage");
        if let Some(idx) = all.iter().rposition(|r| {
            r.body["chat_id"] == OWNER
                && r.body["reply_markup"]["inline_keyboard"][0][0]["text"] == label
        }) {
            return (1000 + idx as i64, all[idx].body.clone());
        }
        assert!(Instant::now() < end, "no message with «{label}»");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// telegram-bot "Command menu and greeting" (change telegram-ux-p1).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn command_menu_and_greeting() {
    let mock = Mock::start("lh_test_bot").await;
    let _h = start(&mock, SETTINGS).await;
    let menu = mock.calls("setMyCommands");
    assert!(!menu.is_empty(), "setMyCommands called");
    let names: Vec<&str> = menu[0].body["commands"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["command"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["chat", "capture", "inbox", "brief", "stop", "help"]);
    let hello = text(&mock.sent_to(OWNER)[0]);
    assert!(hello.contains("? что у меня завтра"), "{hello}");
}

/// telegram-bot "A question captured by mistake".
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_question_captured_by_mistake() {
    let mock = Mock::start("lh_test_bot").await;
    let h = start(&mock, SETTINGS).await;
    let reply = say(&mock, "купить хлеб").await;
    assert!(reply.starts_with("Во «Входящих»"), "{reply}");
    assert!(mock.sent_to(OWNER).last().unwrap()["reply_markup"].is_null());
    mock.push_text(OWNER, "что у меня завтра");
    let (id, body) = keyboard_message(&mock, "Это вопрос — ответить").await;
    assert_eq!(inbox(&h).await.len(), 2);
    mock.push_callback(OWNER, OWNER, id, &button(&body, 0, 0));
    let c = h.calls.next().await;
    assert_eq!(asked(&c), "что у меня завтра");
    c.answer(&["Завтра свободно."]);
    wait_text(&mock, |t| t.contains("Завтра свободно")).await;
    let left: Vec<String> = inbox(&h).await.into_iter().map(|i| i.text).collect();
    assert_eq!(left, ["купить хлеб"]);
}

/// telegram-chat "Done actions with undo".
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn done_actions_with_undo() {
    let mock = Mock::start("lh_test_bot").await;
    let h = start(&mock, SETTINGS).await;
    mock.push_text(OWNER, "? запиши мысль позвонить маме");
    h.calls
        .next()
        .await
        .call_tools(&[("i1", "inbox_add", json!({"text": "позвонить маме"}))]);
    h.calls.next().await.answer(&["Записал."]);
    let (id, body) = keyboard_message(&mock, "Отменить").await;
    assert_eq!(text(&body), "✓ Записал во «Входящие»: позвонить маме");
    assert_eq!(inbox(&h).await.len(), 1);
    mock.push_callback(OWNER, OWNER, id, &button(&body, 0, 0));
    wait_text(&mock, |t| t.starts_with("↩ Отменено: Записал")).await;
    assert!(inbox(&h).await.is_empty());
}

/// chat-diagrams "Diagram in a Telegram answer".
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn diagram_in_a_telegram_answer() {
    let mock = Mock::start("lh_test_bot").await;
    let h = start(&mock, SETTINGS).await;
    mock.push_text(OWNER, "? нарисуй план");
    let c = h.calls.next().await;
    c.answer(&["План:\n```mermaid\ngantt\n    title План\n    dateFormat YYYY-MM-DD\n    Отчёт :t1, 2026-12-01, 2026-12-03\n```"]);
    let t = wait_text(&mock, |t| t.contains("в приложении")).await;
    assert!(
        t.contains("```mermaid\ngantt\n") && t.ends_with("```\n📊 Диаграмма — в приложении"),
        "{t}"
    );
}
