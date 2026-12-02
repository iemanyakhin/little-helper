//! Secret writes through the daemon (spec: daemon-secrets, design of `add-daemon-secret-writes`).
//!
//! - `PUT /v1/secrets/{account}` (body `{ "value" }`) stores a secret
//! - `DELETE /v1/secrets/{account}` deletes it
//! - `GET /v1/secrets?account=a&account=b` reports presence only
//!
//! The daemon writes so that it is the program the OS store has approved for the item (on macOS
//! the item's partition list then holds the running `lhd`, and `lh` rebuilds never prompt). No
//! response and no log line carries a value; errors from the store carry none either.

use std::sync::Arc;

use axum::extract::{Path, RawQuery, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, put};
use axum::{Json, Router};
use lh_platform::secrets::{SecretError, SecretStore};
use lh_proto::ApiError;
use lh_proto::secrets::{
    SecretList, SecretPresence, SecretStoreInfo, SecretValue, SecretWritten, VaultInfo,
    valid_account,
};

use crate::telegram::Telegram;

/// Most accounts one `GET /v1/secrets` may ask about.
pub const MAX_ACCOUNTS: usize = 32;

/// The store and the components that cache a secret.
#[derive(Clone)]
pub struct SecretsState {
    pub store: Arc<dyn SecretStore>,
    pub telegram: Arc<Telegram>,
}

impl SecretsState {
    /// The daemon's store is the one the Telegram poller reads (the OS store in `main`).
    pub fn new(telegram: Arc<Telegram>) -> SecretsState {
        SecretsState {
            store: telegram.secrets(),
            telegram,
        }
    }
}

pub fn routes() -> Router<SecretsState> {
    Router::new()
        .route("/v1/secrets", get(list))
        .route("/v1/secrets/{account}", put(store).delete(remove))
        .route("/v1/secret-store", get(store_info))
}

/// `GET /v1/secret-store`: the store kind and the vault state, without touching the OS store.
async fn store_info(State(s): State<SecretsState>) -> Json<SecretStoreInfo> {
    Json(SecretStoreInfo {
        store: s.store.kind().to_string(),
        vault: s.store.vault_status().map(|v| VaultInfo {
            loaded: v.loaded,
            exists: v.exists,
            version: v.version,
            items: v.items,
            migrated: v.migrated,
            legacy_left: v.legacy_left,
            error: v.error,
        }),
    })
}

fn error(status: StatusCode, code: &str, message: impl Into<String>) -> Response {
    (status, Json(ApiError::new(code, message))).into_response()
}

fn store_error(e: SecretError) -> Response {
    match e {
        SecretError::Timeout(m) => error(StatusCode::GATEWAY_TIMEOUT, "secret_store_timeout", m),
        SecretError::Unavailable(_) => error(
            StatusCode::SERVICE_UNAVAILABLE,
            "secret_store_unavailable",
            e.to_string(),
        ),
        SecretError::Other(_) => error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "secret_store_error",
            e.to_string(),
        ),
    }
}

fn bad_account(account: &str) -> Option<Response> {
    (!valid_account(account)).then(|| {
        error(
            StatusCode::BAD_REQUEST,
            "invalid_account",
            "account names are 1-128 characters without spaces or `/`",
        )
    })
}

/// Run a blocking store call off the async workers.
async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, SecretError> + Send + 'static,
) -> Result<T, SecretError> {
    tokio::task::spawn_blocking(f)
        .await
        .unwrap_or_else(|e| Err(SecretError::Other(format!("secret task failed: {e}"))))
}

async fn store(
    State(s): State<SecretsState>,
    Path(account): Path<String>,
    body: Option<Json<SecretValue>>,
) -> Response {
    if let Some(r) = bad_account(&account) {
        return r;
    }
    let Some(Json(SecretValue { value })) = body else {
        return error(
            StatusCode::BAD_REQUEST,
            "invalid_request",
            "expected a JSON body {\"value\": \"…\"}",
        );
    };
    let value = value.trim().to_string();
    if value.is_empty() {
        return error(
            StatusCode::BAD_REQUEST,
            "invalid_request",
            "empty value, nothing stored",
        );
    }
    let store = s.store.clone();
    let a = account.clone();
    match blocking(move || store.set(&a, &value)).await {
        Ok(()) => {
            tracing::info!(account = %account, "secret stored");
            s.telegram.secret_changed(&account);
            Json(SecretWritten {
                account,
                changed: true,
                store: s.store.kind().to_string(),
            })
            .into_response()
        }
        Err(e) => {
            tracing::warn!(account = %account, "cannot store a secret: {e}");
            store_error(e)
        }
    }
}

async fn remove(State(s): State<SecretsState>, Path(account): Path<String>) -> Response {
    if let Some(r) = bad_account(&account) {
        return r;
    }
    let store = s.store.clone();
    let a = account.clone();
    match blocking(move || store.delete(&a)).await {
        Ok(existed) => {
            if existed {
                tracing::info!(account = %account, "secret deleted");
            }
            s.telegram.secret_changed(&account);
            Json(SecretWritten {
                account,
                changed: existed,
                store: s.store.kind().to_string(),
            })
            .into_response()
        }
        Err(e) => {
            tracing::warn!(account = %account, "cannot delete a secret: {e}");
            store_error(e)
        }
    }
}

/// `account=` values of a raw query string (repeatable; `a,b` lists are split too).
pub fn accounts_from_query(query: Option<&str>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for pair in query.unwrap_or("").split('&') {
        let Some(v) = pair.strip_prefix("account=") else {
            continue;
        };
        let v = percent_decode(v);
        for a in v.split(',').map(str::trim).filter(|a| !a.is_empty()) {
            if !out.iter().any(|o| o == a) {
                out.push(a.to_string());
            }
        }
    }
    out
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < b.len() => {
                let hex = |c: u8| (c as char).to_digit(16);
                match (hex(b[i + 1]), hex(b[i + 2])) {
                    (Some(h), Some(l)) => {
                        out.push((h * 16 + l) as u8);
                        i += 2;
                    }
                    _ => out.push(b'%'),
                }
            }
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

async fn list(State(s): State<SecretsState>, RawQuery(query): RawQuery) -> Response {
    let accounts = accounts_from_query(query.as_deref());
    if accounts.is_empty() {
        return error(
            StatusCode::BAD_REQUEST,
            "invalid_request",
            "name the accounts to check: /v1/secrets?account=<name>[&account=<name>…]",
        );
    }
    if accounts.len() > MAX_ACCOUNTS {
        return error(
            StatusCode::BAD_REQUEST,
            "invalid_request",
            format!("at most {MAX_ACCOUNTS} accounts per request"),
        );
    }
    if let Some(r) = accounts.iter().find_map(|a| bad_account(a)) {
        return r;
    }
    let mut secrets = Vec::with_capacity(accounts.len());
    for account in accounts {
        let store = s.store.clone();
        let a = account.clone();
        // The value is read and dropped at once; only its presence leaves this function.
        let r = blocking(move || store.get(&a).map(|v| v.is_some_and(|v| !v.is_empty()))).await;
        secrets.push(match r {
            Ok(present) => SecretPresence {
                account,
                present,
                error: None,
            },
            Err(e) => SecretPresence {
                account,
                present: false,
                error: Some(e.to_string()),
            },
        });
    }
    Json(SecretList {
        secrets,
        store: s.store.kind().to_string(),
    })
    .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_accounts() {
        assert_eq!(
            accounts_from_query(Some(
                "account=telegram&account=kimi,openai&x=1&account=kimi"
            )),
            vec!["telegram", "kimi", "openai"]
        );
        assert_eq!(
            accounts_from_query(Some("account=chatgpt%3Aoaiapp_1")),
            vec!["chatgpt:oaiapp_1"]
        );
        assert!(accounts_from_query(None).is_empty());
        assert_eq!(accounts_from_query(Some("account=%zz")), vec!["%zz"]);
    }
}
