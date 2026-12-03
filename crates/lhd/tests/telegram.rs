//! telegram-bot scenarios against a mock Bot API: polling and the stored offset, backoff,
//! shutdown, pairing, owner-only access, capture replies, commands, brief delivery and
//! splitting, status. Message texts must never reach the log.

mod tg_mock;

use std::io::Write;
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use futures::stream::BoxStream;
use lh_models::{ChatRequest, Event};
use lh_platform::secrets::{MemoryStore, SecretStore};
use lh_proto::brief::{Brief, BriefData};
use lh_proto::telegram::{TelegramPairing, TelegramStatus};
use lh_proto::{InboxItem, InboxList};
use lhd::brief::BriefChannel;
use serde_json::{Value, json};
use tg_mock::{Mock, TOKEN};

const OWNER: i64 = 1001;
const STRANGER: i64 = 2002;
const WAIT: Duration = Duration::from_secs(20);

const ON: &str = "memory:\n  engine: sqlite\ntime:\n  tz: Europe/Moscow\ntelegram:\n  enabled: true\nmodules:\n  productivity:\n    enabled: true\n";
const MODULE_OFF: &str =
    "memory:\n  engine: sqlite\ntime:\n  tz: Europe/Moscow\ntelegram:\n  enabled: true\n";
const TG_OFF: &str = "memory:\n  engine: sqlite\ntime:\n  tz: Europe/Moscow\nmodules:\n  productivity:\n    enabled: true\n";

struct NoModel;

impl lhd::ModelClient for NoModel {
    fn stream(&self, _req: ChatRequest) -> BoxStream<'static, Event> {
        Box::pin(futures::stream::empty())
    }
}

/// Everything `lhd` logs, at every level, for the privacy checks.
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

struct Env {
    daemon: lhd::Daemon,
    server: tokio::task::JoinHandle<anyhow::Result<()>>,
    url: String,
    token: String,
    http: reqwest::Client,
}

impl Env {
    async fn get<T: serde::de::DeserializeOwned>(&self, path: &str) -> T {
        let r = self
            .http
            .get(format!("{}{path}", self.url))
            .bearer_auth(&self.token)
            .send()
            .await
            .unwrap();
        assert!(r.status().is_success(), "{path}: {}", r.status());
        r.json().await.unwrap()
    }

    async fn post(&self, path: &str) -> (u16, Value) {
        let r = self
            .http
            .post(format!("{}{path}", self.url))
            .bearer_auth(&self.token)
            .send()
            .await
            .unwrap();
        (r.status().as_u16(), r.json().await.unwrap_or(Value::Null))
    }

    async fn status_direct(&self) -> TelegramStatus {
        self.daemon.telegram().status().await
    }

    async fn status(&self) -> TelegramStatus {
        self.get("/v1/telegram").await
    }

    async fn inbox(&self) -> Vec<InboxItem> {
        self.get::<InboxList>("/v1/inbox?status=all").await.items
    }

    /// Pair `chat` through the API and `/start <code>`.
    async fn pair(&self, mock: &Mock, chat: i64) {
        let (s, v) = self.post("/v1/telegram/pair").await;
        assert_eq!(s, 201, "{v}");
        let p: TelegramPairing = serde_json::from_value(v).unwrap();
        let before = mock.sent_to(chat).len();
        mock.push_text(chat, &format!("/start {}", p.code));
        let sent = mock.wait_sent(chat, before + 1, WAIT).await;
        assert!(sent.len() > before, "no pairing confirmation");
        assert!(self.status().await.paired);
    }
}

fn cfg(mock: &Mock, token: bool) -> lhd::telegram::Config {
    let secrets = MemoryStore::new();
    if token {
        secrets.set(lhd::telegram::ACCOUNT, TOKEN).unwrap();
    }
    lhd::telegram::Config {
        api_base: mock.url.clone(),
        secrets: Arc::new(secrets),
        poll_timeout_s: 1,
        backoff_min: Duration::from_millis(100),
        backoff_max: Duration::from_millis(800),
        idle_recheck: Duration::from_millis(50),
    }
}

async fn open_with(home: &Path, settings: Option<&str>, c: lhd::telegram::Config) -> Env {
    lh_models::init_tls();
    log();
    let config = home.join("config");
    std::fs::create_dir_all(&config).unwrap();
    if let Some(s) = settings {
        std::fs::write(config.join("settings.yaml"), s).unwrap();
    }
    let o = lhd::Options::new(home.join("data"), config, Arc::new(NoModel))
        .with_telegram()
        .with_telegram_config(c);
    let daemon = lhd::Daemon::open(o).unwrap();
    let l = lhd::bind("127.0.0.1:0".parse().unwrap()).await.unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    let server = tokio::spawn(lhd::serve(l, daemon.router(), std::future::pending()));
    Env {
        server,
        token: daemon.token().to_string(),
        daemon,
        url,
        // no idle connections: a restart test needs the server's tasks gone
        http: reqwest::Client::builder()
            .pool_max_idle_per_host(0)
            .build()
            .unwrap(),
    }
}

async fn open(home: &Path, mock: &Mock, settings: &str) -> Env {
    open_with(home, Some(settings), cfg(mock, true)).await
}

fn text(v: &Value) -> String {
    v["text"].as_str().unwrap_or("").to_string()
}

/// telegram-bot "Offset survives a restart".
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn offset_survives_a_restart() {
    let home = tempfile::tempdir().unwrap();
    let mock = Mock::start("lh_test_bot").await;
    let env = open(home.path(), &mock, ON).await;
    env.pair(&mock, OWNER).await;
    mock.set_next_update(7);
    mock.push_text(OWNER, "первая мысль");
    mock.wait_sent(OWNER, 2, WAIT).await;
    assert_eq!(env.inbox().await.len(), 1);
    // stop like lhd does: the server, then the daemon (the poller lets go of the stores)
    env.server.abort();
    env.daemon.shutdown().await;
    let st = Instant::now();
    while env.status_direct().await.polling && st.elapsed() < WAIT {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    drop(env);
    tokio::time::sleep(Duration::from_millis(300)).await;

    // the mock still has update 7 queued until an offset confirms it
    mock.push(json!({"update_id": 7, "message": {"message_id": 70, "chat": {"id": OWNER, "type": "private"}, "text": "первая мысль"}}));
    let polls_before = mock.calls("getUpdates").len();
    let env = open(home.path(), &mock, ON).await;
    let polls = mock.wait_polls(polls_before + 1, WAIT).await;
    assert_eq!(
        polls[polls_before].body["offset"], 8,
        "resumes after the handled update"
    );
    mock.push_text(OWNER, "вторая мысль");
    mock.wait_sent(OWNER, 3, WAIT).await;
    let texts: Vec<String> = env.inbox().await.into_iter().map(|i| i.text).collect();
    assert_eq!(
        texts,
        ["первая мысль", "вторая мысль"],
        "update 7 not captured twice"
    );
    env.daemon.shutdown().await;
}

/// telegram-bot "Off without the setting or the token".
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn off_without_the_setting_or_the_token() {
    let mock = Mock::start("lh_test_bot").await;
    // enabled, no token
    let a = tempfile::tempdir().unwrap();
    let env_a = open_with(a.path(), Some(ON), cfg(&mock, false)).await;
    // token, not enabled
    let b = tempfile::tempdir().unwrap();
    let env_b = open_with(b.path(), Some(TG_OFF), cfg(&mock, true)).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(mock.calls("getUpdates").is_empty());
    assert!(!env_a.status().await.polling);
    env_a.daemon.shutdown().await;
    // turning it on starts polling without a restart
    let r = env_b
        .http
        .patch(format!("{}/v1/settings", env_b.url))
        .bearer_auth(&env_b.token)
        .json(&json!({"telegram": {"enabled": true}}))
        .send()
        .await
        .unwrap();
    assert!(r.status().is_success(), "{}", r.status());
    assert!(!mock.wait_polls(1, WAIT).await.is_empty());
    assert!(env_b.status().await.polling);
    env_b.daemon.shutdown().await;
}

/// telegram-bot "Stops on shutdown".
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn stops_on_shutdown() {
    let home = tempfile::tempdir().unwrap();
    let mock = Mock::start("lh_test_bot").await;
    let c = lhd::telegram::Config {
        poll_timeout_s: 30,
        ..cfg(&mock, true)
    };
    let env = open_with(home.path(), Some(ON), c).await;
    mock.wait_polls(1, WAIT).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(env.status().await.polling);
    let t = Instant::now();
    env.daemon.shutdown().await;
    let stopped = {
        let end = Instant::now() + Duration::from_secs(1);
        loop {
            if !env.status().await.polling {
                break true;
            }
            if Instant::now() > end {
                break false;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    assert!(stopped, "poller still running after {:?}", t.elapsed());
    let n = mock.calls("getUpdates").len();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(mock.calls("getUpdates").len(), n);
}

/// telegram-bot "Growing delays".
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn growing_delays() {
    let home = tempfile::tempdir().unwrap();
    let mock = Mock::start("lh_test_bot").await;
    mock.state
        .fail
        .store(3, std::sync::atomic::Ordering::SeqCst);
    let env = open(home.path(), &mock, ON).await;
    let polls = mock.wait_polls(4, WAIT).await;
    let gaps: Vec<Duration> = polls
        .windows(2)
        .take(3)
        .map(|w| w[1].at - w[0].at)
        .collect();
    let ms: Vec<u128> = gaps.iter().map(Duration::as_millis).collect();
    assert!(ms[0] >= 100 && ms[1] >= 200 && ms[2] >= 400, "{ms:?}");
    assert!(ms[0] < ms[1] && ms[1] < ms[2], "{ms:?}");
    let cleared = {
        let end = Instant::now() + WAIT;
        loop {
            let st = env.status().await;
            if st.last_error.is_none() || Instant::now() > end {
                break st.last_error.is_none();
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    assert!(cleared, "the last error is cleared by a success");
    // the update after the failures is handled
    env.pair(&mock, OWNER).await;
    mock.push_text(OWNER, "после сбоев");
    mock.wait_sent(OWNER, 2, WAIT).await;
    assert_eq!(env.inbox().await.len(), 1);
    assert!(!log_text().contains(TOKEN), "token in the log");
    env.daemon.shutdown().await;
}

/// telegram-bot "Pair with a code".
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn pair_with_a_code() {
    let home = tempfile::tempdir().unwrap();
    let mock = Mock::start("lh_test_bot").await;
    // off at first: pairing turns it on
    let env = open(home.path(), &mock, TG_OFF).await;
    let (s, v) = env.post("/v1/telegram/pair").await;
    assert_eq!(s, 201, "{v}");
    let p: TelegramPairing = serde_json::from_value(v).unwrap();
    assert_eq!(p.code.len(), 8);
    assert_eq!(p.bot_username.as_deref(), Some("lh_test_bot"));
    let yaml = std::fs::read_to_string(home.path().join("config/settings.yaml")).unwrap();
    assert!(yaml.contains("telegram:\n  enabled: true"), "{yaml}");
    assert!(env.status().await.pairing_pending);
    mock.push_text(OWNER, &format!("/start {}", p.code));
    let sent = mock.wait_sent(OWNER, 1, WAIT).await;
    assert!(text(&sent[0].body).contains("связан"), "{:?}", sent[0].body);
    let st = env.status().await;
    let owner = st.owner.unwrap();
    assert_eq!((owner.chat_id, owner.name.as_str()), (OWNER, "@user1001"));
    assert!(!st.pairing_pending);
    // the code is single-use, and a second chat cannot take over
    mock.push_text(STRANGER, &format!("/start {}", p.code));
    mock.push_text(OWNER, "/help");
    mock.wait_sent(OWNER, 2, WAIT).await;
    assert_eq!(env.status().await.owner.unwrap().chat_id, OWNER);
    assert!(mock.sent_to(STRANGER).is_empty());
    // pairing again is refused while paired; unpair frees it
    let (s, v) = env.post("/v1/telegram/pair").await;
    assert_eq!(s, 409, "{v}");
    assert!(v["error"]["message"].as_str().unwrap().contains("unpair"));
    let r = env
        .http
        .delete(format!("{}/v1/telegram/owner", env.url))
        .bearer_auth(&env.token)
        .send()
        .await
        .unwrap();
    assert!(r.status().is_success());
    assert!(!env.status().await.paired);
    env.daemon.shutdown().await;
}

/// telegram-bot "Wrong code".
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn wrong_code() {
    let home = tempfile::tempdir().unwrap();
    let mock = Mock::start("lh_test_bot").await;
    let env = open(home.path(), &mock, ON).await;
    let (s, _) = env.post("/v1/telegram/pair").await;
    assert_eq!(s, 201);
    mock.push_text(OWNER, "/start WRONG123");
    let sent = mock.wait_sent(OWNER, 1, WAIT).await;
    assert!(
        text(&sent[0].body).contains("не подошёл"),
        "{:?}",
        sent[0].body
    );
    let st = env.status().await;
    assert!(!st.paired);
    assert!(st.pairing_pending, "one wrong try keeps the code");
    env.daemon.shutdown().await;
}

/// telegram-bot "Foreign chat ignored".
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn foreign_chat_ignored() {
    let home = tempfile::tempdir().unwrap();
    let mock = Mock::start("lh_test_bot").await;
    let env = open(home.path(), &mock, ON).await;
    env.pair(&mock, OWNER).await;
    let id = mock.push_text(STRANGER, "секретный текст чужака");
    mock.push_text(OWNER, "мысль владельца");
    mock.wait_sent(OWNER, 2, WAIT).await;
    let texts: Vec<String> = env.inbox().await.into_iter().map(|i| i.text).collect();
    assert_eq!(texts, ["мысль владельца"]);
    assert!(mock.sent_to(STRANGER).is_empty());
    let log = log_text();
    assert!(
        log.contains("update from a foreign chat ignored") && log.contains(&format!("update={id}")),
        "{log}"
    );
    assert!(!log.contains("секретный текст"), "message text in the log");
    assert!(!log.contains("мысль владельца"), "message text in the log");
    assert!(!log.contains(TOKEN), "token in the log");
    env.daemon.shutdown().await;
}

/// telegram-bot "Capture reply in time".
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn capture_reply_in_time() {
    let home = tempfile::tempdir().unwrap();
    let mock = Mock::start("lh_test_bot").await;
    let env = open(home.path(), &mock, ON).await;
    env.pair(&mock, OWNER).await;
    let t = Instant::now();
    let id = mock.push_text(OWNER, "купить подарок маме до завтра");
    let sent = mock.wait_sent(OWNER, 2, WAIT).await;
    let reply = &sent[1];
    let took = reply.at - t;
    assert!(took < Duration::from_secs(2), "reply after {took:?}");
    assert!(
        text(&reply.body).starts_with("Во «Входящих»: купить подарок маме до завтра (срок:"),
        "{:?}",
        reply.body
    );
    assert_eq!(reply.body["reply_parameters"]["message_id"], id * 10);
    assert!(
        reply.body.get("parse_mode").is_none(),
        "user text is never markup"
    );
    let items = env.inbox().await;
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].source.channel, "telegram");
    assert_eq!(
        items[0].source.reference.as_deref(),
        Some(&*(id * 10).to_string())
    );
    // other message kinds
    mock.push_photo(OWNER);
    let sent = mock.wait_sent(OWNER, 3, WAIT).await;
    assert!(text(&sent[2].body).contains("текст и голосовые"));
    env.daemon.shutdown().await;
}

/// telegram-bot "Module off keeps a note".
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn module_off_keeps_a_note() {
    let home = tempfile::tempdir().unwrap();
    let mock = Mock::start("lh_test_bot").await;
    let env = open(home.path(), &mock, MODULE_OFF).await;
    env.pair(&mock, OWNER).await;
    mock.push_text(OWNER, "позвонить Олегу");
    let sent = mock.wait_sent(OWNER, 2, WAIT).await;
    let r = text(&sent[1].body);
    assert!(
        r.contains("заметка") && r.contains("Настройки → Модули") && !r.contains("lh "),
        "{r}"
    );
    assert_eq!(env.inbox().await.len(), 1);
    // the brief is part of the module
    mock.push_text(OWNER, "/brief");
    let sent = mock.wait_sent(OWNER, 3, WAIT).await;
    assert!(text(&sent[2].body).contains("Настройки → Модули"));
    env.daemon.shutdown().await;
}

/// telegram-bot "Inbox and brief commands" and "Brief command builds a new brief".
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn inbox_and_brief_commands() {
    let home = tempfile::tempdir().unwrap();
    let mock = Mock::start("lh_test_bot").await;
    let env = open(home.path(), &mock, ON).await;
    env.pair(&mock, OWNER).await;
    mock.push_text(OWNER, "купить хлеб");
    mock.push_text(OWNER, "позвонить Олегу завтра");
    mock.wait_sent(OWNER, 3, WAIT).await;
    mock.push_text(OWNER, "/inbox");
    let sent = mock.wait_sent(OWNER, 4, WAIT).await;
    let r = text(&sent[3].body);
    assert!(r.starts_with("Во «Входящих» 2:"), "{r}");
    assert!(
        r.contains("1. купить хлеб") && r.contains("2. позвонить Олегу завтра"),
        "{r}"
    );
    mock.push_text(OWNER, "/brief");
    let sent = mock.wait_sent(OWNER, 5, WAIT).await;
    let b = &sent[4].body;
    assert!(text(b).starts_with("*Сводка на"), "{b}");
    assert_eq!(b["parse_mode"], "MarkdownV2");
    // built without channel delivery: one message, stored as today's brief
    let today: Brief = env.get("/v1/briefs/today").await;
    assert_eq!(today.trigger, "telegram");
    mock.push_text(OWNER, "/help");
    let sent = mock.wait_sent(OWNER, 6, WAIT).await;
    let h = text(&sent[5].body);
    assert!(h.contains("/inbox") && h.contains("/brief"), "{h}");
    mock.push_text(OWNER, "/unknown");
    let sent = mock.wait_sent(OWNER, 7, WAIT).await;
    assert_eq!(text(&sent[6].body), h);
    assert_eq!(env.inbox().await.len(), 2, "commands are not captured");
    // with a brief already stored today, `/brief` still builds a new one (current facts)
    let (s, earlier) = env.post("/v1/briefs").await;
    assert_eq!(s, 201);
    mock.push_text(OWNER, "/brief");
    mock.wait_sent(OWNER, 8, WAIT).await;
    let today: Brief = env.get("/v1/briefs/today").await;
    assert_eq!(today.trigger, "telegram");
    assert_ne!(today.id, earlier["id"].as_str().unwrap());
    env.daemon.shutdown().await;
}

fn brief(text: &str) -> Brief {
    Brief {
        id: "b1".into(),
        date: "2026-12-01".into(),
        trigger: "manual".into(),
        created_at: String::new(),
        tone: "neutral".into(),
        source: "template".into(),
        model: None,
        fallback: None,
        text: text.into(),
        data: BriefData::default(),
        deliveries: vec![],
    }
}

/// telegram-bot "Brief sent and split".
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn brief_sent_and_split() {
    let home = tempfile::tempdir().unwrap();
    let mock = Mock::start("lh_test_bot").await;
    let settings = format!("{ON}nudges:\n  channels: [app, telegram]\n");
    let env = open(home.path(), &mock, &settings).await;
    env.pair(&mock, OWNER).await;
    let (s, v) = env.post("/v1/briefs").await;
    assert_eq!(s, 201, "{v}");
    let b: Brief = serde_json::from_value(v).unwrap();
    let tg = b
        .deliveries
        .iter()
        .find(|d| d.channel == "telegram")
        .unwrap();
    assert_eq!(tg.status, "delivered", "{tg:?}");
    let sent = mock.wait_sent(OWNER, 2, WAIT).await;
    let m = &sent[1].body;
    assert_eq!(m["parse_mode"], "MarkdownV2");
    let first = b.text.lines().next().unwrap();
    assert!(
        text(m).starts_with(&format!("*{}*", first.replace('.', "\\."))),
        "{m}"
    );
    assert!(!text(m).contains(" ."), "{m}");

    // a long brief: several messages, each within the limit, cut at line breaks
    let lines: Vec<String> = (0..300)
        .map(|i| format!("• Дело {i}: позвонить (офис) — до 15:00!"))
        .collect();
    let long = format!("Сводка на вторник, 1 декабря.\n{}", lines.join("\n"));
    assert!(long.encode_utf16().count() > 4096);
    let ch = lhd::telegram::TelegramChannel(env.daemon.telegram().clone());
    ch.send(&brief(&long)).await.unwrap();
    let sent = mock.sent_to(OWNER);
    let parts: Vec<String> = sent[2..].iter().map(text).collect();
    assert!(parts.len() > 1, "{}", parts.len());
    assert!(parts.iter().all(|p| p.encode_utf16().count() <= 4096));
    let unescape = |s: &str| {
        let mut out = String::new();
        let mut esc = false;
        for c in s.chars() {
            if !esc && c == '\\' {
                esc = true;
                continue;
            }
            esc = false;
            out.push(c);
        }
        out
    };
    let joined: Vec<String> = parts.iter().map(|p| unescape(p)).collect();
    let mut whole = joined.join("\n");
    whole = whole.replacen('*', "", 2);
    assert_eq!(whole, long, "the parts hold the whole text");
    for p in &joined {
        assert!(
            p.ends_with('!'),
            "cut at a line break: …{}",
            &p[p.len().saturating_sub(20)..]
        );
    }

    // markup refused: resent as plain text
    mock.state
        .reject_markup
        .store(1, std::sync::atomic::Ordering::SeqCst);
    let n = mock.sent_to(OWNER).len();
    ch.send(&brief("Сводка.\nстрока")).await.unwrap();
    let sent = mock.sent_to(OWNER);
    assert_eq!(
        sent.len(),
        n + 2,
        "the refused MarkdownV2 one and the plain one"
    );
    assert_eq!(text(&sent[n + 1]), "Сводка.\nстрока");
    assert!(sent[n + 1].get("parse_mode").is_none());
    env.daemon.shutdown().await;
}

/// telegram-bot "Not paired".
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn not_paired() {
    let home = tempfile::tempdir().unwrap();
    let mock = Mock::start("lh_test_bot").await;
    let settings = format!("{ON}nudges:\n  channels: [app, telegram]\n");
    let env = open(home.path(), &mock, &settings).await;
    let (s, v) = env.post("/v1/briefs").await;
    assert_eq!(s, 201, "{v}");
    let b: Brief = serde_json::from_value(v).unwrap();
    let tg = b
        .deliveries
        .iter()
        .find(|d| d.channel == "telegram")
        .unwrap();
    assert_eq!(tg.status, "failed");
    assert!(
        tg.error.as_deref().unwrap().contains("lh telegram pair"),
        "{tg:?}"
    );
    let (s, v) = env.post("/v1/telegram/test").await;
    assert_eq!(s, 409, "{v}");
    assert!(mock.calls("sendMessage").is_empty());
    env.daemon.shutdown().await;
}

/// telegram-bot "Status before pairing".
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn status_before_pairing() {
    let home = tempfile::tempdir().unwrap();
    let mock = Mock::start("lh_test_bot").await;
    let env = open(home.path(), &mock, ON).await;
    let r = env
        .http
        .get(format!("{}/v1/telegram", env.url))
        .bearer_auth(&env.token)
        .send()
        .await
        .unwrap();
    let body = r.text().await.unwrap();
    assert!(!body.contains(TOKEN), "token in the status");
    let st: TelegramStatus = serde_json::from_str(&body).unwrap();
    assert_eq!(st.bot.unwrap().username, "lh_test_bot");
    assert!(st.enabled && st.token_set && !st.paired && st.owner.is_none());
    // a rejected token is reported without the token
    let other = tempfile::tempdir().unwrap();
    let bad = MemoryStore::new();
    bad.set(lhd::telegram::ACCOUNT, "999:wrong").unwrap();
    let c = lhd::telegram::Config {
        secrets: Arc::new(bad),
        ..cfg(&mock, false)
    };
    let env2 = open_with(other.path(), Some(TG_OFF), c).await;
    let st = env2.status().await;
    assert!(st.bot.is_none());
    let e = st.bot_error.unwrap();
    assert!(e.contains("rejected") && !e.contains("999:wrong"), "{e}");
    // the test message reaches the owner
    env.pair(&mock, OWNER).await;
    let (s, v) = env.post("/v1/telegram/test").await;
    assert_eq!(s, 200, "{v}");
    let sent = mock.wait_sent(OWNER, 2, WAIT).await;
    assert!(text(&sent[1].body).contains("проверочное"));
    env.daemon.shutdown().await;
    env2.daemon.shutdown().await;
}
