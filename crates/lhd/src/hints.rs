//! Localized error hints (spec: localization, "Error hints in the UI language").
//!
//! Errors whose message tells the user what to do next (`module_disabled`, `no_model`) get the
//! message in `ui.language` from the catalog; the error code and every other error stay as
//! they are. Done once, as a response layer, so the error types keep a plain `Display` for logs.

use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::header::CONTENT_LENGTH;
use axum::middleware::Next;
use axum::response::Response;
use lh_core::i18n::{Lang, t};
use lh_proto::ApiError;

use crate::settings::Settings;

/// Largest error body that is rewritten (error bodies are small JSON objects).
const MAX_BODY: usize = 64 * 1024;

/// The localized message for an error code, if the code has one.
pub fn hint(lang: Lang, code: &str) -> Option<&'static str> {
    let key = match code {
        "module_disabled" => "error.module_disabled",
        "no_model" => "error.no_model",
        _ => return None,
    };
    Some(t(lang, key))
}

/// Response layer: rewrite the message of hinted error codes.
pub async fn localize(State(settings): State<Settings>, req: Request, next: Next) -> Response {
    let res = next.run(req).await;
    if !(res.status().is_client_error() || res.status().is_server_error()) {
        return res;
    }
    let (mut parts, body) = res.into_parts();
    let bytes = match axum::body::to_bytes(body, MAX_BODY).await {
        Ok(b) => b,
        Err(_) => return Response::from_parts(parts, Body::empty()),
    };
    let Ok(mut e) = serde_json::from_slice::<ApiError>(&bytes) else {
        return Response::from_parts(parts, Body::from(bytes));
    };
    let Some(msg) = hint(settings.lang(), &e.error.code) else {
        return Response::from_parts(parts, Body::from(bytes));
    };
    e.error.message = msg.to_string();
    parts.headers.remove(CONTENT_LENGTH);
    Response::from_parts(parts, Body::from(serde_json::to_vec(&e).expect("json")))
}
