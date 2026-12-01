//! Sign in with ChatGPT (spec: chatgpt-signin) against the mock OAuth server and the scripted
//! Responses mock. No real accounts, browsers or tokens: the mock signs ID tokens with a test
//! RSA key and secrets live in the memory store.

mod common;

use std::path::Path;
use std::sync::Arc;

use common::*;
use futures::StreamExt;
use futures::future::BoxFuture;
use lh_models::auth::chatgpt::oauth::{self, AuthorizeKind, AuthorizeParams};
use lh_models::auth::chatgpt::{
    Accounts, AuthUrl, ChatgptAuth, Config, LoginError, LoginOptions, LoginOutcome, Record,
};
use lh_models::mock::oauth::{MockOAuth, browser_get};
use lh_models::mock::{MockServer, Reply};
use lh_models::protocol::siwc;
use lh_models::{
    ChatRequest, Client, ErrorKind, Event, KeyStatus, ModelError, ProtocolKind, Registry, Secret,
    StopReason, TokenSource,
};
use lh_platform::paths::Paths;
use lh_platform::secrets::MemoryStore;
use serde_json::{Value, json};

struct Env {
    oauth: Arc<MockOAuth>,
    home: tempfile::TempDir,
    store: Arc<MemoryStore>,
    auth: Arc<ChatgptAuth>,
}

fn paths(home: &Path) -> Paths {
    Paths {
        data: home.join("data"),
        config: home.join("config"),
        cache: home.join("cache"),
        logs: home.join("logs"),
    }
}

fn config(home: &Path, oauth: &MockOAuth) -> Config {
    let mut cfg = Config::new(&paths(home));
    cfg.auth_base = oauth.url();
    cfg.callback_port = 0;
    cfg.login_timeout = std::time::Duration::from_secs(20);
    cfg.revoke_base_delay = std::time::Duration::from_millis(10);
    cfg
}

async fn setup() -> Env {
    let oauth = Arc::new(MockOAuth::start().await);
    let home = tempfile::tempdir().unwrap();
    let cfg = config(home.path(), &oauth);
    let store = Arc::new(MemoryStore::new());
    let auth = Arc::new(ChatgptAuth::new(cfg, store.clone()));
    Env {
        oauth,
        home,
        store,
        auth,
    }
}

type Browser = Box<dyn FnOnce(&MockOAuth, &str) -> String + Send>;

/// Run one login; `browser` turns the authorization URL into the callback URL the browser opens.
async fn login_with(
    env: &Env,
    opts: LoginOptions,
    browser: Browser,
) -> (Result<LoginOutcome, LoginError>, AuthUrl, (u16, String)) {
    let oauth = env.oauth.clone();
    let (tx, rx) = std::sync::mpsc::channel();
    let res = env
        .auth
        .login(&opts, move |u: &AuthUrl| {
            let u = u.clone();
            std::thread::spawn(move || {
                let cb = browser(&oauth, &u.url);
                let page = browser_get(&cb);
                tx.send((u, page)).unwrap();
            });
        })
        .await;
    let (url, page) = rx.recv().unwrap();
    (res, url, page)
}

fn approve() -> Browser {
    Box::new(|o: &MockOAuth, url: &str| o.authorize(url))
}

async fn login(env: &Env) -> LoginOutcome {
    let (r, _, _) = login_with(env, LoginOptions::default(), approve()).await;
    r.expect("login")
}

fn q(url: &str) -> std::collections::BTreeMap<String, String> {
    oauth::query_params(url)
}

fn token_calls(o: &MockOAuth, grant: &str) -> usize {
    o.requests()
        .iter()
        .filter(|r| {
            r.path.ends_with("/oauth/token")
                && r.form.get("grant_type").map(String::as_str) == Some(grant)
        })
        .count()
}

fn record(env: &Env, client_id: &str) -> Option<Record> {
    Record::load(env.store.as_ref(), client_id).unwrap()
}

fn chatgpt_client(env: &Env, api: &str) -> Client {
    let mut reg = Registry::presets();
    reg.get_mut("chatgpt").unwrap().base_url = api.to_string();
    client(reg, env.store.clone()).with_token_source("chatgpt", env.auth.clone())
}

/// A signed-in token source without OAuth, for request-policy and error tests.
struct FixedToken;

impl TokenSource for FixedToken {
    fn status(&self) -> KeyStatus {
        KeyStatus::Ok
    }
    fn token(&self) -> BoxFuture<'_, Result<Secret, ModelError>> {
        Box::pin(async { Ok(Secret::new("at-fixed")) })
    }
}

fn policy_client(api: &str) -> Client {
    let mut reg = Registry::presets();
    reg.get_mut("chatgpt").unwrap().base_url = api.to_string();
    client(reg, Arc::new(MemoryStore::new())).with_token_source("chatgpt", Arc::new(FixedToken))
}

fn sse_events(events: &[Value]) -> Reply {
    Reply::Sse(
        events
            .iter()
            .map(|e| format!("event: {}\ndata: {e}\n\n", e["type"].as_str().unwrap()))
            .collect(),
    )
}

fn delta(t: &str) -> Value {
    json!({"type": "response.output_text.delta", "output_index": 0, "delta": t})
}

async fn collect(c: &Client, req: ChatRequest) -> Vec<Event> {
    c.stream(req).collect().await
}

fn last_error(ev: &[Event]) -> &ModelError {
    match ev.last() {
        Some(Event::Error(e)) => e,
        other => panic!("expected an error, got {other:?}"),
    }
}

// --- 1. OAuth building blocks ---------------------------------------------------------------

#[tokio::test]
async fn reused_across_sign_ins() {
    let env = setup().await;
    let (r1, u1, _) = login_with(&env, LoginOptions::default(), approve()).await;
    r1.unwrap();
    let (r2, u2, _) = login_with(&env, LoginOptions::default(), approve()).await;
    r2.unwrap();
    let h1 = q(&u1.url)["ext_agent_host_id"].clone();
    assert!(h1.starts_with("urn:uuid:"), "{h1}");
    assert_eq!(h1, q(&u2.url)["ext_agent_host_id"]);
    assert_eq!(
        std::fs::read_to_string(env.home.path().join("data/host_id")).unwrap(),
        h1
    );
    // A second host (other data dir) gets its own id.
    let other = tempfile::tempdir().unwrap();
    assert_ne!(oauth::host_id(other.path()).unwrap(), h1);
}

#[tokio::test]
async fn first_sign_in() {
    let env = setup().await;
    let (r, u, page) = login_with(&env, LoginOptions::default(), approve()).await;
    let out = r.unwrap();
    let p = q(&u.url);
    assert_eq!(p["client_id"], "dynamic_agent_client");
    assert!(
        u.url.contains("agent_name_hint=Little%20Helper"),
        "{}",
        u.display
    );
    assert!(p["ext_agent_host_id"].starts_with("urn:uuid:"));
    assert_eq!(p["code_challenge_method"], "S256");
    assert_eq!(p["code_challenge"].len(), 43);
    assert_eq!(p["response_type"], "code");
    assert_eq!(p["scope"], oauth::SCOPES);
    assert_eq!(p["resource"], "https://api.openai.com/v1");
    assert!(!p["state"].is_empty() && !p["nonce"].is_empty());
    let redirect = &p["redirect_uri"];
    let port = redirect
        .strip_prefix("http://127.0.0.1:")
        .and_then(|r| r.strip_suffix("/auth/callback"))
        .unwrap_or_else(|| panic!("{redirect}"));
    assert!(port.parse::<u16>().is_ok());
    assert!(
        u.url
            .starts_with(&format!("{}/api/accounts/authorize?", env.oauth.url()))
    );
    // The code exchange used the issued client id, the verifier and the same redirect URI.
    let ex = env
        .oauth
        .requests()
        .into_iter()
        .find(|r| r.form.get("grant_type").map(String::as_str) == Some("authorization_code"))
        .unwrap();
    assert_eq!(ex.form["client_id"], out.account.client_id);
    assert_ne!(out.account.client_id, "dynamic_agent_client");
    assert_eq!(&ex.form["redirect_uri"], redirect);
    assert_eq!(ex.form["resource"], "https://api.openai.com/v1");
    assert!(!ex.form.contains_key("client_secret"));
    assert_eq!(page.0, 200);
    assert!(out.account.plan_usage && out.account.signed_in);
}

#[tokio::test]
async fn returning_sign_in() {
    let env = setup().await;
    let first = login(&env).await;
    let cid = first.account.client_id.clone();
    let (r, u, _) = login_with(&env, LoginOptions::default(), approve()).await;
    r.unwrap();
    let p = q(&u.url);
    assert_eq!(p["client_id"], cid);
    assert!(p.contains_key("id_token_hint"));
    assert_eq!(p["login_hint"], "user@example.com");
    assert!(!p.contains_key("agent_name_hint"));
    // The printable URL never carries the ID token.
    assert!(!q(&u.display).contains_key("id_token_hint"));
    assert_eq!(q(&u.display)["client_id"], cid);
}

#[test]
fn authorization_url_builder() {
    let kind = AuthorizeKind::Reauthorize {
        client_id: "oaiapp_x".into(),
        id_token_hint: Some("eyJ.hint.sig".into()),
        login_hint: Some("user@example.com".into()),
        consent: true,
    };
    let p = AuthorizeParams {
        endpoint: "https://auth.openai.com/api/accounts/authorize",
        host_id: "urn:uuid:00000000-0000-4000-8000-000000000000",
        redirect_uri: "http://127.0.0.1:1455/auth/callback",
        state: "s",
        nonce: "n",
        code_challenge: "c",
        kind: &kind,
    };
    let full = oauth::authorize_url(&p, true);
    assert!(full.contains("client_id=oaiapp_x"));
    assert!(full.contains("id_token_hint=eyJ.hint.sig"));
    assert!(full.contains("login_hint=user%40example.com"));
    assert!(full.contains("prompt=consent"));
    assert!(full.contains("redirect_uri=http%3A%2F%2F127.0.0.1%3A1455%2Fauth%2Fcallback"));
    assert!(!oauth::authorize_url(&p, false).contains("id_token_hint"));
}

// --- 2. Sign-in flow --------------------------------------------------------------------------

fn nothing_stored(env: &Env) {
    let a = Accounts::load(&env.home.path().join("config")).unwrap();
    assert!(a.chatgpt.is_empty(), "{a:?}");
    for i in 1..10 {
        assert_eq!(record(env, &format!("oaiapp_test{i}")), None);
    }
}

#[tokio::test]
async fn state_mismatch() {
    let env = setup().await;
    let (r, _, page) = login_with(
        &env,
        LoginOptions::default(),
        Box::new(|o: &MockOAuth, url: &str| o.authorize(url).replace("&state=", "&state=forged")),
    )
    .await;
    assert!(matches!(r, Err(LoginError::Rejected(_))), "{r:?}");
    assert_eq!(token_calls(&env.oauth, "authorization_code"), 0);
    assert_eq!(page.0, 400);
    assert!(page.1.contains("rejected"), "{}", page.1);
    nothing_stored(&env);
}

#[tokio::test]
async fn consent_declined() {
    let env = setup().await;
    let (r, _, page) = login_with(
        &env,
        LoginOptions::default(),
        Box::new(|o: &MockOAuth, url: &str| o.decline(url)),
    )
    .await;
    assert_eq!(r.unwrap_err(), LoginError::Declined);
    assert!(LoginError::Declined.to_string().contains("not authorized"));
    assert_eq!(token_calls(&env.oauth, "authorization_code"), 0);
    assert!(page.1.contains("not authorized"), "{}", page.1);
    nothing_stored(&env);
}

#[tokio::test]
async fn missing_issued_client_id_on_registration() {
    let env = setup().await;
    let (r, _, _) = login_with(
        &env,
        LoginOptions::default(),
        Box::new(|o: &MockOAuth, url: &str| {
            let cb = o.authorize(url);
            let (base, _) = cb.split_once("&client_id=").unwrap();
            base.to_string()
        }),
    )
    .await;
    let e = r.unwrap_err();
    assert!(matches!(e, LoginError::Incomplete(_)), "{e:?}");
    assert!(e.to_string().contains("registration is incomplete"), "{e}");
    assert_eq!(token_calls(&env.oauth, "authorization_code"), 0);
    nothing_stored(&env);
}

#[tokio::test]
async fn wrong_nonce() {
    let env = setup().await;
    env.oauth.set_wrong_nonce(true);
    let (r, _, _) = login_with(&env, LoginOptions::default(), approve()).await;
    let e = r.unwrap_err();
    assert!(matches!(e, LoginError::InvalidToken(_)), "{e:?}");
    assert!(e.to_string().contains("nonce"), "{e}");
    nothing_stored(&env);
}

#[tokio::test]
async fn reauthorization_with_another_account_is_rejected() {
    let env = setup().await;
    let first = login(&env).await;
    env.oauth.set_user("someone-else", "other@example.com");
    let (r, _, _) = login_with(&env, LoginOptions::default(), approve()).await;
    assert!(matches!(r, Err(LoginError::SubjectMismatch(_))), "{r:?}");
    let rec = record(&env, &first.account.client_id).unwrap();
    assert_eq!(rec.subject, "user-sub-1");
}

#[tokio::test]
async fn plan_scope_not_granted() {
    let env = setup().await;
    env.oauth
        .set_grant_scope("email offline_access openid profile resource.invoke");
    let out = login(&env).await;
    assert!(!out.account.plan_usage);
    assert!(!out.show_plan_notice);
    assert_eq!(out.account.plan_usage_state(), "disabled");
    let m = MockServer::start(vec![Reply::sse_file(&fixture(
        ProtocolKind::OpenaiResponses,
        "text.sse",
    ))])
    .await;
    let c = chatgpt_client(&env, &m.url());
    assert!(matches!(
        c.key_status(c.registry().get("chatgpt").unwrap()),
        KeyStatus::Error(_)
    ));
    let ev = collect(&c, ChatRequest::user("chatgpt/gpt-test", "hi")).await;
    let e = last_error(&ev);
    assert_eq!(e.kind, ErrorKind::Auth);
    assert!(e.message.contains("lh login chatgpt"), "{e}");
    assert!(
        m.requests().is_empty(),
        "no inference without the plan scope"
    );
    // Signing in again asks for consent explicitly.
    env.oauth.set_grant_scope(oauth::SCOPES);
    let (r, u, _) = login_with(&env, LoginOptions::default(), approve()).await;
    assert!(r.unwrap().account.plan_usage);
    assert_eq!(q(&u.url)["prompt"], "consent");
}

fn files_under(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            files_under(&p, out);
        } else {
            out.push(p);
        }
    }
}

#[tokio::test]
async fn no_tokens_on_disk() {
    let env = setup().await;
    let out = login(&env).await;
    let rec = record(&env, &out.account.client_id).unwrap();
    let secrets = [
        rec.access_token.clone().unwrap(),
        rec.refresh_token.clone().unwrap(),
        rec.id_token.clone().unwrap(),
    ];
    let mut files = Vec::new();
    for d in ["config", "data", "cache"] {
        files_under(&env.home.path().join(d), &mut files);
    }
    assert!(files.iter().any(|f| f.ends_with("accounts.json")));
    for f in &files {
        let text = String::from_utf8_lossy(&std::fs::read(f).unwrap()).to_string();
        for s in &secrets {
            assert!(
                !text.contains(s.as_str()),
                "{} contains a token",
                f.display()
            );
        }
    }
    // The record follows the documented shape.
    assert_eq!(rec.issuer, env.oauth.url());
    assert_eq!(rec.subject, "user-sub-1");
    assert_eq!(rec.email.as_deref(), Some("user@example.com"));
    assert!(rec.ext_agent_host_id.starts_with("urn:uuid:"));
    assert!(rec.has_plan_scope());
}

#[tokio::test]
async fn shown_only_once() {
    let env = setup().await;
    assert!(login(&env).await.show_plan_notice);
    assert!(!login(&env).await.show_plan_notice);
}

// --- 3. Token lifecycle -------------------------------------------------------------------------

fn text_sse() -> Reply {
    Reply::sse_file(&fixture(ProtocolKind::OpenaiResponses, "text.sse"))
}

/// platform-secrets "Keychain dialog unanswered", ChatGPT token loading: the token record read
/// times out and the request fails with class `auth` without reaching the API.
#[tokio::test]
async fn keychain_dialog_unanswered_for_chatgpt_tokens() {
    let env = setup().await;
    login(&env).await;
    let auth = Arc::new(ChatgptAuth::new(
        config(env.home.path(), &env.oauth),
        unanswered_keychain(env.store.clone()),
    ));
    let api = MockServer::start(vec![text_sse()]).await;
    let mut reg = Registry::presets();
    reg.get_mut("chatgpt").unwrap().base_url = api.url();
    let c = client(reg, env.store.clone()).with_token_source("chatgpt", auth);
    let ev = collect(&c, ChatRequest::user("chatgpt/gpt-test", "hi")).await;
    let e = last_error(&ev);
    assert_eq!(e.kind, ErrorKind::Auth, "{e}");
    assert_keychain_timeout_message(&e.message);
    assert!(api.requests().is_empty());
}

#[tokio::test]
async fn expired_access_token() {
    let env = setup().await;
    env.oauth.set_access_ttl(0);
    let out = login(&env).await;
    let before = record(&env, &out.account.client_id).unwrap();
    env.oauth.set_access_ttl(3600);
    let m = MockServer::start(vec![text_sse()]).await;
    let c = chatgpt_client(&env, &m.url());
    let ev = collect(&c, ChatRequest::user("chatgpt/gpt-test", "hi")).await;
    assert_eq!(ev.last(), Some(&Event::Done(StopReason::EndTurn)), "{ev:?}");
    assert_eq!(token_calls(&env.oauth, "refresh_token"), 1);
    let refresh = env
        .oauth
        .requests()
        .into_iter()
        .find(|r| r.form.get("grant_type").map(String::as_str) == Some("refresh_token"))
        .unwrap();
    assert_eq!(refresh.form["client_id"], out.account.client_id);
    assert_eq!(refresh.form["resource"], "https://api.openai.com/v1");
    assert!(!refresh.form.contains_key("scope"));
    let after = record(&env, &out.account.client_id).unwrap();
    assert_ne!(
        after.refresh_token, before.refresh_token,
        "replacement stored"
    );
    assert_ne!(after.access_token, before.access_token);
    assert!(after.expires_at > before.expires_at);
    let auth = m.requests()[0].header("authorization").unwrap().to_string();
    assert_eq!(auth, format!("Bearer {}", after.access_token.unwrap()));
    // A fresh token is used as is.
    let _ = collect(&c, ChatRequest::user("chatgpt/gpt-test", "hi")).await;
    assert_eq!(token_calls(&env.oauth, "refresh_token"), 1);
}

#[tokio::test]
async fn concurrent_refreshes_are_serialized() {
    let env = setup().await;
    env.oauth.set_access_ttl(0);
    login(&env).await;
    env.oauth.set_access_ttl(3600);
    let a = env.auth.clone();
    let b = env.auth.clone();
    let (x, y) = tokio::join!(a.access_token(), b.access_token());
    assert_eq!(x.unwrap(), y.unwrap());
    // One rotation: a second refresh with the old token would have hit refresh_token_reused.
    assert_eq!(token_calls(&env.oauth, "refresh_token"), 1);
}

#[tokio::test]
async fn refresh_token_reused() {
    let env = setup().await;
    env.oauth.set_access_ttl(0);
    let out = login(&env).await;
    env.oauth
        .push_token_reply(400, r#"{"error":"refresh_token_reused"}"#);
    let m = MockServer::start(vec![text_sse()]).await;
    let c = chatgpt_client(&env, &m.url());
    let ev = collect(&c, ChatRequest::user("chatgpt/gpt-test", "hi")).await;
    let e = last_error(&ev);
    assert_eq!(e.kind, ErrorKind::Auth);
    assert!(e.message.contains("lh login chatgpt"), "{e}");
    assert!(e.message.contains("refresh_token_reused"), "{e}");
    let rec = record(&env, &out.account.client_id).unwrap();
    assert_eq!(rec.access_token, None);
    assert_eq!(rec.refresh_token, None);
    let acc = env.auth.accounts().unwrap();
    assert_eq!(acc.active().unwrap().plan_usage_state(), "signed out");
    assert_eq!(acc.active().unwrap().client_id, out.account.client_id);
    assert!(m.requests().is_empty());
}

#[tokio::test]
async fn network_failure_during_refresh() {
    let env = setup().await;
    env.oauth.set_access_ttl(0);
    let out = login(&env).await;
    let before = record(&env, &out.account.client_id).unwrap();
    env.oauth.override_endpoint(
        "token_endpoint",
        "http://127.0.0.1:9/api/accounts/oauth/token",
    );
    let m = MockServer::start(vec![text_sse()]).await;
    let c = chatgpt_client(&env, &m.url());
    let ev = collect(&c, ChatRequest::user("chatgpt/gpt-test", "hi")).await;
    let e = last_error(&ev);
    assert_eq!(e.kind, ErrorKind::Network, "{e}");
    assert_eq!(record(&env, &out.account.client_id).unwrap(), before);
    assert!(env.auth.accounts().unwrap().active().unwrap().signed_in);
}

#[tokio::test]
async fn sign_out_revokes_and_keeps_registration() {
    let env = setup().await;
    let out = login(&env).await;
    let rt = record(&env, &out.account.client_id)
        .unwrap()
        .refresh_token
        .unwrap();
    let r = env.auth.logout(None).await.unwrap();
    assert!(r.revoked);
    let rev = env
        .oauth
        .requests()
        .into_iter()
        .find(|r| r.path.ends_with("/revoke"))
        .unwrap();
    assert_eq!(rev.form["token"], rt);
    assert_eq!(rev.form["token_type_hint"], "refresh_token");
    assert_eq!(rev.form["client_id"], out.account.client_id);
    assert_eq!(record(&env, &out.account.client_id), None);
    let acc = env.auth.accounts().unwrap();
    assert_eq!(acc.chatgpt.len(), 1);
    assert_eq!(acc.chatgpt[0].plan_usage_state(), "signed out");
    // Sign-in after sign-out reuses the client id, without an ID token hint.
    let (r, u, _) = login_with(&env, LoginOptions::default(), approve()).await;
    r.unwrap();
    assert_eq!(q(&u.url)["client_id"], out.account.client_id);
    assert!(!q(&u.url).contains_key("id_token_hint"));
}

#[tokio::test]
async fn revocation_unreachable() {
    let env = setup().await;
    let out = login(&env).await;
    env.oauth
        .override_endpoint("revocation_endpoint", "http://127.0.0.1:9/revoke");
    let r = env.auth.logout(None).await.unwrap();
    assert!(!r.revoked);
    assert!(r.detail.is_some());
    assert_eq!(record(&env, &out.account.client_id), None, "tokens cleared");
    assert_eq!(env.auth.accounts().unwrap().chatgpt.len(), 1);
}

// --- 4. Provider integration --------------------------------------------------------------------

#[tokio::test]
async fn temperature_dropped() {
    let m = MockServer::start(vec![text_sse()]).await;
    let c = policy_client(&m.url());
    let mut req = text_request("chatgpt/gpt-test");
    req.temperature = Some(0.2);
    req.max_tokens = Some(100);
    req.extra
        .insert("previous_response_id".into(), json!("resp_1"));
    req.extra.insert("store".into(), json!(true));
    let ev = collect(&c, req).await;
    assert_eq!(ev.last(), Some(&Event::Done(StopReason::EndTurn)));
    let r = &m.requests()[0];
    assert_eq!(r.path, "/responses");
    assert_eq!(r.header("authorization"), Some("Bearer at-fixed"));
    let b = r.json();
    for f in [
        "temperature",
        "max_output_tokens",
        "previous_response_id",
        "top_p",
        "user",
    ] {
        assert!(b.get(f).is_none(), "{f} in {b}");
    }
    assert_eq!(b["store"], false);
    assert_eq!(b["stream"], true);
    assert_eq!(b["instructions"], "Ты помощник.");
    assert_eq!(b["model"], "gpt-test");
    assert!(b["input"].is_array());
}

#[tokio::test]
async fn stream_ends_without_completion() {
    let m = MockServer::start(vec![sse_events(&[delta("При"), delta("вет")])]).await;
    let c = policy_client(&m.url());
    let ev = collect(&c, ChatRequest::user("chatgpt/gpt-test", "hi")).await;
    assert_eq!(ev[0], Event::TextDelta("При".into()));
    assert_eq!(ev[1], Event::TextDelta("вет".into()));
    assert_eq!(ev.len(), 3, "{ev:?}");
    assert_eq!(last_error(&ev).kind, ErrorKind::Network);
}

#[tokio::test]
async fn incomplete_response_is_an_error() {
    let m = MockServer::start(vec![sse_events(&[
        delta("x"),
        json!({"type": "response.incomplete", "response": {"incomplete_details": {"reason": "content_filter"}}}),
    ])])
    .await;
    let c = policy_client(&m.url());
    let ev = collect(&c, ChatRequest::user("chatgpt/gpt-test", "hi")).await;
    let e = last_error(&ev);
    assert!(e.message.contains("content_filter"), "{e}");
}

fn api_error(status: u16, code: &str, param: Option<&str>) -> Reply {
    Reply::status(
        status,
        &json!({"error": {"code": code, "message": "m", "param": param, "type": "invalid_request_error"}})
            .to_string(),
    )
}

#[tokio::test]
async fn usage_temporarily_unavailable() {
    let m = MockServer::start(vec![
        api_error(503, "subscription_sharing_usage_unavailable", None),
        text_sse(),
    ])
    .await;
    let c = policy_client(&m.url());
    let ev = collect(&c, ChatRequest::user("chatgpt/gpt-test", "hi")).await;
    assert_eq!(ev.last(), Some(&Event::Done(StopReason::EndTurn)), "{ev:?}");
    assert_eq!(m.requests().len(), 2);
}

#[tokio::test]
async fn usage_limit_mid_stream() {
    let m = MockServer::start(vec![sse_events(&[
        delta("Hel"),
        json!({"type": "response.failed", "response": {"status": "failed", "error": {"code": "subscription_sharing_usage_limit_exceeded", "message": "limit"}}}),
    ])])
    .await;
    let c = policy_client(&m.url());
    let ev = collect(&c, ChatRequest::user("chatgpt/gpt-test", "hi")).await;
    assert_eq!(ev[0], Event::TextDelta("Hel".into()));
    let e = last_error(&ev);
    assert_eq!(e.kind, ErrorKind::RateLimit);
    assert!(e.message.contains("Usage limit reached"), "{e}");
    assert!(
        e.message.contains("https://chatgpt.com/settings/usage"),
        "{e}"
    );
    assert_eq!(m.requests().len(), 1);
}

#[tokio::test]
async fn usage_limit_before_stream_is_not_retried() {
    let m = MockServer::start(vec![
        api_error(429, "subscription_sharing_usage_limit_exceeded", None),
        text_sse(),
    ])
    .await;
    let c = policy_client(&m.url());
    let ev = collect(&c, ChatRequest::user("chatgpt/gpt-test", "hi")).await;
    assert_eq!(last_error(&ev).kind, ErrorKind::RateLimit);
    assert_eq!(m.requests().len(), 1);
}

#[tokio::test]
async fn unsupported_capability() {
    let m = MockServer::start(vec![
        api_error(
            400,
            "subscription_sharing_unsupported_capability",
            Some("tools"),
        ),
        text_sse(),
    ])
    .await;
    let c = policy_client(&m.url());
    let ev = collect(&c, ChatRequest::user("chatgpt/gpt-test", "hi")).await;
    let e = last_error(&ev);
    assert_eq!(e.kind, ErrorKind::InvalidRequest);
    assert!(e.message.contains("`tools`"), "{e}");
    assert_eq!(m.requests().len(), 1);
}

#[tokio::test]
async fn request_errors_are_not_retried() {
    for (status, code, kind) in [
        (
            403,
            "subscription_sharing_user_not_eligible",
            ErrorKind::Auth,
        ),
        (401, "subscription_sharing_invalid_user", ErrorKind::Auth),
        (
            403,
            "subscription_sharing_route_not_supported",
            ErrorKind::InvalidRequest,
        ),
        (
            403,
            "chatpass_v2_scope_not_authorized",
            ErrorKind::InvalidRequest,
        ),
    ] {
        let m = MockServer::start(vec![api_error(status, code, None), text_sse()]).await;
        let c = policy_client(&m.url());
        let ev = collect(&c, ChatRequest::user("chatgpt/gpt-test", "hi")).await;
        assert_eq!(last_error(&ev).kind, kind, "{code}");
        assert_eq!(m.requests().len(), 1, "{code}");
    }
}

#[tokio::test]
async fn catalog_filtering() {
    let body = json!({"models": [
        {"slug": "gpt-a", "display_name": "GPT A", "visibility": "list"},
        {"slug": "gpt-hidden", "display_name": "Hidden", "visibility": "hide"},
        {"slug": "gpt-b", "display_name": "GPT B", "visibility": "list"},
    ]});
    let m = MockServer::start(vec![Reply::status(200, &body.to_string())]).await;
    let c = policy_client(&m.url());
    let cat = c.catalog("chatgpt").await.unwrap();
    let got: Vec<(&str, &str)> = cat
        .iter()
        .map(|m| (m.id.as_str(), m.display_name.as_str()))
        .collect();
    assert_eq!(got, [("gpt-a", "GPT A"), ("gpt-b", "GPT B")]);
    let r = &m.requests()[0];
    assert_eq!((r.method.as_str(), r.path.as_str()), ("GET", "/models"));
    assert_eq!(r.header("authorization"), Some("Bearer at-fixed"));
    assert_eq!(siwc::parse_catalog(&json!({})), vec![]);
}

#[test]
fn id_token_validation_rules() {
    use lh_models::auth::chatgpt::jwt::{Expect, validate};
    use lh_models::mock::oauth::{jwks, sign_jwt};
    let now = 1_800_000_000;
    let claims = json!({"iss": "https://auth.openai.com", "aud": "oaiapp_x", "sub": "s",
                        "email": "u@example.com", "nonce": "n", "exp": now + 3600});
    let expect = Expect {
        issuer: "https://auth.openai.com",
        audience: "oaiapp_x",
        nonce: "n",
        now,
    };
    let ok = validate(&sign_jwt(&claims), &jwks(), &expect).unwrap();
    assert_eq!(ok.sub, "s");
    assert_eq!(ok.email.as_deref(), Some("u@example.com"));
    let with = |k: &str, v: Value| {
        let mut c = claims.clone();
        c[k] = v;
        validate(&sign_jwt(&c), &jwks(), &expect).unwrap_err()
    };
    assert!(with("iss", json!("https://evil.example")).contains("issuer"));
    assert!(with("aud", json!("oaiapp_other")).contains("audience"));
    assert!(with("exp", json!(now - 3600)).contains("expired"));
    assert!(with("nonce", json!("other")).contains("nonce"));
    // Tampered payload: signature no longer matches.
    let t = sign_jwt(&claims);
    let mut parts: Vec<&str> = t.split('.').collect();
    let forged = {
        use base64::Engine as _;
        let mut c = claims.clone();
        c["sub"] = json!("attacker");
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(c.to_string())
    };
    parts[1] = &forged;
    assert!(
        validate(&parts.join("."), &jwks(), &expect)
            .unwrap_err()
            .contains("signature")
    );
}

#[tokio::test]
async fn store_and_stream_forced() {
    let m = MockServer::start(vec![text_sse()]).await;
    let c = policy_client(&m.url());
    let mut req = text_request("chatgpt/gpt-test");
    req.extra.insert("store".into(), json!(true));
    req.extra.insert("stream".into(), json!(false));
    req.extra.insert(
        "input".into(),
        json!([{"role": "system", "content": "s"}, {"role": "user", "content": "u"}]),
    );
    let ev = collect(&c, req).await;
    assert_eq!(ev.last(), Some(&Event::Done(StopReason::EndTurn)));
    let b = m.requests()[0].json();
    assert_eq!(b["store"], false);
    assert_eq!(b["stream"], true);
    assert_eq!(b["instructions"], "Ты помощник.");
    assert_eq!(b["input"][0]["role"], "developer");
}
