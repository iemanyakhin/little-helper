//! threads "Restart during a turn": the real `lhd` binary is killed (SIGKILL) while a model call
//! hangs, then started again over the same `LH_HOME`.

use std::process::{Child, Command, Stdio};
use std::time::Duration;

use lh_models::mock::{MockServer, Reply};
use lh_proto::{EventKind, EventList, Thread, ThreadStatus};

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

fn spawn_lhd(home: &std::path::Path, port: u16) -> Child {
    Command::new(env!("CARGO_BIN_EXE_lhd"))
        .env("LH_HOME", home)
        .env("LH_SECRET_STORE", "memory")
        .env("LH_LISTEN", format!("127.0.0.1:{port}"))
        .env("LH_LOG", "warn")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap()
}

/// Poll `/v1/health` until the daemon answers; the 60 s bound is generous for a loaded machine.
async fn wait_ready(base: &str) {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(60);
    while tokio::time::Instant::now() < deadline {
        if reqwest::get(format!("{base}/v1/health")).await.is_ok() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("lhd did not start");
}

struct Kill(Child);
impl Drop for Kill {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[tokio::test]
async fn restart_during_a_turn() {
    lh_models::init_tls();
    let mock = MockServer::start(vec![Reply::Hang]).await;
    let home = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(home.path().join("config")).unwrap();
    std::fs::write(
        home.path().join("config/providers.yaml"),
        format!(
            "mock:\n  protocol: openai-responses\n  base_url: {}\n  key: none\n",
            mock.url()
        ),
    )
    .unwrap();
    let port = free_port();
    let base = format!("http://127.0.0.1:{port}");
    let mut lhd = Kill(spawn_lhd(home.path(), port));
    wait_ready(&base).await;
    let token = std::fs::read_to_string(home.path().join("data/api-token")).unwrap();
    let http = reqwest::Client::new();
    let t: Thread = http
        .post(format!("{base}/v1/threads"))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let r = http
        .post(format!("{base}/v1/threads/{}/messages", t.id))
        .bearer_auth(&token)
        .json(&serde_json::json!({"text": "hi", "model": "mock/m"}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 202);
    // wait until the model request is in flight
    for _ in 0..3000 {
        if !mock.requests().is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(mock.requests().len(), 1, "model call started");
    lhd.0.kill().unwrap(); // SIGKILL: no graceful shutdown
    lhd.0.wait().unwrap();

    let _lhd2 = Kill(spawn_lhd(home.path(), port));
    wait_ready(&base).await;
    let th: Thread = http
        .get(format!("{base}/v1/threads/{}", t.id))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(th.status, ThreadStatus::Idle);
    let evs: EventList = http
        .get(format!("{base}/v1/threads/{}/events", t.id))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let last = evs.events.last().unwrap();
    assert!(
        matches!(&last.kind, EventKind::TurnFailed { class, .. } if class == "interrupted"),
        "{last:?}"
    );
    let types: Vec<_> = evs.events.iter().map(|e| e.kind.type_name()).collect();
    assert_eq!(types, ["user_message", "turn_started", "turn_failed"]);
}
