//! Mock of the Sign in with ChatGPT authorization server (feature `mock`, tests only).
//!
//! Serves OpenID discovery, JWKS (test RSA key), the token endpoint (authorization code with
//! PKCE check, rotating refresh tokens) and revocation. [`MockOAuth::authorize`] plays the
//! user's browser: it reads an authorization URL, "consents" and returns the callback URL.
//! [`browser_get`] then delivers that callback to the app's loopback listener.

use std::collections::{BTreeMap, VecDeque};
use std::io::{Read as _, Write as _};
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use axum::body::{Body, Bytes};
use axum::http::{Method, Uri};
use axum::response::Response;
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use ring::rand::SystemRandom;
use ring::signature::{RSA_PKCS1_SHA256, RsaKeyPair, RsaPublicKeyComponents};
use serde_json::{Value, json};

use crate::auth::chatgpt::oauth::{Pkce, REGISTRATION_CLIENT_ID, RESOURCE, SCOPES, query_params};

/// Test-only RSA key (PKCS#8 DER), generated for this mock. Not a secret.
const TEST_KEY: &[u8] = include_bytes!("test-rsa-key.pk8");
pub const TEST_KID: &str = "test-key-1";

/// One authorization the mock "user" granted.
#[derive(Debug, Clone)]
struct Grant {
    client_id: String,
    nonce: String,
    redirect_uri: String,
    challenge: String,
    scope: String,
}

/// A request to the mock (form bodies are kept for assertions).
#[derive(Debug, Clone)]
pub struct OAuthRequest {
    pub method: String,
    pub path: String,
    pub form: BTreeMap<String, String>,
}

struct State {
    issuer: String,
    subject: String,
    email: String,
    /// Scope granted on the next consent.
    grant_scope: String,
    access_ttl: u64,
    wrong_nonce: bool,
    next: u32,
    codes: BTreeMap<String, Grant>,
    /// Live refresh tokens → (client id, scope, subject, email).
    refresh: BTreeMap<String, (String, String, String, String)>,
    used_refresh: Vec<String>,
    token_replies: VecDeque<(u16, String)>,
    revoke_status: u16,
    endpoint_overrides: BTreeMap<String, String>,
    requests: Vec<OAuthRequest>,
}

pub struct MockOAuth {
    pub addr: SocketAddr,
    state: Arc<Mutex<State>>,
}

fn now() -> u64 {
    crate::auth::chatgpt::now_s()
}

fn key_pair() -> RsaKeyPair {
    RsaKeyPair::from_pkcs8(TEST_KEY).expect("test RSA key")
}

/// JWKS with the test key's public part.
pub fn jwks() -> Value {
    let kp = key_pair();
    let c: RsaPublicKeyComponents<Vec<u8>> = kp.public().into();
    json!({"keys": [{"kty": "RSA", "alg": "RS256", "use": "sig", "kid": TEST_KID,
                      "n": B64.encode(&c.n), "e": B64.encode(&c.e)}]})
}

/// Sign `claims` as an RS256 JWT with the test key.
pub fn sign_jwt(claims: &Value) -> String {
    let header = json!({"alg": "RS256", "typ": "JWT", "kid": TEST_KID});
    let input = format!(
        "{}.{}",
        B64.encode(header.to_string()),
        B64.encode(claims.to_string())
    );
    let kp = key_pair();
    let mut sig = vec![0u8; kp.public().modulus_len()];
    kp.sign(
        &RSA_PKCS1_SHA256,
        &SystemRandom::new(),
        input.as_bytes(),
        &mut sig,
    )
    .expect("sign");
    format!("{input}.{}", B64.encode(sig))
}

impl MockOAuth {
    /// Start on a free loopback port; the issuer is the server's own base URL.
    pub async fn start() -> MockOAuth {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind mock oauth");
        let addr = listener.local_addr().expect("addr");
        let state = Arc::new(Mutex::new(State {
            issuer: format!("http://{addr}"),
            subject: "user-sub-1".into(),
            email: "user@example.com".into(),
            grant_scope:
                "chatgpt.tokens.use.direct email offline_access openid profile resource.invoke"
                    .into(),
            access_ttl: 3600,
            wrong_nonce: false,
            next: 0,
            codes: BTreeMap::new(),
            refresh: BTreeMap::new(),
            used_refresh: Vec::new(),
            token_replies: VecDeque::new(),
            revoke_status: 200,
            endpoint_overrides: BTreeMap::new(),
            requests: Vec::new(),
        }));
        let s = state.clone();
        let app = axum::Router::new().fallback(move |method: Method, uri: Uri, body: Bytes| {
            let s = s.clone();
            async move { handle(&s, method, uri, body) }
        });
        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        MockOAuth { addr, state }
    }

    pub fn url(&self) -> String {
        format!("http://{}", self.addr)
    }

    fn with<T>(&self, f: impl FnOnce(&mut State) -> T) -> T {
        f(&mut self.state.lock().expect("mock oauth state"))
    }

    /// The identity that signs in next.
    pub fn set_user(&self, subject: &str, email: &str) {
        self.with(|s| {
            s.subject = subject.into();
            s.email = email.into();
        });
    }

    /// Scope granted on the next consent (e.g. without `chatgpt.tokens.use.direct`).
    pub fn set_grant_scope(&self, scope: &str) {
        self.with(|s| s.grant_scope = scope.into());
    }

    /// `expires_in` of issued access tokens.
    pub fn set_access_ttl(&self, secs: u64) {
        self.with(|s| s.access_ttl = secs);
    }

    /// Sign the next ID tokens with a nonce that does not match the request.
    pub fn set_wrong_nonce(&self, on: bool) {
        self.with(|s| s.wrong_nonce = on);
    }

    /// Answer the next token-endpoint call with this status and body.
    pub fn push_token_reply(&self, status: u16, body: &str) {
        self.with(|s| s.token_replies.push_back((status, body.into())));
    }

    pub fn set_revoke_status(&self, status: u16) {
        self.with(|s| s.revoke_status = status);
    }

    /// Publish another URL for a discovery field (e.g. an unreachable `token_endpoint`).
    pub fn override_endpoint(&self, field: &str, url: &str) {
        self.with(|s| s.endpoint_overrides.insert(field.into(), url.into()));
    }

    pub fn requests(&self) -> Vec<OAuthRequest> {
        self.with(|s| s.requests.clone())
    }

    /// Live (unused, unrevoked) refresh tokens.
    pub fn live_refresh_tokens(&self) -> usize {
        self.with(|s| s.refresh.len())
    }

    /// Play the user approving `auth_url`: returns the callback URL with `code`, `state`,
    /// `scope` and, for a new registration, the issued `client_id`.
    pub fn authorize(&self, auth_url: &str) -> String {
        let q = query_params(auth_url);
        let get = |k: &str| q.get(k).cloned().unwrap_or_default();
        self.with(|s| {
            s.next += 1;
            let registering = get("client_id") == REGISTRATION_CLIENT_ID;
            let client_id = if registering {
                format!("oaiapp_test{}", s.next)
            } else {
                get("client_id")
            };
            let code = format!("code-{}", s.next);
            s.codes.insert(
                code.clone(),
                Grant {
                    client_id: client_id.clone(),
                    nonce: get("nonce"),
                    redirect_uri: get("redirect_uri"),
                    challenge: get("code_challenge"),
                    scope: s.grant_scope.clone(),
                },
            );
            let mut cb = format!(
                "{}?code={code}&scope={}&state={}",
                get("redirect_uri"),
                crate::auth::chatgpt::oauth::encode(&s.grant_scope),
                crate::auth::chatgpt::oauth::encode(&get("state"))
            );
            if registering {
                cb.push_str(&format!("&client_id={client_id}"));
            }
            cb
        })
    }

    /// Play the user declining consent.
    pub fn decline(&self, auth_url: &str) -> String {
        let q = query_params(auth_url);
        format!(
            "{}?error=access_denied&state={}",
            q["redirect_uri"],
            crate::auth::chatgpt::oauth::encode(&q["state"])
        )
    }
}

fn json_reply(status: u16, body: String) -> Response {
    Response::builder()
        .status(status)
        .header("content-type", "application/json")
        .body(Body::from(body))
        .expect("response")
}

fn oauth_error(code: &str) -> Response {
    json_reply(400, json!({"error": code}).to_string())
}

fn handle(state: &Mutex<State>, method: Method, uri: Uri, body: Bytes) -> Response {
    let mut s = state.lock().expect("mock oauth state");
    let form: BTreeMap<String, String> = url::form_urlencoded::parse(&body).into_owned().collect();
    s.requests.push(OAuthRequest {
        method: method.to_string(),
        path: uri.path().to_string(),
        form: form.clone(),
    });
    let f = |k: &str| form.get(k).cloned().unwrap_or_default();
    match (method.as_str(), uri.path()) {
        ("GET", "/.well-known/openid-configuration") => {
            let b = s.issuer.clone();
            let mut d = json!({
                "issuer": b,
                "authorization_endpoint": format!("{b}/api/accounts/authorize"),
                "token_endpoint": format!("{b}/api/accounts/oauth/token"),
                "revocation_endpoint": format!("{b}/api/accounts/oauth/revoke"),
                "jwks_uri": format!("{b}/.well-known/jwks.json"),
                "id_token_signing_alg_values_supported": ["RS256"],
                "code_challenge_methods_supported": ["S256"],
            });
            for (k, v) in &s.endpoint_overrides {
                d[k] = json!(v);
            }
            json_reply(200, d.to_string())
        }
        ("GET", "/.well-known/jwks.json") => json_reply(200, jwks().to_string()),
        ("POST", "/api/accounts/oauth/revoke") => {
            let rt = f("token");
            s.refresh.remove(&rt);
            let status = s.revoke_status;
            json_reply(status, String::new())
        }
        ("POST", "/api/accounts/oauth/token") => {
            if let Some((status, body)) = s.token_replies.pop_front() {
                return json_reply(status, body);
            }
            if f("resource") != RESOURCE {
                return oauth_error("invalid_target");
            }
            let (client_id, scope, sub, email, nonce) = match f("grant_type").as_str() {
                "authorization_code" => {
                    let Some(g) = s.codes.remove(&f("code")) else {
                        return oauth_error("invalid_grant");
                    };
                    if g.client_id != f("client_id")
                        || g.redirect_uri != f("redirect_uri")
                        || Pkce::challenge_for(&f("code_verifier")) != g.challenge
                    {
                        return oauth_error("invalid_grant");
                    }
                    let nonce = if s.wrong_nonce {
                        "not-the-nonce".to_string()
                    } else {
                        g.nonce
                    };
                    (
                        g.client_id,
                        g.scope,
                        s.subject.clone(),
                        s.email.clone(),
                        Some(nonce),
                    )
                }
                "refresh_token" => {
                    let rt = f("refresh_token");
                    if s.used_refresh.contains(&rt) {
                        return oauth_error("refresh_token_reused");
                    }
                    let Some((client_id, scope, sub, email)) = s.refresh.remove(&rt) else {
                        return oauth_error("invalid_grant");
                    };
                    if client_id != f("client_id") {
                        return oauth_error("invalid_client");
                    }
                    s.used_refresh.push(rt);
                    (client_id, scope, sub, email, None)
                }
                _ => return oauth_error("unsupported_grant_type"),
            };
            s.next += 1;
            let n = s.next;
            let access = format!("at-test-{n}");
            let refresh = format!("rt-test-{n}");
            s.refresh.insert(
                refresh.clone(),
                (client_id.clone(), scope.clone(), sub.clone(), email.clone()),
            );
            let mut resp = json!({
                "access_token": access,
                "refresh_token": refresh,
                "token_type": "Bearer",
                "expires_in": s.access_ttl,
                "scope": scope,
            });
            if let Some(nonce) = nonce {
                let t = now();
                resp["id_token"] = json!(sign_jwt(&json!({
                    "iss": s.issuer, "aud": client_id, "sub": sub, "email": email,
                    "nonce": nonce, "iat": t, "exp": t + 3600,
                })));
            }
            json_reply(200, resp.to_string())
        }
        _ => json_reply(404, json!({"error": "not_found"}).to_string()),
    }
}

/// Blocking `GET` of a loopback URL, as a browser following the redirect would do.
/// Returns (status, body).
pub fn browser_get(url: &str) -> (u16, String) {
    let rest = url.strip_prefix("http://").expect("http URL");
    let (host, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
    let mut s = std::net::TcpStream::connect(host).expect("connect to callback");
    write!(
        s,
        "GET {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n"
    )
    .expect("write");
    let mut out = String::new();
    let _ = s.read_to_string(&mut out);
    let status = out
        .split_whitespace()
        .nth(1)
        .and_then(|c| c.parse().ok())
        .unwrap_or(0);
    let body = out.split_once("\r\n\r\n").map(|x| x.1).unwrap_or("");
    (status, body.to_string())
}

/// The requested scope string, for assertions.
pub fn requested_scopes() -> &'static str {
    SCOPES
}
