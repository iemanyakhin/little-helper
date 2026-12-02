//! daemon-secrets scenarios: `PUT`/`DELETE /v1/secrets/{account}` and presence-only listing
//! against an in-process daemon whose secret store is a test store.

use std::sync::Arc;
use std::time::Duration;

use futures::stream::BoxStream;
use lh_models::{ChatRequest, Event};
use lh_platform::secrets::{MemoryStore, SecretError, SecretStore, TimeoutStore};
use lh_proto::ApiError;
use lh_proto::secrets::{SecretList, SecretWritten};
use serde_json::json;

struct NoModel;

impl lhd::ModelClient for NoModel {
    fn stream(&self, _req: ChatRequest) -> BoxStream<'static, Event> {
        Box::pin(futures::stream::empty())
    }
}

struct Daemon {
    url: String,
    token: String,
    http: reqwest::Client,
    _home: tempfile::TempDir,
}

impl Daemon {
    async fn start(secrets: Arc<dyn SecretStore>) -> Daemon {
        let home = tempfile::tempdir().unwrap();
        let config = home.path().join("config");
        std::fs::create_dir_all(&config).unwrap();
        let data = home.path().join("data");
        let cfg = lhd::telegram::Config {
            secrets,
            ..lhd::telegram::Config::offline()
        };
        let o =
            lhd::Options::new(data.clone(), config, Arc::new(NoModel)).with_telegram_config(cfg);
        let d = lhd::Daemon::open(o).unwrap();
        let l = lhd::bind("127.0.0.1:0".parse().unwrap()).await.unwrap();
        let addr = l.local_addr().unwrap();
        tokio::spawn(lhd::serve(l, d.router(), std::future::pending()));
        let token = std::fs::read_to_string(data.join(lh_proto::API_TOKEN_FILE))
            .unwrap()
            .trim()
            .to_string();
        Daemon {
            url: format!("http://{addr}"),
            token,
            http: reqwest::Client::new(),
            _home: home,
        }
    }

    fn req(&self, m: reqwest::Method, path: &str) -> reqwest::RequestBuilder {
        self.http
            .request(m, format!("{}{path}", self.url))
            .bearer_auth(&self.token)
    }

    async fn put(&self, account: &str, value: &str) -> reqwest::Response {
        self.req(reqwest::Method::PUT, &format!("/v1/secrets/{account}"))
            .json(&json!({ "value": value }))
            .send()
            .await
            .unwrap()
    }

    async fn delete(&self, account: &str) -> reqwest::Response {
        self.req(reqwest::Method::DELETE, &format!("/v1/secrets/{account}"))
            .send()
            .await
            .unwrap()
    }
}

/// daemon-secrets "Store and delete through the daemon".
#[tokio::test]
async fn store_and_delete_through_the_daemon() {
    let store = Arc::new(MemoryStore::new());
    let d = Daemon::start(store.clone()).await;
    let r = d.put("kimi", "  sk-test\n").await;
    assert_eq!(r.status(), 200);
    let text = r.text().await.unwrap();
    assert!(!text.contains("sk-test"), "{text}");
    let w: SecretWritten = serde_json::from_str(&text).unwrap();
    assert!(w.changed);
    assert_eq!(w.store, "memory");
    assert_eq!(store.get("kimi").unwrap().as_deref(), Some("sk-test"));

    let w: SecretWritten = d.delete("kimi").await.json().await.unwrap();
    assert!(w.changed);
    let w: SecretWritten = d.delete("kimi").await.json().await.unwrap();
    assert!(!w.changed);
    assert_eq!(store.get("kimi").unwrap(), None);
}

/// daemon-secrets "Secrets API requires the token".
#[tokio::test]
async fn secrets_api_requires_the_token() {
    let store = Arc::new(MemoryStore::new());
    let d = Daemon::start(store.clone()).await;
    let r = d
        .http
        .put(format!("{}/v1/secrets/kimi", d.url))
        .json(&json!({"value": "sk-test"}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 401);
    let r = d
        .http
        .get(format!("{}/v1/secrets?account=kimi", d.url))
        .bearer_auth("0".repeat(64))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 401);
    let r = d
        .http
        .delete(format!("{}/v1/secrets/kimi", d.url))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 401);
    assert_eq!(store.get("kimi").unwrap(), None);
}

/// daemon-secrets "Invalid account or empty value".
#[tokio::test]
async fn invalid_account_or_empty_value() {
    let store = Arc::new(MemoryStore::new());
    let d = Daemon::start(store.clone()).await;
    let r = d.put("a%20b", "sk-test").await;
    assert_eq!(r.status(), 400);
    let e: ApiError = r.json().await.unwrap();
    assert_eq!(e.error.code, "invalid_account");
    let r = d.put("kimi", "   ").await;
    assert_eq!(r.status(), 400);
    let r = d
        .req(reqwest::Method::PUT, "/v1/secrets/kimi")
        .body("not json")
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 400);
    let r = d
        .req(reqwest::Method::GET, "/v1/secrets")
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 400);
    assert_eq!(store.get("kimi").unwrap(), None);
}

/// daemon-secrets "Presence listing never returns values".
#[tokio::test]
async fn presence_listing_never_returns_values() {
    let store = Arc::new(MemoryStore::new());
    store.set("kimi", "sk-test").unwrap();
    let d = Daemon::start(store).await;
    let r = d
        .req(
            reqwest::Method::GET,
            "/v1/secrets?account=kimi&account=openai",
        )
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
    let text = r.text().await.unwrap();
    assert!(!text.contains("sk-test"), "{text}");
    let l: SecretList = serde_json::from_str(&text).unwrap();
    let got: Vec<(&str, bool)> = l
        .secrets
        .iter()
        .map(|s| (s.account.as_str(), s.present))
        .collect();
    assert_eq!(got, vec![("kimi", true), ("openai", false)]);
}

/// A store whose writes block like an unanswered Keychain dialog.
struct SlowStore;

impl SecretStore for SlowStore {
    fn get(&self, _: &str) -> Result<Option<String>, SecretError> {
        std::thread::sleep(Duration::from_millis(1500));
        Ok(None)
    }
    fn set(&self, _: &str, _: &str) -> Result<(), SecretError> {
        std::thread::sleep(Duration::from_millis(1500));
        Ok(())
    }
    fn delete(&self, _: &str) -> Result<bool, SecretError> {
        Ok(false)
    }
    fn kind(&self) -> &'static str {
        "slow"
    }
}

/// daemon-secrets "Store timeout".
#[tokio::test]
async fn store_timeout() {
    let store = Arc::new(TimeoutStore::new(
        Arc::new(SlowStore),
        Duration::from_secs(1),
    ));
    let d = Daemon::start(store).await;
    let r = d.put("kimi", "sk-test").await;
    assert_eq!(r.status(), 504);
    let e: ApiError = r.json().await.unwrap();
    assert_eq!(e.error.code, "secret_store_timeout");
    assert!(!e.error.message.contains("sk-test"));
}

/// daemon-secrets "Secret store status": the vault state (counts and names, no values) without
/// touching the store; a memory store has no vault.
#[tokio::test]
async fn secret_store_status() {
    use lh_platform::secrets::VaultStore;
    use lh_proto::secrets::SecretStoreInfo;
    let backend = Arc::new(MemoryStore::new());
    backend.set("telegram", "123:sk-status-canary").unwrap();
    let vault = Arc::new(VaultStore::new(backend.clone()));
    vault.load(&["telegram".to_string()]).unwrap();
    let d = Daemon::start(vault).await;
    let r = d
        .req(reqwest::Method::GET, "/v1/secret-store")
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
    let text = r.text().await.unwrap();
    assert!(!text.contains("sk-status-canary"), "{text}");
    let info: SecretStoreInfo = serde_json::from_str(&text).unwrap();
    let v = info.vault.unwrap();
    assert!(v.loaded && v.exists);
    assert_eq!((v.items, v.version), (1, 1));
    assert_eq!(v.migrated, ["telegram"]);
    assert_eq!(backend.get("telegram").unwrap(), None, "old item migrated");
    // Writes through the daemon land in the vault item.
    assert_eq!(d.put("kimi", "sk-test").await.status(), 200);
    let raw = backend.get("vault").unwrap().unwrap();
    assert!(raw.contains("\"kimi\""));
    assert_eq!(backend.get("kimi").unwrap(), None);

    let m = Daemon::start(Arc::new(MemoryStore::new())).await;
    let info: SecretStoreInfo = m
        .req(reqwest::Method::GET, "/v1/secret-store")
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!((info.store.as_str(), info.vault), ("memory", None));
    // Like every route it needs the token.
    let r = reqwest::get(format!("{}/v1/secret-store", m.url))
        .await
        .unwrap();
    assert_eq!(r.status(), 401);
}
