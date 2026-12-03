//! ChatGPT sign-in through the daemon (change add-onboarding-wizard, spec: chatgpt-signin
//! "Sign-in through the daemon"). The daemon runs the same flow as `lh login chatgpt` with its
//! own secret store; clients only start it and read its state. No token or URL with
//! `id_token_hint` is ever part of a response.

use serde::{Deserialize, Serialize};

/// A saved ChatGPT account, without tokens.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatgptAccountInfo {
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    /// The grant includes ChatGPT plan usage.
    pub plan_usage: bool,
    pub signed_in: bool,
    /// The account requests use.
    pub active: bool,
}

/// Where the last sign-in attempt started through the daemon is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LoginState {
    /// No attempt since the daemon started.
    #[default]
    Idle,
    /// The browser was opened; waiting for it to come back.
    Waiting,
    Done,
    Failed,
}

/// `GET /v1/auth/chatgpt` and `POST /v1/auth/chatgpt/login`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatgptAuthStatus {
    /// The active account is signed in with plan usage (the `chatgpt` provider works).
    pub signed_in: bool,
    pub accounts: Vec<ChatgptAccountInfo>,
    pub login: LoginState,
    /// The authorization URL without `id_token_hint`, while waiting (to open by hand).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// Why the last attempt failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}
