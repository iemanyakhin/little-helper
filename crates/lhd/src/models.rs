//! `GET /v1/models` and model address checks (spec: daemon-models; settings routes live in
//! `settings_api`).

use std::sync::Arc;
use std::time::Duration;

use axum::extract::State;
use axum::routing::get;
use axum::{Json, Router};
use lh_models::{KeySource, KeyStatus};
use lh_proto::{CatalogEntry, KeyState, ModelList, ProviderInfo};

use crate::threads::{ModelClient, Threads};

/// How long `GET /v1/models` waits for an account catalog before reporting it unavailable.
pub const CATALOG_TIMEOUT: Duration = Duration::from_secs(10);

pub fn routes() -> Router<Arc<Threads>> {
    Router::new().route("/v1/models", get(list))
}

/// Key state as clients see it: OAuth providers are signed in or out, others have a key or not.
/// Store errors carry no secret; they become `key_error`.
pub fn key_state(source: &KeySource, status: &KeyStatus) -> (KeyState, Option<String>) {
    let oauth = matches!(source, KeySource::OAuth(_));
    match (status, oauth) {
        (KeyStatus::NotNeeded, _) => (KeyState::NotNeeded, None),
        (KeyStatus::Ok, true) => (KeyState::SignedIn, None),
        (KeyStatus::Ok, false) => (KeyState::Ok, None),
        (KeyStatus::Missing, true) => (KeyState::SignedOut, None),
        (KeyStatus::Missing, false) => (KeyState::Missing, None),
        (KeyStatus::Error(e), true) => (KeyState::SignedOut, Some(e.clone())),
        (KeyStatus::Error(e), false) => (KeyState::Missing, Some(e.clone())),
    }
}

/// Providers of a real model client; the ChatGPT-style (`siwc`) catalog is fetched only for a
/// signed-in account.
pub async fn providers(c: lh_models::Client) -> Vec<ProviderInfo> {
    let mut out = Vec::new();
    for p in c.registry().iter() {
        let status = c.key_status(p);
        let (key, key_error) = key_state(&p.key, &status);
        let (catalog, catalog_error) = if p.siwc && status == KeyStatus::Ok {
            match tokio::time::timeout(CATALOG_TIMEOUT, c.catalog(&p.id)).await {
                Ok(Ok(cat)) => (
                    Some(
                        cat.into_iter()
                            .map(|m| CatalogEntry {
                                id: m.id,
                                display_name: m.display_name,
                            })
                            .collect(),
                    ),
                    None,
                ),
                Ok(Err(e)) => (None, Some(e.to_string())),
                Err(_) => (None, Some("model catalog timed out".to_string())),
            }
        } else {
            (None, None)
        };
        out.push(ProviderInfo {
            id: p.id.clone(),
            protocol: p.protocol.as_str().to_string(),
            models: p.models.clone(),
            key,
            key_error,
            catalog,
            catalog_error,
        });
    }
    out
}

async fn list(State(t): State<Arc<Threads>>) -> Json<ModelList> {
    Json(ModelList {
        providers: t.models().providers().await,
    })
}

/// Check a model address against the configured providers.
pub fn validate_model(t: &Threads, address: &str) -> Result<(), String> {
    check_model_address(t.models().as_ref(), address)
}

/// Check a model address `<provider>/<model>` against the providers of a model client.
pub fn check_model_address(models: &dyn ModelClient, address: &str) -> Result<(), String> {
    let (provider, model) = address
        .split_once('/')
        .filter(|(p, m)| !p.trim().is_empty() && !m.trim().is_empty())
        .ok_or_else(|| format!("invalid model address `{address}`; expected <provider>/<model>"))?;
    if model.trim() != model || provider.trim() != provider {
        return Err(format!("invalid model address `{address}`"));
    }
    if !models.has_provider(provider) {
        return Err(format!(
            "unknown provider `{provider}`; see GET /v1/models for configured providers"
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_states() {
        let oauth = KeySource::OAuth("chatgpt".into());
        let kc = KeySource::Keychain("openai".into());
        assert_eq!(key_state(&oauth, &KeyStatus::Ok).0, KeyState::SignedIn);
        assert_eq!(
            key_state(&oauth, &KeyStatus::Missing).0,
            KeyState::SignedOut
        );
        assert_eq!(key_state(&kc, &KeyStatus::Missing).0, KeyState::Missing);
        assert_eq!(key_state(&kc, &KeyStatus::Ok).0, KeyState::Ok);
        assert_eq!(
            key_state(&KeySource::None, &KeyStatus::NotNeeded).0,
            KeyState::NotNeeded
        );
        let (s, e) = key_state(&kc, &KeyStatus::Error("locked".into()));
        assert_eq!((s, e.as_deref()), (KeyState::Missing, Some("locked")));
    }
}
