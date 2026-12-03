//! ChatGPT sign-in through the daemon (change add-onboarding-wizard; spec: chatgpt-signin
//! "Sign-in through the daemon").
//!
//! - `GET /v1/auth/chatgpt`: accounts (no tokens) and the state of the last attempt
//! - `POST /v1/auth/chatgpt/login`: start the same flow as `lh login chatgpt` (or return the
//!   attempt already waiting); answers once the authorization URL exists
//!
//! The daemon stores the tokens with its own secret store, so the desktop app never touches the
//! OS store (on macOS: no Keychain dialog for the app). The browser gets the full URL; responses
//! carry only the URL without `id_token_hint`.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use lh_models::auth::chatgpt::{AuthUrl, ChatgptAuth, LoginOptions};
use lh_proto::ApiError;
use lh_proto::auth::{ChatgptAccountInfo, ChatgptAuthStatus, LoginState};

/// How long `POST …/login` waits for the authorization URL before answering anyway.
pub const URL_WAIT: Duration = Duration::from_secs(15);

/// Opens the authorization URL (the system browser in `lhd`; tests record it).
pub type Opener = Arc<dyn Fn(&str) + Send + Sync>;

#[derive(Default)]
struct Attempt {
    state: LoginState,
    url: Option<String>,
    error: Option<String>,
}

/// The sign-in source and the last attempt.
#[derive(Clone)]
pub struct AuthState {
    chatgpt: Option<Arc<ChatgptAuth>>,
    open: Option<Opener>,
    attempt: Arc<Mutex<Attempt>>,
}

impl AuthState {
    pub fn new(chatgpt: Option<Arc<ChatgptAuth>>, open: Option<Opener>) -> AuthState {
        AuthState {
            chatgpt,
            open,
            attempt: Arc::default(),
        }
    }

    fn status(&self, auth: &ChatgptAuth) -> ChatgptAuthStatus {
        let accounts = auth.accounts().unwrap_or_default();
        let active = accounts.active.clone();
        let list: Vec<ChatgptAccountInfo> = accounts
            .chatgpt
            .iter()
            .map(|a| ChatgptAccountInfo {
                label: a.label.clone(),
                email: a.email.clone(),
                plan_usage: a.plan_usage,
                signed_in: a.signed_in,
                active: active.as_deref() == Some(a.client_id.as_str()),
            })
            .collect();
        let a = self.attempt.lock().unwrap();
        ChatgptAuthStatus {
            signed_in: list.iter().any(|x| x.active && x.signed_in && x.plan_usage),
            accounts: list,
            login: a.state,
            url: (a.state == LoginState::Waiting)
                .then(|| a.url.clone())
                .flatten(),
            error: a.error.clone(),
        }
    }
}

pub fn routes() -> Router<AuthState> {
    Router::new()
        .route("/v1/auth/chatgpt", get(status))
        .route("/v1/auth/chatgpt/login", post(login))
}

fn unavailable() -> Response {
    (
        StatusCode::SERVICE_UNAVAILABLE,
        Json(ApiError::new(
            "chatgpt_unavailable",
            "ChatGPT sign-in is not available in this daemon",
        )),
    )
        .into_response()
}

async fn status(State(s): State<AuthState>) -> Response {
    match &s.chatgpt {
        Some(a) => Json(s.status(a)).into_response(),
        None => unavailable(),
    }
}

async fn login(State(s): State<AuthState>) -> Response {
    let Some(auth) = s.chatgpt.clone() else {
        return unavailable();
    };
    {
        let mut a = s.attempt.lock().unwrap();
        if a.state == LoginState::Waiting {
            drop(a);
            return Json(s.status(&auth)).into_response();
        }
        *a = Attempt {
            state: LoginState::Waiting,
            ..Attempt::default()
        };
    }
    let (tx, rx) = tokio::sync::oneshot::channel::<()>();
    let (attempt, open, task_auth) = (s.attempt.clone(), s.open.clone(), auth.clone());
    tokio::spawn(async move {
        let on_url = |u: &AuthUrl| {
            attempt.lock().unwrap().url = Some(u.display.clone());
            if let Some(open) = &open {
                open(&u.url);
            }
            let _ = tx.send(());
        };
        let res = task_auth.login(&LoginOptions::default(), on_url).await;
        let mut a = attempt.lock().unwrap();
        match res {
            Ok(o) => {
                tracing::info!(account = %o.account.label, "signed in to ChatGPT");
                a.state = LoginState::Done;
                a.error = None;
            }
            Err(e) => {
                tracing::warn!("ChatGPT sign-in failed: {e}");
                a.state = LoginState::Failed;
                a.error = Some(e.to_string());
            }
        }
        a.url = None;
    });
    // the URL, or the attempt failing before it (the sender is dropped then)
    let _ = tokio::time::timeout(URL_WAIT, rx).await;
    Json(s.status(&auth)).into_response()
}
