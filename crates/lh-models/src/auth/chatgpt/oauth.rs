//! OAuth building blocks for Sign in with ChatGPT: host id, PKCE, discovery, authorization URL,
//! callback checks and the token endpoint (code exchange, refresh, revocation).
//!
//! Source: developers.openai.com/siwc/token-sharing-open-source (sign-in, profiles-and-sessions,
//! token-reference, errors-and-recovery), fetched 2026-12-01.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use ring::rand::{SecureRandom, SystemRandom};
use serde::Deserialize;
use serde_json::Value;

/// Production authorization server (also the expected ID-token issuer).
pub const DEFAULT_AUTH_BASE: &str = "https://auth.openai.com";
/// Resource indicator sent on authorization, code exchange and refresh.
pub const RESOURCE: &str = "https://api.openai.com/v1";
/// Identity scopes plus ChatGPT plan usage scopes.
pub const SCOPES: &str =
    "openid profile email offline_access resource.invoke chatgpt.tokens.use.direct";
/// The scope that authorizes ChatGPT plan usage.
pub const PLAN_SCOPE: &str = "chatgpt.tokens.use.direct";
/// Entry point for first-time dynamic registration; never saved as an issued client id.
pub const REGISTRATION_CLIENT_ID: &str = "dynamic_agent_client";
/// `agent_name_hint`: the app's actual name, used consistently.
pub const AGENT_NAME: &str = "Little Helper";
pub const CALLBACK_PATH: &str = "/auth/callback";
/// Port of the first registration's callback in OpenAI's example; any free port works.
pub const DEFAULT_CALLBACK_PORT: u16 = 1455;
/// ChatGPT Settings → Usage ("Manage usage").
pub const MANAGE_USAGE_URL: &str = "https://chatgpt.com/settings/usage";

/// `n` random bytes, base64url without padding.
pub fn random_token(n: usize) -> String {
    let mut buf = vec![0u8; n];
    SystemRandom::new()
        .fill(&mut buf)
        .expect("system random source");
    B64.encode(buf)
}

/// A random UUIDv4 in hyphenated lowercase form.
pub fn uuid_v4() -> String {
    let mut b = [0u8; 16];
    SystemRandom::new()
        .fill(&mut b)
        .expect("system random source");
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let h: String = b.iter().map(|x| format!("{x:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &h[0..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..32]
    )
}

/// PKCE verifier and its S256 challenge.
#[derive(Clone)]
pub struct Pkce {
    pub verifier: String,
    pub challenge: String,
}

impl Pkce {
    pub fn new() -> Pkce {
        // 32 random bytes → 43 base64url chars (RFC 7636 allows 43..128).
        let verifier = random_token(32);
        let challenge = Pkce::challenge_for(&verifier);
        Pkce {
            verifier,
            challenge,
        }
    }

    pub fn challenge_for(verifier: &str) -> String {
        B64.encode(ring::digest::digest(
            &ring::digest::SHA256,
            verifier.as_bytes(),
        ))
    }
}

impl Default for Pkce {
    fn default() -> Self {
        Pkce::new()
    }
}

/// File name of the host id inside the data directory.
pub const HOST_ID_FILE: &str = "host_id";

/// This host's `ext_agent_host_id` (`urn:uuid:<v4>`), created once and reused.
pub fn host_id(data_dir: &Path) -> std::io::Result<String> {
    let file = data_dir.join(HOST_ID_FILE);
    match std::fs::read_to_string(&file) {
        Ok(s) if s.trim().starts_with("urn:uuid:") => return Ok(s.trim().to_string()),
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    let id = format!("urn:uuid:{}", uuid_v4());
    super::store::write_atomic(&file, id.as_bytes())?;
    Ok(id)
}

/// Endpoints from OpenID discovery.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Endpoints {
    pub issuer: String,
    pub authorization_endpoint: String,
    pub token_endpoint: String,
    pub jwks_uri: String,
    #[serde(default)]
    pub revocation_endpoint: Option<String>,
}

impl Endpoints {
    /// Documented URLs, used when discovery fails (paths as published on 2026-12-01).
    pub fn fallback(base: &str) -> Endpoints {
        let b = base.trim_end_matches('/');
        Endpoints {
            issuer: b.to_string(),
            authorization_endpoint: format!("{b}/api/accounts/authorize"),
            token_endpoint: format!("{b}/api/accounts/oauth/token"),
            jwks_uri: format!("{b}/.well-known/jwks.json"),
            revocation_endpoint: Some(format!("{b}/api/accounts/oauth/revoke")),
        }
    }
}

/// `GET {base}/.well-known/openid-configuration`, falling back to the documented URLs.
pub async fn discover(http: &reqwest::Client, base: &str) -> Endpoints {
    let url = format!(
        "{}/.well-known/openid-configuration",
        base.trim_end_matches('/')
    );
    let fetched = async {
        let r = http
            .get(&url)
            .timeout(Duration::from_secs(15))
            .send()
            .await
            .ok()?;
        if !r.status().is_success() {
            return None;
        }
        r.json::<Endpoints>().await.ok()
    }
    .await;
    fetched.unwrap_or_else(|| Endpoints::fallback(base))
}

/// Percent-encode a query value (RFC 3986 unreserved characters stay as they are; space → %20).
pub fn encode(v: &str) -> String {
    let mut out = String::with_capacity(v.len());
    for b in v.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Which kind of authorization request to send.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuthorizeKind {
    /// First registration of a ChatGPT account: `client_id=dynamic_agent_client`.
    Register,
    /// Sign-in to an existing registration with its issued client id.
    Reauthorize {
        client_id: String,
        /// Retained ID token of the account (omitted after sign-out).
        id_token_hint: Option<String>,
        /// Saved email of the account.
        login_hint: Option<String>,
        /// Ask for consent again (plan usage was not granted earlier).
        consent: bool,
    },
}

impl AuthorizeKind {
    /// The client id used for the code exchange, when already known.
    pub fn client_id(&self) -> Option<&str> {
        match self {
            AuthorizeKind::Register => None,
            AuthorizeKind::Reauthorize { client_id, .. } => Some(client_id),
        }
    }
}

/// Inputs of one authorization request.
#[derive(Debug, Clone)]
pub struct AuthorizeParams<'a> {
    pub endpoint: &'a str,
    pub host_id: &'a str,
    pub redirect_uri: &'a str,
    pub state: &'a str,
    pub nonce: &'a str,
    pub code_challenge: &'a str,
    pub kind: &'a AuthorizeKind,
}

/// The authorization URL. With `include_id_token_hint = false` the hint is left out, so the URL
/// can be shown to the user or logged (the hint is an ID token and must not appear in logs).
pub fn authorize_url(p: &AuthorizeParams<'_>, include_id_token_hint: bool) -> String {
    let mut q: Vec<(&str, &str)> = vec![("response_type", "code")];
    match p.kind {
        AuthorizeKind::Register => {
            q.push(("client_id", REGISTRATION_CLIENT_ID));
            q.push(("agent_name_hint", AGENT_NAME));
        }
        AuthorizeKind::Reauthorize {
            client_id,
            id_token_hint,
            login_hint,
            consent,
        } => {
            q.push(("client_id", client_id));
            if include_id_token_hint && let Some(h) = id_token_hint {
                q.push(("id_token_hint", h));
            }
            if let Some(h) = login_hint {
                q.push(("login_hint", h));
            }
            if *consent {
                q.push(("prompt", "consent"));
            }
        }
    }
    q.extend([
        ("ext_agent_host_id", p.host_id),
        ("redirect_uri", p.redirect_uri),
        ("scope", SCOPES),
        ("resource", RESOURCE),
        ("state", p.state),
        ("nonce", p.nonce),
        ("code_challenge_method", "S256"),
        ("code_challenge", p.code_challenge),
    ]);
    let query: Vec<String> = q
        .iter()
        .map(|(k, v)| format!("{k}={}", encode(v)))
        .collect();
    let sep = if p.endpoint.contains('?') { '&' } else { '?' };
    format!("{}{sep}{}", p.endpoint, query.join("&"))
}

/// Query parameters of a URL or of a bare query string.
pub fn query_params(url_or_query: &str) -> BTreeMap<String, String> {
    let q = match url_or_query.split_once('?') {
        Some((_, q)) => q,
        None => url_or_query,
    };
    url::form_urlencoded::parse(q.as_bytes())
        .into_owned()
        .collect()
}

/// Why a callback was not accepted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CallbackError {
    /// `state` missing or different from the pending attempt (or another binding check failed).
    Rejected(String),
    /// `error=access_denied`: the user did not authorize ChatGPT plan use.
    Declined,
    /// Another OAuth error from the authorization server.
    OAuth(String),
    /// Required values missing (no code, or no issued client id on registration).
    Incomplete(String),
}

/// A validated callback: the code and the client id to use for the exchange.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallbackResult {
    pub code: String,
    pub client_id: String,
}

/// Check a callback against the pending attempt (`state`, OAuth error, issued client id rules).
pub fn check_callback(
    q: &BTreeMap<String, String>,
    state: &str,
    kind: &AuthorizeKind,
) -> Result<CallbackResult, CallbackError> {
    if q.get("state").map(String::as_str) != Some(state) {
        return Err(CallbackError::Rejected(
            "the callback's state does not match this sign-in attempt".into(),
        ));
    }
    if let Some(err) = q.get("error") {
        return Err(if err == "access_denied" {
            CallbackError::Declined
        } else {
            let d = q.get("error_description").cloned().unwrap_or_default();
            CallbackError::OAuth(format!("{err} {d}").trim().to_string())
        });
    }
    let code = q
        .get("code")
        .filter(|c| !c.is_empty())
        .ok_or_else(|| CallbackError::Incomplete("the callback has no authorization code".into()))?
        .clone();
    let returned = q.get("client_id").filter(|c| !c.is_empty());
    let client_id = match kind {
        AuthorizeKind::Register => match returned {
            Some(c) if c != REGISTRATION_CLIENT_ID => c.clone(),
            _ => {
                return Err(CallbackError::Incomplete(
                    "registration is incomplete: the callback has no issued client id".into(),
                ));
            }
        },
        AuthorizeKind::Reauthorize { client_id, .. } => match returned {
            Some(c) if c != client_id => {
                return Err(CallbackError::Rejected(
                    "the callback carries a different client id than the selected account".into(),
                ));
            }
            _ => client_id.clone(),
        },
    };
    Ok(CallbackResult { code, client_id })
}

/// Token endpoint response (code exchange and refresh).
#[derive(Debug, Clone, Default, Deserialize)]
pub struct TokenResponse {
    pub access_token: String,
    #[serde(default)]
    pub refresh_token: Option<String>,
    #[serde(default)]
    pub id_token: Option<String>,
    #[serde(default)]
    pub token_type: Option<String>,
    #[serde(default)]
    pub expires_in: Option<u64>,
    #[serde(default)]
    pub scope: Option<String>,
}

/// Failure of a token-endpoint or revocation call. Messages never contain tokens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OAuthFailure {
    /// Connection or timeout failure: nothing was decided by the server.
    Network(String),
    /// HTTP 5xx.
    Server(u16, String),
    /// HTTP 4xx with an OAuth error code (`invalid_grant`, `refresh_token_reused`, …).
    Rejected { status: u16, code: String },
}

impl std::fmt::Display for OAuthFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            OAuthFailure::Network(m) => write!(f, "network error: {m}"),
            OAuthFailure::Server(s, m) => write!(f, "server error HTTP {s}: {m}"),
            OAuthFailure::Rejected { status, code } => write!(f, "HTTP {status} ({code})"),
        }
    }
}

/// Refresh error codes that mean the refresh token is unusable (errors-and-recovery).
pub const UNUSABLE_REFRESH_CODES: [&str; 6] = [
    "invalid_grant",
    "invalid_refresh_token",
    "token_expired",
    "refresh_token_expired",
    "refresh_token_invalidated",
    "refresh_token_reused",
];

/// OAuth error code from a body: `{"error": "code"}` or `{"error": {"code": "…"}}`.
fn oauth_error_code(body: &str) -> String {
    let Ok(v) = serde_json::from_str::<Value>(body) else {
        return String::new();
    };
    match &v["error"] {
        Value::String(s) => s.clone(),
        Value::Object(o) => o
            .get("code")
            .or_else(|| o.get("type"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string(),
        _ => String::new(),
    }
}

fn form(pairs: &[(&str, &str)]) -> String {
    let mut s = url::form_urlencoded::Serializer::new(String::new());
    for (k, v) in pairs {
        s.append_pair(k, v);
    }
    s.finish()
}

fn net_message(e: &reqwest::Error) -> String {
    // reqwest error text has the URL (no tokens: tokens only travel in form bodies).
    let mut msg = e.to_string();
    let mut src = std::error::Error::source(e);
    while let Some(s) = src {
        msg.push_str(": ");
        msg.push_str(&s.to_string());
        src = s.source();
    }
    msg
}

async fn post_form(
    http: &reqwest::Client,
    url: &str,
    pairs: &[(&str, &str)],
) -> Result<(u16, String), OAuthFailure> {
    let resp = http
        .post(url)
        .header("content-type", "application/x-www-form-urlencoded")
        .header("accept", "application/json")
        .timeout(Duration::from_secs(30))
        .body(form(pairs))
        .send()
        .await
        .map_err(|e| OAuthFailure::Network(net_message(&e)))?;
    let status = resp.status().as_u16();
    let body = resp
        .text()
        .await
        .map_err(|e| OAuthFailure::Network(net_message(&e)))?;
    Ok((status, body))
}

async fn token_call(
    http: &reqwest::Client,
    url: &str,
    pairs: &[(&str, &str)],
) -> Result<TokenResponse, OAuthFailure> {
    let (status, body) = post_form(http, url, pairs).await?;
    match status {
        200..=299 => serde_json::from_str(&body).map_err(|e| {
            OAuthFailure::Server(status, format!("token response is not valid JSON: {e}"))
        }),
        500..=599 => Err(OAuthFailure::Server(status, oauth_error_code(&body))),
        _ => Err(OAuthFailure::Rejected {
            status,
            code: oauth_error_code(&body),
        }),
    }
}

/// Exchange an authorization code (public client: no secret).
pub async fn exchange_code(
    http: &reqwest::Client,
    token_endpoint: &str,
    client_id: &str,
    code: &str,
    verifier: &str,
    redirect_uri: &str,
) -> Result<TokenResponse, OAuthFailure> {
    token_call(
        http,
        token_endpoint,
        &[
            ("grant_type", "authorization_code"),
            ("client_id", client_id),
            ("code", code),
            ("code_verifier", verifier),
            ("redirect_uri", redirect_uri),
            ("resource", RESOURCE),
        ],
    )
    .await
}

/// Refresh with the rotating refresh token; `scope` is omitted to keep the grant.
pub async fn refresh(
    http: &reqwest::Client,
    token_endpoint: &str,
    client_id: &str,
    refresh_token: &str,
) -> Result<TokenResponse, OAuthFailure> {
    token_call(
        http,
        token_endpoint,
        &[
            ("grant_type", "refresh_token"),
            ("client_id", client_id),
            ("refresh_token", refresh_token),
            ("resource", RESOURCE),
        ],
    )
    .await
}

/// Revoke the renewable session. HTTP 200 (empty) is success, also for an already-invalid token.
pub async fn revoke(
    http: &reqwest::Client,
    endpoint: &str,
    client_id: &str,
    refresh_token: &str,
) -> Result<(), OAuthFailure> {
    let (status, body) = post_form(
        http,
        endpoint,
        &[
            ("token", refresh_token),
            ("token_type_hint", "refresh_token"),
            ("client_id", client_id),
        ],
    )
    .await?;
    match status {
        200..=299 => Ok(()),
        500..=599 => Err(OAuthFailure::Server(status, oauth_error_code(&body))),
        _ => Err(OAuthFailure::Rejected {
            status,
            code: oauth_error_code(&body),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkce_s256_challenge() {
        // Expected value computed independently:
        // printf %s <verifier> | openssl dgst -sha256 -binary | base64 | tr '+/' '-_' | tr -d =
        assert_eq!(
            Pkce::challenge_for("dBjftJeZ4CK1-gWw1n5x9H1eAxfx7pSSGgP1EZasn3Q"),
            "kxDFjMy0vEM0CsDfqIFq32S77ZSMGgD6H-sVM8JR1t8"
        );
        let p = Pkce::new();
        assert_eq!(p.verifier.len(), 43);
        assert_ne!(p.verifier, Pkce::new().verifier);
    }

    #[test]
    fn uuid_v4_format() {
        let u = uuid_v4();
        assert_eq!(u.len(), 36);
        assert_eq!(&u[14..15], "4");
        assert!(matches!(&u[19..20], "8" | "9" | "a" | "b"), "{u}");
    }

    #[test]
    fn encode_values() {
        assert_eq!(encode("Little Helper"), "Little%20Helper");
        assert_eq!(
            encode("http://127.0.0.1:1/auth/callback"),
            "http%3A%2F%2F127.0.0.1%3A1%2Fauth%2Fcallback"
        );
    }

    #[test]
    fn callback_rules() {
        let q = |s: &str| query_params(s);
        let reg = AuthorizeKind::Register;
        assert_eq!(
            check_callback(&q("state=a&error=access_denied"), "a", &reg),
            Err(CallbackError::Declined)
        );
        assert!(matches!(
            check_callback(&q("state=b&error=access_denied"), "a", &reg),
            Err(CallbackError::Rejected(_))
        ));
        assert!(matches!(
            check_callback(
                &q("state=a&code=c&client_id=dynamic_agent_client"),
                "a",
                &reg
            ),
            Err(CallbackError::Incomplete(_))
        ));
        let re = AuthorizeKind::Reauthorize {
            client_id: "oaiapp_x".into(),
            id_token_hint: None,
            login_hint: None,
            consent: false,
        };
        assert_eq!(
            check_callback(&q("state=a&code=c"), "a", &re)
                .unwrap()
                .client_id,
            "oaiapp_x"
        );
        assert!(matches!(
            check_callback(&q("state=a&code=c&client_id=oaiapp_y"), "a", &re),
            Err(CallbackError::Rejected(_))
        ));
    }

    #[test]
    fn oauth_error_bodies() {
        assert_eq!(
            oauth_error_code(r#"{"error":"refresh_token_reused"}"#),
            "refresh_token_reused"
        );
        assert_eq!(
            oauth_error_code(r#"{"error":{"code":"invalid_grant","message":"x"}}"#),
            "invalid_grant"
        );
        assert_eq!(oauth_error_code("<html>"), "");
    }
}
