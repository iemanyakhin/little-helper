//! daemon-secrets "No value in logs", in its own test binary: the log subscriber is global, so
//! no other test can race with it over tracing's callsite cache.

use std::io::Write;
use std::sync::{Arc, Mutex};

use futures::stream::BoxStream;
use lh_models::{ChatRequest, Event};
use lh_platform::secrets::MemoryStore;
use serde_json::json;

struct NoModel;

impl lhd::ModelClient for NoModel {
    fn stream(&self, _req: ChatRequest) -> BoxStream<'static, Event> {
        Box::pin(futures::stream::empty())
    }
}

/// Collects formatted log lines.
#[derive(Clone, Default)]
struct Buf(Arc<Mutex<Vec<u8>>>);

impl Write for Buf {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(b);
        Ok(b.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// daemon-secrets "No value in logs".
#[tokio::test]
async fn no_value_in_logs() {
    let buf = Buf::default();
    let w = buf.clone();
    let sub = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::TRACE)
        .with_ansi(false)
        .with_writer(move || w.clone())
        .finish();
    tracing::subscriber::set_global_default(sub).unwrap();
    let home = tempfile::tempdir().unwrap();
    let data = home.path().join("data");
    let cfg = lhd::telegram::Config {
        secrets: Arc::new(MemoryStore::new()),
        ..lhd::telegram::Config::offline()
    };
    let o = lhd::Options::new(data.clone(), home.path().join("config"), Arc::new(NoModel))
        .with_telegram_config(cfg);
    let d = lhd::Daemon::open(o).unwrap();
    let l = lhd::bind("127.0.0.1:0".parse().unwrap()).await.unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(lhd::serve(l, d.router(), std::future::pending()));
    let token = std::fs::read_to_string(data.join(lh_proto::API_TOKEN_FILE)).unwrap();
    let http = reqwest::Client::new();
    let r = http
        .put(format!("{url}/v1/secrets/kimi"))
        .bearer_auth(token.trim())
        .json(&json!({"value": "sk-log-canary"}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
    for m in [reqwest::Method::GET, reqwest::Method::DELETE] {
        let path = if m == reqwest::Method::GET {
            "/v1/secrets?account=kimi"
        } else {
            "/v1/secrets/kimi"
        };
        let r = http
            .request(m, format!("{url}{path}"))
            .bearer_auth(token.trim())
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 200);
    }
    let log = String::from_utf8(buf.0.lock().unwrap().clone()).unwrap();
    assert!(log.contains("secret stored"), "{log}");
    assert!(log.contains("kimi"), "{log}");
    assert!(!log.contains("sk-log-canary"), "{log}");
}
