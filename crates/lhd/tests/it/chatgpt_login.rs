//! chatgpt-signin "Sign-in through the daemon" (change add-onboarding-wizard): the app starts the
//! ChatGPT sign-in, the daemon opens the browser and reports the attempt; no token and no URL
//! with `id_token_hint` in responses. The authorization server is a closed local port (discovery
//! falls back), the browser a recorder, the secret store in memory.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures::stream::BoxStream;
use lh_models::auth::chatgpt::{ChatgptAuth, Config};
use lh_models::{ChatRequest, Event};
use lh_platform::secrets::MemoryStore;
use lh_proto::ApiError;
use lh_proto::auth::{ChatgptAuthStatus, LoginState};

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
    opened: Arc<Mutex<Vec<String>>>,
    _home: tempfile::TempDir,
}

/// A port nothing listens on.
fn closed_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

impl Daemon {
    async fn start(with_chatgpt: bool) -> Daemon {
        lh_models::init_tls();
        let home = tempfile::tempdir().unwrap();
        let (data, config) = (home.path().join("data"), home.path().join("config"));
        std::fs::create_dir_all(&config).unwrap();
        let opened: Arc<Mutex<Vec<String>>> = Arc::default();
        let mut o = lhd::Options::new(data.clone(), config.clone(), Arc::new(NoModel));
        if with_chatgpt {
            let cfg = Config {
                auth_base: format!("http://127.0.0.1:{}", closed_port()),
                config_dir: config,
                data_dir: data.clone(),
                callback_port: 0,
                login_timeout: Duration::from_secs(30),
                revoke_retries: 0,
                revoke_base_delay: Duration::from_millis(1),
            };
            let auth = Arc::new(ChatgptAuth::new(cfg, Arc::new(MemoryStore::new())));
            let rec = opened.clone();
            o = o.with_chatgpt(
                auth,
                Arc::new(move |u: &str| rec.lock().unwrap().push(u.to_string())),
            );
        }
        let d = lhd::Daemon::open(o).unwrap();
        let l = lhd::bind("127.0.0.1:0".parse().unwrap()).await.unwrap();
        let addr = l.local_addr().unwrap();
        tokio::spawn(lhd::serve(l, d.router(), std::future::pending()));
        Daemon {
            url: format!("http://{addr}"),
            token: d.token().to_string(),
            http: reqwest::Client::new(),
            opened,
            _home: home,
        }
    }

    async fn status(&self) -> ChatgptAuthStatus {
        self.http
            .get(format!("{}/v1/auth/chatgpt", self.url))
            .bearer_auth(&self.token)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap()
    }

    async fn login(&self) -> reqwest::Response {
        self.http
            .post(format!("{}/v1/auth/chatgpt/login", self.url))
            .bearer_auth(&self.token)
            .send()
            .await
            .unwrap()
    }
}

fn param(url: &str, name: &str) -> String {
    lh_models::auth::chatgpt::oauth::query_params(url)
        .get(name)
        .cloned()
        .unwrap_or_else(|| panic!("no {name} in {url}"))
}

/// Scenario "Sign-in started by the app": the browser gets the authorization URL, the status
/// says waiting with the printable URL; a second start joins the same attempt; declining in the
/// browser ends it as failed with the reason.
#[tokio::test]
async fn sign_in_started_by_the_app() {
    let d = Daemon::start(true).await;
    let s = d.status().await;
    assert!(!s.signed_in && s.accounts.is_empty(), "{s:?}");
    assert_eq!(s.login, LoginState::Idle);

    let r = d.login().await;
    assert_eq!(r.status(), 200);
    let s: ChatgptAuthStatus = r.json().await.unwrap();
    assert_eq!(s.login, LoginState::Waiting, "{s:?}");
    let shown = s.url.clone().expect("printable url");
    assert!(!shown.contains("id_token_hint"), "{shown}");
    let opened = d.opened.lock().unwrap().clone();
    assert_eq!(opened.len(), 1);
    assert!(opened[0].contains("/authorize?"), "{}", opened[0]);

    // a second start while waiting: same attempt, the browser is not opened again
    let again: ChatgptAuthStatus = d.login().await.json().await.unwrap();
    assert_eq!(again.login, LoginState::Waiting);
    assert_eq!(again.url.as_deref(), Some(shown.as_str()));
    assert_eq!(d.opened.lock().unwrap().len(), 1);

    // the browser comes back: consent declined
    let redirect = param(&opened[0], "redirect_uri");
    let state = param(&opened[0], "state");
    let _ = reqwest::get(format!("{redirect}?error=access_denied&state={state}")).await;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
    let s = loop {
        let s = d.status().await;
        if s.login != LoginState::Waiting || tokio::time::Instant::now() > deadline {
            break s;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    };
    assert_eq!(s.login, LoginState::Failed, "{s:?}");
    assert!(
        s.error.as_deref().unwrap_or("").contains("declined"),
        "{s:?}"
    );
    assert!(s.url.is_none() && !s.signed_in);
}

/// A daemon without a sign-in source answers 503 `chatgpt_unavailable` (not the unknown route).
#[tokio::test]
async fn sign_in_unavailable_without_source() {
    let d = Daemon::start(false).await;
    let r = d.login().await;
    assert_eq!(r.status(), 503);
    let e: ApiError = r.json().await.unwrap();
    assert_eq!(e.error.code, "chatgpt_unavailable");
}
