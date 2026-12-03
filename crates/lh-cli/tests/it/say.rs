//! cli-say scenarios (change add-tts): `lh say` against an in-process daemon with a fake
//! speech engine (no sound) over a temp `LH_HOME`.

use std::sync::Arc;
use std::sync::atomic::Ordering;

use assert_cmd::Command;
use futures::stream::BoxStream;
use lh_models::{ChatRequest, Event};
use lhd::speech::FakeEngine;
use predicates::prelude::PredicateBooleanExt;
use predicates::str::contains;

struct NoModel;

impl lhd::ModelClient for NoModel {
    fn stream(&self, _req: ChatRequest) -> BoxStream<'static, Event> {
        Box::pin(futures::stream::empty())
    }
}

struct Env {
    _rt: tokio::runtime::Runtime,
    url: String,
    home: tempfile::TempDir,
    engine: Arc<FakeEngine>,
}

impl Env {
    fn start(engine: FakeEngine) -> Env {
        let home = tempfile::tempdir().unwrap();
        let rt = tokio::runtime::Runtime::new().unwrap();
        let config = home.path().join("config");
        std::fs::create_dir_all(&config).unwrap();
        std::fs::write(
            config.join("settings.yaml"),
            "memory:\n  engine: sqlite\nui:\n  language: ru\n",
        )
        .unwrap();
        let engine = Arc::new(engine);
        let e2 = engine.clone();
        let addr = rt.block_on(async {
            let o = lhd::Options::new(home.path().join("data"), config.clone(), Arc::new(NoModel))
                .with_speech(e2);
            let d = lhd::Daemon::open(o).unwrap();
            let l = lhd::bind("127.0.0.1:0".parse().unwrap()).await.unwrap();
            let a = l.local_addr().unwrap();
            tokio::spawn(lhd::serve(l, d.router(), std::future::pending()));
            // the daemon lives as long as the runtime
            std::mem::forget(d);
            a
        });
        Env {
            _rt: rt,
            url: format!("http://{addr}"),
            home,
            engine,
        }
    }

    fn lh(&self) -> Command {
        let mut c = Command::cargo_bin("lh").unwrap();
        c.env("LH_HOME", self.home.path())
            .env("LH_SECRET_STORE", "memory")
            .env("LH_DAEMON", &self.url)
            .env_remove(lh_proto::API_TOKEN_ENV)
            .env_remove("XDG_CONFIG_HOME");
        c
    }
}

/// cli-say "Read text aloud from the terminal".
#[test]
fn read_text_aloud_from_the_terminal() {
    let e = Env::start(FakeEngine::new());
    e.lh()
        .args([
            "say",
            "Встреча в 15:00.\n\n```\nls\n```\n\nКонец **списка**.",
        ])
        .assert()
        .success()
        .stderr(contains("Озвучиваю (2 абз.)"));
    assert_eq!(
        e.engine.texts(),
        ["Встреча в 15 ноль-ноль.", "Конец списка."]
    );
    // stdin, voice and rate for one reading
    e.lh()
        .args(["say", "-", "--voice", "Yuri (Enhanced)", "--rate", "220"])
        .write_stdin("Из потока.")
        .assert()
        .success();
    let last = e.engine.spoken.lock().unwrap().last().cloned().unwrap();
    assert_eq!(
        last,
        (
            "Из потока.".to_string(),
            Some("Yuri (Enhanced)".to_string()),
            220
        )
    );
    e.lh()
        .args(["say", "--voices"])
        .assert()
        .success()
        .stdout(contains("ru\tMilena"))
        .stdout(contains("en\tDaniel"))
        .stdout(contains("Thomas").not());
    e.lh()
        .args(["say", "```\nx\n```"])
        .assert()
        .failure()
        .stderr(contains("Нечего озвучить"));
}

/// cli-say "Stop from another terminal".
#[test]
fn stop_from_another_terminal() {
    let e = Env::start(FakeEngine::new().holding());
    e.lh()
        .args(["say", "--no-wait", "Долгий текст."])
        .assert()
        .success()
        .stdout(contains("lh say --stop"));
    e.lh()
        .args(["say", "--stop"])
        .assert()
        .success()
        .stdout(contains("Остановлено"));
    let s: lh_proto::speech::SpeechStatus = serde_json::from_slice(
        &e.lh()
            .args(["say", "--stop", "--json"])
            .output()
            .unwrap()
            .stdout,
    )
    .unwrap();
    assert_eq!(s.state, lh_proto::speech::SpeechState::Idle);
    e.engine.hold.store(false, Ordering::SeqCst);
}

/// cli-say "No voice".
#[test]
fn no_voice() {
    let e = Env::start(FakeEngine {
        unavailable: Some("нет голоса: установите espeak-ng".into()),
        ..FakeEngine::new()
    });
    e.lh()
        .args(["say", "Привет"])
        .assert()
        .failure()
        .stderr(contains("нет голоса"));
    e.lh()
        .args(["say", "--voices"])
        .assert()
        .success()
        .stdout(contains("Голосов нет: нет голоса"));
}

/// composer-context `/say` in `lh chat`.
#[test]
fn say_command_in_chat() {
    let e = Env::start(FakeEngine::new());
    e.lh()
        .args(["chat", "/say Привет из чата"])
        .assert()
        .success();
    assert_eq!(e.engine.texts(), ["Привет из чата"]);
    e.lh()
        .args(["chat", "/say"])
        .assert()
        .code(2)
        .stderr(contains("usage: /say"));
}
