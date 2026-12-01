//! `GET`/`PATCH /v1/settings`, `GET /v1/settings/events` (SSE) and `GET /v1/modules`
//! (specs: settings, module-registry, daemon-models "Default model setting over the API").

use std::convert::Infallible;
use std::sync::Arc;
use std::time::Duration;

use axum::body::Bytes;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::sse::{Event as SseEvent, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use futures::Stream;
use lh_proto::{ApiError, ModuleList, SETTINGS_CHANGED, SettingsView};
use serde_json::Value;
use tokio::sync::broadcast::error::RecvError;

use crate::settings::{PatchError, SettingsFile};
use crate::threads::{ModelClient, Threads};

/// How often a listener on `/v1/settings/events` looks for edits of `settings.yaml`.
pub const FILE_CHECK: Duration = Duration::from_secs(2);

pub fn routes() -> Router<Arc<Threads>> {
    Router::new()
        .route("/v1/settings", get(get_settings).patch(patch_settings))
        .route("/v1/settings/events", get(events))
        .route("/v1/modules", get(modules))
}

fn error(status: StatusCode, code: &str, message: impl Into<String>) -> Response {
    (status, Json(ApiError::new(code, message))).into_response()
}

/// Checks of a patched document that need the daemon: `default_model` names a configured
/// provider. Must not read the settings (it runs under the settings lock).
pub fn daemon_checks(
    models: Arc<dyn ModelClient>,
) -> impl Fn(&SettingsFile) -> Result<(), String> + Send + Sync + 'static {
    move |s: &SettingsFile| match &s.default_model {
        Some(m) => crate::models::check_model_address(models.as_ref(), m)
            .map_err(|e| format!("`default_model`: {e}")),
        None => Ok(()),
    }
}

fn view(t: &Threads, restart_required: Vec<String>) -> SettingsView {
    SettingsView {
        default_model: t.settings().default_model(),
        values: t.settings().effective(),
        restart_required,
    }
}

async fn get_settings(State(t): State<Arc<Threads>>) -> Json<SettingsView> {
    Json(view(&t, Vec::new()))
}

async fn patch_settings(State(t): State<Arc<Threads>>, b: Bytes) -> Response {
    let patch: Value = match serde_json::from_slice(&b) {
        Ok(p) => p,
        Err(e) => {
            return error(
                StatusCode::BAD_REQUEST,
                "invalid_request",
                format!(
                    "invalid body: {e}; expected a JSON merge patch such as {{\"default_model\": \"<provider>/<model>\"}}"
                ),
            );
        }
    };
    let check = daemon_checks(t.models().clone());
    match t.settings().patch(&patch, &check) {
        Ok(applied) => Json(view(&t, applied.restart_required)).into_response(),
        Err(PatchError::Invalid(m)) => error(StatusCode::BAD_REQUEST, "invalid_request", m),
        Err(PatchError::Write(m)) => {
            tracing::error!("settings write: {m}");
            error(StatusCode::INTERNAL_SERVER_ERROR, "settings_write", m)
        }
    }
}

async fn modules(State(t): State<Arc<Threads>>) -> Json<ModuleList> {
    let s = t.settings().current();
    Json(ModuleList {
        modules: t.modules().view(&s, &t.tools().scoped()),
    })
}

async fn events(State(t): State<Arc<Threads>>) -> impl IntoResponse {
    Sse::new(follow(t)).keep_alive(KeepAlive::new().interval(crate::api::KEEP_ALIVE))
}

/// `settings_changed` events; reads the settings every [`FILE_CHECK`] so edits of the file
/// are noticed while someone listens.
fn follow(t: Arc<Threads>) -> impl Stream<Item = Result<SseEvent, Infallible>> {
    let rx = t.settings().subscribe();
    let tick = tokio::time::interval(FILE_CHECK);
    futures::stream::unfold((t, rx, tick), |(t, mut rx, mut tick)| async move {
        loop {
            tokio::select! {
                r = rx.recv() => match r {
                    Ok(ev) => {
                        let data = serde_json::to_string(&ev).expect("json");
                        let e = SseEvent::default().event(SETTINGS_CHANGED).data(data);
                        return Some((Ok(e), (t, rx, tick)));
                    }
                    Err(RecvError::Lagged(_)) => continue,
                    Err(RecvError::Closed) => return None,
                },
                _ = tick.tick() => {
                    let _ = t.settings().current();
                }
            }
        }
    })
}
