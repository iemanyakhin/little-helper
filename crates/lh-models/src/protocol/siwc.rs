//! ChatGPT plan usage ("Sign in with ChatGPT") on the Responses protocol: request policy,
//! completion check and error codes (spec: chatgpt-signin; OpenAI docs "Preview limitations",
//! "Models and inference", "Errors and recovery", fetched 2026-12-01).
//!
//! Enabled per provider by [`crate::ProviderConfig::siwc`]; the Responses adapter itself stays
//! generic.

use reqwest::header::HeaderMap;
use serde::Serialize;
use serde_json::{Value, json};

use super::{StreamParser, classify_http as generic_classify_http, error_fields};
use crate::auth::chatgpt::oauth::MANAGE_USAGE_URL;
use crate::sse::SseEvent;
use crate::{ErrorKind, Event, ModelError};

/// Request-body fields this route rejects (preview limitations).
pub const UNSUPPORTED_FIELDS: [&str; 16] = [
    "background",
    "conversation",
    "max_output_tokens",
    "max_tool_calls",
    "metadata",
    "moderation",
    "multi_agent",
    "prompt",
    "prompt_cache_retention",
    "safety_identifier",
    "temperature",
    "top_logprobs",
    "top_p",
    "truncation",
    "user",
    "previous_response_id",
];

/// Apply the request policy to a Responses body: drop unsupported fields, force
/// `store: false` and `stream: true`, and turn system-role input items into developer messages
/// (explicit system items are rejected; the system prompt already travels as `instructions`).
pub fn apply_policy(body: &mut Value) {
    let Value::Object(b) = body else { return };
    for f in UNSUPPORTED_FIELDS {
        b.remove(f);
    }
    b.insert("store".into(), json!(false));
    b.insert("stream".into(), json!(true));
    if let Some(Value::Array(items)) = b.get_mut("input") {
        for it in items {
            if it.get("role").and_then(Value::as_str) == Some("system") {
                it["role"] = json!("developer");
            }
        }
    }
}

/// "Usage limit reached" text with the Manage usage link.
pub fn usage_limit_message(detail: &str) -> String {
    format!(
        "Usage limit reached for ChatGPT plan usage in Little Helper (your plan's or this app's limit; {detail}). Manage usage: {MANAGE_USAGE_URL}"
    )
}

/// Classify a SIWC error code; `None` for codes without a specific recovery.
pub fn classify_code(code: &str, param: Option<&str>, message: &str) -> Option<ModelError> {
    let detail = if message.is_empty() {
        code.to_string()
    } else {
        format!("{code}: {message}")
    };
    let e = match code {
        "subscription_sharing_usage_limit_exceeded" => {
            ModelError::new(ErrorKind::RateLimit, usage_limit_message(code)).no_retry()
        }
        "subscription_sharing_usage_unavailable" | "subscription_sharing_user_unavailable" => {
            ModelError::new(
                ErrorKind::Server,
                format!("{detail} (temporarily unavailable; credentials kept)"),
            )
        }
        "subscription_sharing_user_not_eligible" => ModelError::new(
            ErrorKind::Auth,
            format!("ChatGPT plan usage is unavailable for this user, workspace or policy ({detail})"),
        )
        .no_retry(),
        "subscription_sharing_invalid_user" => ModelError::new(
            ErrorKind::Auth,
            format!(
                "the ChatGPT subscriber context could not be validated ({detail}); if this persists, run `lh login chatgpt`"
            ),
        )
        .no_retry(),
        "subscription_sharing_unsupported_capability" => {
            let p = param.filter(|p| !p.is_empty()).unwrap_or("unknown");
            ModelError::new(
                ErrorKind::InvalidRequest,
                format!(
                    "`{p}` is not supported with ChatGPT plan usage; remove it from the request ({detail})"
                ),
            )
            .no_retry()
        }
        "subscription_sharing_route_not_supported" => ModelError::new(
            ErrorKind::InvalidRequest,
            format!("this endpoint is not supported with ChatGPT plan usage ({detail})"),
        )
        .no_retry(),
        c if c.starts_with("chatpass_v2_") => ModelError::new(
            ErrorKind::InvalidRequest,
            format!(
                "the ChatGPT grant does not authorize this operation ({detail}); check the sign-in"
            ),
        )
        .no_retry(),
        _ => return None,
    };
    Some(e)
}

fn param_of(v: &Value) -> Option<String> {
    v.get("error")
        .unwrap_or(v)
        .get("param")
        .and_then(Value::as_str)
        .map(str::to_string)
}

/// Classify a non-success HTTP response of the `chatgpt` provider. Handles the standard error
/// object (SIWC codes first) and the direct-admission `{"detail": "..."}` shape. The request id
/// is kept in the message.
pub fn classify_http(status: u16, headers: &HeaderMap, body: &str) -> ModelError {
    let rid = headers
        .get("x-request-id")
        .and_then(|v| v.to_str().ok())
        .map(|r| format!(" (request id {r})"))
        .unwrap_or_default();
    let with_rid = |mut e: ModelError| {
        e.message.push_str(&rid);
        e
    };
    let v: Option<Value> = serde_json::from_str(body).ok();
    if let Some(v) = &v {
        let (code, message) = error_fields(v);
        if let Some(e) = classify_code(&code, param_of(v).as_deref(), &message) {
            return with_rid(e);
        }
        if let Some(d) = v.get("detail").and_then(Value::as_str)
            && v.get("error").is_none()
        {
            let (kind, hint) = match status {
                401 => (
                    ErrorKind::Auth,
                    "; check the selected ChatGPT account and granted scopes (`lh accounts`, `lh login chatgpt`)",
                ),
                403 => (
                    ErrorKind::Auth,
                    "; ChatGPT plan usage was not admitted by policy",
                ),
                429 => (ErrorKind::RateLimit, ""),
                500..=599 => (ErrorKind::Server, ""),
                _ => (ErrorKind::InvalidRequest, ""),
            };
            return with_rid(ModelError::new(kind, format!("HTTP {status}: {d}{hint}")));
        }
    }
    with_rid(generic_classify_http(status, headers, body))
}

/// Wraps the Responses parser: success only after `response.completed`; `response.incomplete`
/// is an error; `response.failed` / `error` events with SIWC codes get their specific class.
pub struct CompletionRequired {
    inner: Box<dyn StreamParser>,
    done: bool,
}

impl CompletionRequired {
    pub fn new(inner: Box<dyn StreamParser>) -> CompletionRequired {
        CompletionRequired { inner, done: false }
    }
}

impl StreamParser for CompletionRequired {
    fn event(&mut self, ev: &SseEvent) -> Vec<Event> {
        if self.done {
            return vec![];
        }
        let v: Value = serde_json::from_str(&ev.data).unwrap_or(Value::Null);
        let ty = v.get("type").and_then(Value::as_str).unwrap_or(&ev.event);
        let own = match ty {
            "response.incomplete" => {
                let reason = v["response"]["incomplete_details"]["reason"]
                    .as_str()
                    .unwrap_or("unknown reason");
                Some(ModelError::new(
                    ErrorKind::Server,
                    format!("the response ended incomplete ({reason})"),
                ))
            }
            "response.failed" | "error" => {
                let src = if ty == "error" {
                    &v
                } else {
                    &v["response"]["error"]
                };
                let (code, message) = error_fields(src);
                classify_code(&code, param_of(src).as_deref(), &message)
            }
            _ => None,
        };
        if let Some(e) = own {
            self.done = true;
            return vec![Event::Error(e)];
        }
        let out = self.inner.event(ev);
        if out.iter().any(Event::is_terminal) {
            self.done = true;
        }
        out
    }

    fn end(&mut self) -> Vec<Event> {
        if self.done {
            return vec![];
        }
        self.done = true;
        self.inner.end()
    }
}

/// One entry of the account's model catalog.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CatalogModel {
    /// The model id to send (`slug`).
    pub id: String,
    pub display_name: String,
}

/// `GET /v1/models` on this route: `{"models": [{slug, display_name, visibility}]}`; keeps
/// `visibility: "list"` in server order.
pub fn parse_catalog(v: &Value) -> Vec<CatalogModel> {
    v["models"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter(|m| m["visibility"] == "list")
                .filter_map(|m| {
                    let id = m["slug"].as_str()?.to_string();
                    let display_name = m["display_name"].as_str().unwrap_or(&id).to_string();
                    Some(CatalogModel { id, display_name })
                })
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn policy_strips_and_forces() {
        let mut b = json!({
            "model": "m", "stream": false, "store": true, "temperature": 0.2,
            "max_output_tokens": 5, "previous_response_id": "r", "metadata": {},
            "input": [{"role": "system", "content": "s"}, {"role": "user", "content": "u"}],
        });
        apply_policy(&mut b);
        assert_eq!(b["store"], false);
        assert_eq!(b["stream"], true);
        for f in [
            "temperature",
            "max_output_tokens",
            "previous_response_id",
            "metadata",
        ] {
            assert!(b.get(f).is_none(), "{f}");
        }
        assert_eq!(b["input"][0]["role"], "developer");
    }

    #[test]
    fn codes() {
        let k = |c: &str| classify_code(c, None, "").map(|e| (e.kind, e.no_retry));
        assert_eq!(
            k("subscription_sharing_usage_limit_exceeded"),
            Some((ErrorKind::RateLimit, true))
        );
        assert_eq!(
            k("subscription_sharing_usage_unavailable"),
            Some((ErrorKind::Server, false))
        );
        assert_eq!(
            k("subscription_sharing_user_unavailable"),
            Some((ErrorKind::Server, false))
        );
        assert_eq!(
            k("subscription_sharing_user_not_eligible"),
            Some((ErrorKind::Auth, true))
        );
        assert_eq!(
            k("subscription_sharing_invalid_user"),
            Some((ErrorKind::Auth, true))
        );
        assert_eq!(
            k("subscription_sharing_route_not_supported"),
            Some((ErrorKind::InvalidRequest, true))
        );
        assert_eq!(
            k("chatpass_v2_scope_not_authorized"),
            Some((ErrorKind::InvalidRequest, true))
        );
        assert_eq!(k("rate_limit_exceeded"), None);
    }

    #[test]
    fn detail_body_before_stream() {
        let e = classify_http(401, &HeaderMap::new(), r#"{"detail":"Unauthorized"}"#);
        assert_eq!(e.kind, ErrorKind::Auth);
        assert!(e.message.contains("Unauthorized"), "{e}");
        let e = classify_http(503, &HeaderMap::new(), r#"{"detail":"not enabled"}"#);
        assert_eq!(e.kind, ErrorKind::Server);
    }
}
