//! Sign in with ChatGPT for open-source local apps (spec: chatgpt-signin).
//!
//! OAuth 2.0 authorization code + PKCE with dynamic client registration against
//! `auth.openai.com`; tokens in the OS secret store; serialized refresh of the rotating refresh
//! token; sign-out with revocation. [`ChatgptAuth`] is the [`TokenSource`] of the `chatgpt`
//! provider (key source `oauth:chatgpt`).

pub mod jwt;
pub mod listener;
pub mod oauth;
pub mod store;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use futures::future::BoxFuture;
use lh_platform::paths::Paths;
use lh_platform::secrets::SecretStore;
use serde_json::Value;

use crate::client::{KeyStatus, TokenSource};
use crate::{ErrorKind, ModelError, Secret};
use oauth::{AuthorizeKind, AuthorizeParams, CallbackError, Endpoints, OAuthFailure};
pub use store::{Account, Accounts, Record};

/// Name of this token source in key sources (`oauth:chatgpt`) and of the provider preset.
pub const NAME: &str = "chatgpt";
/// Overrides the authorization server base URL (tests, preview environments).
pub const AUTH_BASE_ENV: &str = "LH_CHATGPT_AUTH_BASE";
/// Overrides the first-choice callback port (`0` = any free port).
pub const CALLBACK_PORT_ENV: &str = "LH_CHATGPT_CALLBACK_PORT";
/// Access tokens expiring within this margin are refreshed before a request.
pub const REFRESH_MARGIN: Duration = Duration::from_secs(5 * 60);
/// How long `lh login chatgpt` waits for the browser.
pub const LOGIN_TIMEOUT: Duration = Duration::from_secs(5 * 60);

const RELOGIN: &str = "run `lh login chatgpt`";

pub fn now_s() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Explicit inputs of [`ChatgptAuth`].
#[derive(Debug, Clone)]
pub struct Config {
    pub auth_base: String,
    pub config_dir: PathBuf,
    pub data_dir: PathBuf,
    pub callback_port: u16,
    pub login_timeout: Duration,
    /// Revocation retries after the first attempt (network errors and 5xx).
    pub revoke_retries: u32,
    pub revoke_base_delay: Duration,
}

impl Config {
    pub fn new(paths: &Paths) -> Config {
        Config {
            auth_base: oauth::DEFAULT_AUTH_BASE.to_string(),
            config_dir: paths.config.clone(),
            data_dir: paths.data.clone(),
            callback_port: oauth::DEFAULT_CALLBACK_PORT,
            login_timeout: LOGIN_TIMEOUT,
            revoke_retries: 3,
            revoke_base_delay: Duration::from_millis(400),
        }
    }

    /// [`Config::new`] plus the `LH_CHATGPT_*` overrides from the process environment.
    pub fn from_env(paths: &Paths) -> Config {
        let mut c = Config::new(paths);
        if let Ok(b) = std::env::var(AUTH_BASE_ENV)
            && !b.is_empty()
        {
            c.auth_base = b;
        }
        if let Some(p) = std::env::var(CALLBACK_PORT_ENV)
            .ok()
            .and_then(|p| p.parse().ok())
        {
            c.callback_port = p;
        }
        c
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LoginError {
    #[error(
        "ChatGPT plan use was not authorized (consent was declined in the browser); run `lh login chatgpt` again to allow it"
    )]
    Declined,
    #[error("sign-in attempt rejected: {0}")]
    Rejected(String),
    #[error("{0}; nothing was stored")]
    Incomplete(String),
    #[error("authorization server error: {0}")]
    OAuth(String),
    #[error("ID token validation failed: {0}; nothing was stored")]
    InvalidToken(String),
    #[error(
        "the ChatGPT account signed in in the browser is not the selected account `{0}`; nothing was changed (use `lh login chatgpt --new-account` to add it)"
    )]
    SubjectMismatch(String),
    #[error("no browser callback within {0} s")]
    Timeout(u64),
    #[error("code exchange failed: {0}")]
    Exchange(String),
    #[error("{0}")]
    Other(String),
}

/// What `lh login chatgpt` asked for.
#[derive(Debug, Clone, Default)]
pub struct LoginOptions {
    /// Register another ChatGPT account (`client_id=dynamic_agent_client`).
    pub new_account: bool,
    /// Sign in to this saved account (label or client id) instead of the active one.
    pub account: Option<String>,
}

/// The authorization URL of one attempt.
#[derive(Debug, Clone)]
pub struct AuthUrl {
    /// Full URL for the browser (may contain `id_token_hint`; never print or log it).
    pub url: String,
    /// The same request without `id_token_hint`: safe to print for manual opening.
    pub display: String,
    pub redirect_uri: String,
}

#[derive(Debug, Clone)]
pub struct LoginOutcome {
    pub account: Account,
    /// Print the one-time "You're using your ChatGPT plan" confirmation.
    pub show_plan_notice: bool,
}

#[derive(Debug, Clone)]
pub struct LogoutOutcome {
    pub account: Account,
    /// Remote revocation confirmed by HTTP 200.
    pub revoked: bool,
    /// Why revocation was not confirmed.
    pub detail: Option<String>,
}

/// ChatGPT sign-in state of this host: registrations, credentials, refresh, sign-out.
pub struct ChatgptAuth {
    cfg: Config,
    secrets: Arc<dyn SecretStore>,
    http: reqwest::Client,
    /// Serializes refreshes in this process; a file lock serializes across processes.
    refresh_lock: tokio::sync::Mutex<()>,
}

fn auth_err(msg: impl Into<String>) -> ModelError {
    ModelError::new(ErrorKind::Auth, msg)
}

impl ChatgptAuth {
    pub fn new(cfg: Config, secrets: Arc<dyn SecretStore>) -> ChatgptAuth {
        crate::init_tls();
        let http = reqwest::Client::builder()
            .connect_timeout(crate::client::CONNECT_TIMEOUT)
            .build()
            .expect("http client");
        ChatgptAuth {
            cfg,
            secrets,
            http,
            refresh_lock: tokio::sync::Mutex::new(()),
        }
    }

    pub fn config(&self) -> &Config {
        &self.cfg
    }

    pub fn accounts(&self) -> Result<Accounts, String> {
        Accounts::load(&self.cfg.config_dir)
    }

    /// Run one sign-in attempt. `on_url` receives the authorization URL after the callback
    /// listener is up (open the browser and/or print [`AuthUrl::display`]).
    pub async fn login(
        &self,
        opts: &LoginOptions,
        on_url: impl FnOnce(&AuthUrl),
    ) -> Result<LoginOutcome, LoginError> {
        let other = |e: String| LoginError::Other(e);
        let accounts = self.accounts().map_err(other)?;
        let host_id = oauth::host_id(&self.cfg.data_dir)
            .map_err(|e| other(format!("cannot persist host id: {e}")))?;
        let selected = if opts.new_account {
            None
        } else {
            match &opts.account {
                Some(k) => Some(accounts.find(k).cloned().ok_or_else(|| {
                    other(format!(
                        "no ChatGPT account `{k}` (see `lh accounts`); use --new-account to add one"
                    ))
                })?),
                None => accounts.active().cloned(),
            }
        };
        let kind = match &selected {
            None => AuthorizeKind::Register,
            Some(a) => {
                let rec = Record::load(self.secrets.as_ref(), &a.client_id).map_err(other)?;
                AuthorizeKind::Reauthorize {
                    client_id: a.client_id.clone(),
                    id_token_hint: rec.and_then(|r| r.id_token),
                    login_hint: a.email.clone(),
                    consent: !a.plan_usage,
                }
            }
        };
        let endpoints = oauth::discover(&self.http, &self.cfg.auth_base).await;
        let l = listener::bind(self.cfg.callback_port)
            .await
            .map_err(|e| other(format!("cannot listen on 127.0.0.1: {e}")))?;
        let redirect_uri =
            listener::redirect_uri(&l).map_err(|e| other(format!("listener address: {e}")))?;
        let state = oauth::random_token(32);
        let nonce = oauth::random_token(32);
        let pkce = oauth::Pkce::new();
        let params = AuthorizeParams {
            endpoint: &endpoints.authorization_endpoint,
            host_id: &host_id,
            redirect_uri: &redirect_uri,
            state: &state,
            nonce: &nonce,
            code_challenge: &pkce.challenge,
            kind: &kind,
        };
        on_url(&AuthUrl {
            url: oauth::authorize_url(&params, true),
            display: oauth::authorize_url(&params, false),
            redirect_uri: redirect_uri.clone(),
        });
        let cb = tokio::time::timeout(self.cfg.login_timeout, listener::next_callback(&l))
            .await
            .map_err(|_| LoginError::Timeout(self.cfg.login_timeout.as_secs()))?
            .map_err(|e| other(format!("callback listener: {e}")))?;
        let query = cb.query.clone();
        let result = self
            .finish_login(
                &query,
                &state,
                &nonce,
                &pkce,
                &redirect_uri,
                &kind,
                selected.as_ref(),
                &endpoints,
                &host_id,
            )
            .await;
        match &result {
            Ok(o) if o.account.plan_usage => {
                cb.respond(
                    true,
                    "Signed in with ChatGPT. You can close this tab and return to the terminal.",
                )
                .await
            }
            Ok(_) => {
                cb.respond(
                    true,
                    "Signed in, but ChatGPT plan use was not authorized. Return to the terminal.",
                )
                .await
            }
            Err(LoginError::Rejected(_)) => {
                cb.respond(
                    false,
                    "This sign-in attempt was rejected. Return to the terminal and try again.",
                )
                .await
            }
            Err(LoginError::Declined) => {
                cb.respond(
                    false,
                    "ChatGPT plan use was not authorized. You can close this tab.",
                )
                .await
            }
            Err(_) => {
                cb.respond(false, "Sign-in failed. Return to the terminal for details.")
                    .await
            }
        }
        result
    }

    #[allow(clippy::too_many_arguments)]
    async fn finish_login(
        &self,
        query: &std::collections::BTreeMap<String, String>,
        state: &str,
        nonce: &str,
        pkce: &oauth::Pkce,
        redirect_uri: &str,
        kind: &AuthorizeKind,
        selected: Option<&Account>,
        endpoints: &Endpoints,
        host_id: &str,
    ) -> Result<LoginOutcome, LoginError> {
        let cb = oauth::check_callback(query, state, kind).map_err(|e| match e {
            CallbackError::Rejected(m) => LoginError::Rejected(m),
            CallbackError::Declined => LoginError::Declined,
            CallbackError::OAuth(m) => LoginError::OAuth(m),
            CallbackError::Incomplete(m) => LoginError::Incomplete(m),
        })?;
        let tokens = oauth::exchange_code(
            &self.http,
            &endpoints.token_endpoint,
            &cb.client_id,
            &cb.code,
            &pkce.verifier,
            redirect_uri,
        )
        .await
        .map_err(|e| match e {
            OAuthFailure::Rejected { code, .. } if code == "invalid_grant" => LoginError::Exchange(
                "the authorization code was rejected (invalid_grant); run `lh login chatgpt` again"
                    .into(),
            ),
            e => LoginError::Exchange(e.to_string()),
        })?;
        let saved_at = now_s();
        let id_token = tokens
            .id_token
            .clone()
            .ok_or_else(|| LoginError::InvalidToken("the token response has no ID token".into()))?;
        let jwks = self
            .fetch_jwks(&endpoints.jwks_uri)
            .await
            .map_err(LoginError::InvalidToken)?;
        let claims = jwt::validate(
            &id_token,
            &jwks,
            &jwt::Expect {
                issuer: &endpoints.issuer,
                audience: &cb.client_id,
                nonce,
                now: saved_at,
            },
        )
        .map_err(LoginError::InvalidToken)?;
        if let Some(a) = selected
            && a.subject != claims.sub
        {
            return Err(LoginError::SubjectMismatch(a.label.clone()));
        }
        let scopes: Vec<String> = tokens
            .scope
            .as_deref()
            .unwrap_or_default()
            .split_whitespace()
            .map(str::to_string)
            .collect();
        let expires_in = tokens.expires_in.unwrap_or(3600);
        let rec = Record {
            email: claims.email.clone(),
            issuer: endpoints.issuer.clone(),
            subject: claims.sub.clone(),
            client_id: cb.client_id.clone(),
            ext_agent_host_id: host_id.to_string(),
            id_token: Some(id_token),
            access_token: Some(tokens.access_token.clone()),
            refresh_token: tokens.refresh_token.clone(),
            token_type: tokens.token_type.clone(),
            expires_in: Some(expires_in),
            scopes,
            saved_at,
            expires_at: saved_at + expires_in,
        };
        let plan_usage = rec.has_plan_scope();
        rec.save(self.secrets.as_ref()).map_err(LoginError::Other)?;

        let mut accounts = self.accounts().map_err(LoginError::Other)?;
        if accounts.get_mut(&cb.client_id).is_none() {
            let base = claims
                .email
                .clone()
                .unwrap_or_else(|| "ChatGPT".to_string());
            let label = accounts.unique_label(&base);
            accounts.chatgpt.push(Account {
                label,
                email: None,
                subject: String::new(),
                client_id: cb.client_id.clone(),
                plan_usage: false,
                signed_in: false,
            });
        }
        let a = accounts
            .get_mut(&cb.client_id)
            .expect("account just ensured");
        a.email = claims.email;
        a.subject = claims.sub;
        a.plan_usage = plan_usage;
        a.signed_in = true;
        let account = a.clone();
        accounts.active = Some(cb.client_id);
        let show_plan_notice = plan_usage && !accounts.plan_notice_shown;
        if show_plan_notice {
            accounts.plan_notice_shown = true;
        }
        accounts
            .save(&self.cfg.config_dir)
            .map_err(LoginError::Other)?;
        Ok(LoginOutcome {
            account,
            show_plan_notice,
        })
    }

    async fn fetch_jwks(&self, uri: &str) -> Result<Value, String> {
        let r = self
            .http
            .get(uri)
            .timeout(Duration::from_secs(15))
            .send()
            .await
            .map_err(|e| format!("cannot fetch JWKS: {e}"))?;
        if !r.status().is_success() {
            return Err(format!("cannot fetch JWKS: HTTP {}", r.status().as_u16()));
        }
        r.json().await.map_err(|e| format!("JWKS is not JSON: {e}"))
    }

    fn select(&self, account: Option<&str>) -> Result<(Accounts, Account), String> {
        let accounts = self.accounts()?;
        let a = match account {
            Some(k) => accounts
                .find(k)
                .cloned()
                .ok_or_else(|| format!("no ChatGPT account `{k}` (see `lh accounts`)"))?,
            None => accounts
                .active()
                .cloned()
                .ok_or_else(|| format!("not signed in to ChatGPT; {RELOGIN}"))?,
        };
        Ok((accounts, a))
    }

    fn mark_signed_out(&self, client_id: &str) -> Result<(), String> {
        let mut accounts = self.accounts()?;
        if let Some(a) = accounts.get_mut(client_id) {
            a.signed_in = false;
        }
        accounts.save(&self.cfg.config_dir)
    }

    /// Sign out: revoke the refresh token (retrying network/5xx with backoff), then clear the
    /// account's tokens. The registration (client id, host id) is kept for a later sign-in.
    pub async fn logout(&self, account: Option<&str>) -> Result<LogoutOutcome, String> {
        let (_, mut a) = self.select(account)?;
        let _guard = self.refresh_lock.lock().await;
        let _file = store::lock_file(&self.cfg.data_dir, &format!("chatgpt-{}", a.client_id))
            .await
            .map_err(|e| format!("cannot lock credentials: {e}"))?;
        let rec = Record::load(self.secrets.as_ref(), &a.client_id)?;
        let mut revoked = false;
        let mut detail = None;
        match rec.as_ref().and_then(|r| r.refresh_token.clone()) {
            None => detail = Some("no refresh token was stored".to_string()),
            Some(rt) => {
                let endpoints = oauth::discover(&self.http, &self.cfg.auth_base).await;
                match endpoints.revocation_endpoint {
                    None => detail = Some("no revocation endpoint is published".into()),
                    Some(ep) => {
                        let mut attempt = 0;
                        loop {
                            match oauth::revoke(&self.http, &ep, &a.client_id, &rt).await {
                                Ok(()) => {
                                    revoked = true;
                                    break;
                                }
                                Err(OAuthFailure::Network(_) | OAuthFailure::Server(..))
                                    if attempt < self.cfg.revoke_retries =>
                                {
                                    tokio::time::sleep(
                                        self.cfg.revoke_base_delay * 2u32.pow(attempt),
                                    )
                                    .await;
                                    attempt += 1;
                                }
                                Err(e) => {
                                    detail = Some(e.to_string());
                                    break;
                                }
                            }
                        }
                    }
                }
            }
        }
        self.secrets
            .delete(&store::secret_account(&a.client_id))
            .map_err(|e| e.to_string())?;
        self.mark_signed_out(&a.client_id)?;
        a.signed_in = false;
        Ok(LogoutOutcome {
            account: a,
            revoked,
            detail,
        })
    }

    /// Tokens for the Codex app-server's `chatgptAuthTokens` login (change add-codex-executor):
    /// a usable access token, and the ChatGPT account id and plan from the
    /// `https://api.openai.com/auth` claims of the stored ID token (else the access token).
    /// The account id is `None` when neither token carries it.
    pub async fn codex_tokens(
        &self,
    ) -> Result<(Secret, Option<String>, Option<String>), ModelError> {
        let token = self.access_token().await?;
        let (_, a) = self.select(None).map_err(auth_err)?;
        let rec = Record::load(self.secrets.as_ref(), &a.client_id).map_err(auth_err)?;
        let claim = |key: &str| {
            let from = |jwt: Option<&str>| {
                jwt.and_then(jwt::unverified_claims).and_then(|c| {
                    c.get("https://api.openai.com/auth")
                        .and_then(|a| a.get(key))
                        .and_then(Value::as_str)
                        .map(str::to_string)
                })
            };
            from(rec.as_ref().and_then(|r| r.id_token.as_deref()))
                .or_else(|| from(Some(token.expose())))
        };
        let account = claim("chatgpt_account_id");
        let plan = claim("chatgpt_plan_type");
        Ok((token, account, plan))
    }

    /// A usable access token of the active account, refreshed first when it expires within
    /// [`REFRESH_MARGIN`].
    pub async fn access_token(&self) -> Result<Secret, ModelError> {
        let (_, a) = self.select(None).map_err(auth_err)?;
        if !a.signed_in {
            return Err(auth_err(format!(
                "ChatGPT account `{}` is signed out; {RELOGIN}",
                a.label
            )));
        }
        if !a.plan_usage {
            return Err(auth_err(format!(
                "ChatGPT plan usage is not enabled for `{}`: the sign-in did not grant `{}`. Run `lh login chatgpt` and allow Little Helper to use your ChatGPT plan, or use another provider with your own API key",
                a.label,
                oauth::PLAN_SCOPE
            )));
        }
        let fresh = |r: &Record| {
            r.access_token.is_some() && r.expires_at > now_s() + REFRESH_MARGIN.as_secs()
        };
        let load = || {
            Record::load(self.secrets.as_ref(), &a.client_id)
                .map_err(auth_err)?
                .filter(|r| r.access_token.is_some() || r.refresh_token.is_some())
                .ok_or_else(|| auth_err(format!("no ChatGPT credentials stored; {RELOGIN}")))
        };
        let rec = load()?;
        if fresh(&rec) {
            return Ok(Secret::new(rec.access_token.expect("checked")));
        }
        let _guard = self.refresh_lock.lock().await;
        let _file = store::lock_file(&self.cfg.data_dir, &format!("chatgpt-{}", a.client_id))
            .await
            .map_err(|e| auth_err(format!("cannot lock ChatGPT credentials: {e}")))?;
        // Another process may have refreshed while we waited for the lock.
        let mut rec = load()?;
        if fresh(&rec) {
            return Ok(Secret::new(rec.access_token.expect("checked")));
        }
        let Some(rt) = rec.refresh_token.clone() else {
            return Err(auth_err(format!(
                "the ChatGPT access token expired and no refresh token is stored; {RELOGIN}"
            )));
        };
        let endpoints = oauth::discover(&self.http, &self.cfg.auth_base).await;
        match oauth::refresh(&self.http, &endpoints.token_endpoint, &a.client_id, &rt).await {
            Ok(t) => {
                let now = now_s();
                let expires_in = t.expires_in.unwrap_or(3600);
                rec.access_token = Some(t.access_token);
                if let Some(r) = t.refresh_token {
                    rec.refresh_token = Some(r);
                }
                if let Some(id) = t.id_token {
                    rec.id_token = Some(id);
                }
                if let Some(s) = t.scope {
                    rec.scopes = s.split_whitespace().map(str::to_string).collect();
                }
                if t.token_type.is_some() {
                    rec.token_type = t.token_type;
                }
                rec.expires_in = Some(expires_in);
                rec.saved_at = now;
                rec.expires_at = now + expires_in;
                // Access token, expiry, scopes and the replacement refresh token together.
                rec.save(self.secrets.as_ref()).map_err(auth_err)?;
                if !rec.has_plan_scope() {
                    let mut accounts = self.accounts().map_err(auth_err)?;
                    if let Some(x) = accounts.get_mut(&a.client_id) {
                        x.plan_usage = false;
                    }
                    accounts.save(&self.cfg.config_dir).map_err(auth_err)?;
                    return Err(auth_err(format!(
                        "ChatGPT plan usage is no longer granted for `{}`; {RELOGIN}",
                        a.label
                    )));
                }
                Ok(Secret::new(rec.access_token.expect("just set")))
            }
            Err(OAuthFailure::Rejected { code, .. })
                if oauth::UNUSABLE_REFRESH_CODES.contains(&code.as_str()) =>
            {
                rec.access_token = None;
                rec.refresh_token = None;
                rec.save(self.secrets.as_ref()).map_err(auth_err)?;
                self.mark_signed_out(&a.client_id).map_err(auth_err)?;
                Err(auth_err(format!(
                    "the ChatGPT sign-in for `{}` is no longer valid ({code}); {RELOGIN}",
                    a.label
                )))
            }
            Err(OAuthFailure::Rejected { code, .. }) if code == "invalid_client" => {
                Err(auth_err(format!(
                    "the ChatGPT client registration of `{}` was rejected (invalid_client); register again with `lh login chatgpt --new-account`",
                    a.label
                )))
            }
            Err(OAuthFailure::Rejected { status, code }) => Err(auth_err(format!(
                "ChatGPT token refresh failed: HTTP {status} ({code}); credentials kept"
            ))),
            Err(OAuthFailure::Network(m)) => Err(ModelError::new(
                ErrorKind::Network,
                format!("ChatGPT token refresh failed (credentials kept): {m}"),
            )),
            Err(OAuthFailure::Server(s, m)) => Err(ModelError::new(
                ErrorKind::Server,
                format!("ChatGPT token refresh failed with HTTP {s} {m} (credentials kept)"),
            )),
        }
    }
}

impl TokenSource for ChatgptAuth {
    fn status(&self) -> KeyStatus {
        match self.accounts() {
            Err(e) => KeyStatus::Error(e),
            Ok(acc) => match acc.active() {
                None => KeyStatus::Missing,
                Some(a) if !a.signed_in => KeyStatus::Missing,
                Some(a) if !a.plan_usage => KeyStatus::Error(format!(
                    "ChatGPT plan usage disabled for {}; {RELOGIN}",
                    a.label
                )),
                Some(_) => KeyStatus::Ok,
            },
        }
    }

    fn token(&self) -> BoxFuture<'_, Result<Secret, ModelError>> {
        Box::pin(self.access_token())
    }

    fn label(&self) -> Option<String> {
        self.accounts().ok()?.active().map(|a| a.label.clone())
    }
}
