//! Wire protocols. Vendors are configuration; each protocol is one adapter:
//! request building, incremental stream parsing, error classification.

pub mod anthropic;
pub mod chat;
pub mod responses;
pub mod siwc;

use std::time::Duration;

use reqwest::header::HeaderMap;
use serde_json::{Map, Value};

use crate::config::{ProtocolKind, ProviderConfig};
use crate::sse::{SseEvent, SseParser};
use crate::{ChatRequest, ErrorKind, Event, ModelError, Reasoning, Secret};

/// Name of the forced tool used for structured output when a protocol has no native mode.
pub const EMIT_RESULT_TOOL: &str = "emit_result";

/// An HTTP request without credentials (the key is added by the client via [`Protocol::auth`]),
/// so this value is safe to log or compare in tests.
#[derive(Debug, Clone, PartialEq)]
pub struct HttpRequest {
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Value,
}

/// Turns SSE events of one response into [`Event`]s. Parsers ignore unknown event types.
pub trait StreamParser: Send {
    fn event(&mut self, ev: &SseEvent) -> Vec<Event>;
    /// The byte stream ended. Emits the terminal event if the protocol allows an implicit end,
    /// otherwise a `network` error ("stream ended early"). Nothing after a terminal event.
    fn end(&mut self) -> Vec<Event>;
}

pub trait Protocol: Send + Sync {
    fn kind(&self) -> ProtocolKind;
    /// Build the streaming request for `model` (the id after `<provider>/`).
    fn build(&self, req: &ChatRequest, model: &str, cfg: &ProviderConfig) -> HttpRequest;
    /// Header carrying the API key.
    fn auth(&self, key: &Secret) -> (&'static str, String);
    /// URL of the provider's model catalog.
    fn models_url(&self, cfg: &ProviderConfig) -> String {
        join(&cfg.base_url, "/models")
    }
    fn parser(&self, req: &ChatRequest) -> Box<dyn StreamParser>;
    /// Classify a non-success HTTP response.
    fn classify(&self, status: u16, headers: &HeaderMap, body: &str) -> ModelError {
        classify_http(status, headers, body)
    }
}

pub fn protocol(kind: ProtocolKind) -> &'static dyn Protocol {
    match kind {
        ProtocolKind::OpenaiResponses => &responses::Responses,
        ProtocolKind::AnthropicMessages => &anthropic::Messages,
        ProtocolKind::ChatCompletions => &chat::ChatCompletions,
    }
}

/// Run a whole byte stream through SSE parsing and `parser` (tests, recordings).
pub fn parse_all(parser: &mut dyn StreamParser, chunks: &[&[u8]]) -> Vec<Event> {
    let mut sse = SseParser::new();
    let mut out = Vec::new();
    for c in chunks {
        for ev in sse.feed(c) {
            out.extend(parser.event(&ev));
        }
    }
    for ev in sse.finish() {
        out.extend(parser.event(&ev));
    }
    out.extend(parser.end());
    out
}

pub(crate) fn join(base: &str, path: &str) -> String {
    format!("{}{path}", base.trim_end_matches('/'))
}

pub(crate) fn common_headers(cfg: &ProviderConfig) -> Vec<(String, String)> {
    let mut h = vec![
        ("content-type".to_string(), "application/json".to_string()),
        ("accept".to_string(), "text/event-stream".to_string()),
    ];
    h.extend(cfg.headers.iter().map(|(k, v)| (k.clone(), v.clone())));
    h
}

/// The reasoning effort to send: the request's own, else the provider's default for `model`
/// (spec: model-providers, "Reasoning control"). `None`: send nothing (model default).
pub(crate) fn reasoning(req: &ChatRequest, model: &str, cfg: &ProviderConfig) -> Option<Reasoning> {
    req.reasoning.or_else(|| cfg.reasoning_for(model))
}

/// Top-level body field that carries the reasoning level on `kind`; `None` where the adapter
/// sends none.
pub(crate) fn reasoning_field(kind: ProtocolKind) -> Option<&'static str> {
    match kind {
        ProtocolKind::ChatCompletions => Some("reasoning_effort"),
        ProtocolKind::OpenaiResponses => Some("reasoning"),
        ProtocolKind::AnthropicMessages => None,
    }
}

/// Whether an `invalid_request` error says the provider or model does not accept the reasoning
/// field or its value (e.g. "Unsupported parameter: 'reasoning_effort'",
/// "Unsupported value: 'none' … reasoning.effort").
pub(crate) fn rejects_reasoning(err: &ModelError) -> bool {
    if err.kind != ErrorKind::InvalidRequest {
        return false;
    }
    let m = err.message.to_lowercase();
    [
        "reasoning",
        "effort",
        "unsupported parameter",
        "unsupported_parameter",
    ]
    .iter()
    .any(|w| m.contains(w))
}

/// A change to a request body after the provider rejected a field the adapter set (spec:
/// model-providers, "Rejected reasoning field" and "Rejected sampling parameters").
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum Fix {
    /// Omit this top-level field.
    Drop(&'static str),
    /// Send the value under another name (`max_tokens` → `max_completion_tokens`).
    Rename(&'static str, &'static str),
}

impl Fix {
    /// The body field this fix touches.
    pub(crate) fn field(&self) -> &'static str {
        match self {
            Fix::Drop(f) | Fix::Rename(f, _) => f,
        }
    }

    pub(crate) fn apply(&self, body: &mut Value) {
        let Value::Object(b) = body else { return };
        match self {
            Fix::Drop(f) => {
                b.remove(*f);
            }
            Fix::Rename(from, to) => {
                if let Some(v) = b.remove(*from) {
                    b.insert((*to).to_string(), v);
                }
            }
        }
    }
}

/// The fix for an `invalid_request` error that rejects one of the optional fields the adapter
/// put into `body` (never one set through `extra`, which is the caller's explicit choice):
/// a token limit under its old chat-completions name, `top_p`, `temperature`, stop sequences,
/// then the reasoning field. `None` when the error is about something else.
pub(crate) fn rejected_field(
    err: &ModelError,
    kind: ProtocolKind,
    body: &Value,
    extra: &Map<String, Value>,
) -> Option<Fix> {
    if err.kind != ErrorKind::InvalidRequest {
        return None;
    }
    let m = err.message.to_lowercase();
    let has = |f: &str| body.get(f).is_some() && !extra.contains_key(f);
    if kind == ProtocolKind::ChatCompletions
        && has("max_tokens")
        && m.contains("max_completion_tokens")
    {
        return Some(Fix::Rename("max_tokens", "max_completion_tokens"));
    }
    for f in ["top_p", "temperature", "stop_sequences", "stop"] {
        let word = if f == "stop_sequences" { "stop" } else { f };
        if has(f) && m.contains(word) {
            return Some(Fix::Drop(f));
        }
    }
    match reasoning_field(kind) {
        Some(f) if has(f) && rejects_reasoning(err) => Some(Fix::Drop(f)),
        _ => None,
    }
}

/// Merge `extra` into the top level of a request body (extra wins).
pub(crate) fn merge_extra(body: &mut Value, extra: &Map<String, Value>) {
    if let Value::Object(map) = body {
        for (k, v) in extra {
            map.insert(k.clone(), v.clone());
        }
    }
}

/// Whether a schema can be sent with OpenAI-style `strict: true` (which rejects schemas whose
/// objects allow extra properties). Otherwise the schema is sent non-strict; the client validates
/// the answer either way.
pub(crate) fn strict_compatible(schema: &Value) -> bool {
    schema.get("additionalProperties") == Some(&Value::Bool(false))
}

/// Parse complete tool-call arguments. Empty means `{}`.
pub(crate) fn parse_args(name: &str, raw: &str) -> Result<Value, ModelError> {
    if raw.trim().is_empty() {
        return Ok(Value::Object(Map::new()));
    }
    serde_json::from_str(raw).map_err(|e| {
        ModelError::invalid_output(
            format!("tool `{name}` arguments are not valid JSON: {e}"),
            raw,
        )
    })
}

pub(crate) fn stream_ended_early() -> Event {
    Event::Error(ModelError::new(
        ErrorKind::Network,
        "stream ended before the response was complete",
    ))
}

fn looks_like_context_length(code: &str, message: &str) -> bool {
    let m = message.to_lowercase();
    code == "context_length_exceeded"
        || [
            "context length",
            "context window",
            "maximum context",
            "prompt is too long",
            "input token length too long",
            "token limit",
            "too many tokens",
        ]
        .iter()
        .any(|p| m.contains(p))
}

fn looks_like_billing(code: &str) -> bool {
    [
        "insufficient_quota",
        "exceeded_current_quota_error",
        "billing_error",
        "insufficient_credits",
        "payment_required",
    ]
    .contains(&code)
}

/// `error.{code,type,message}` from a JSON error body of any of our protocols.
pub(crate) fn error_fields(v: &Value) -> (String, String) {
    let err = v.get("error").unwrap_or(v);
    let field = |k: &str| match err.get(k) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    };
    let code = [field("code"), field("type")]
        .into_iter()
        .find(|s| !s.is_empty())
        .unwrap_or_default();
    let mut message = field("message");
    if message.is_empty() {
        message = err.to_string();
    }
    (code, message)
}

/// Class of an error reported by code (inside a stream, or a body with an unhelpful status).
pub(crate) fn classify_code(code: &str, message: &str) -> ErrorKind {
    if looks_like_context_length(code, message) {
        return ErrorKind::ContextLength;
    }
    if looks_like_billing(code) {
        return ErrorKind::Billing;
    }
    if let Ok(status) = code.parse::<u16>() {
        return classify_status(status);
    }
    match code {
        "authentication_error"
        | "invalid_authentication_error"
        | "incorrect_api_key_error"
        | "invalid_api_key"
        | "permission_error"
        | "permission_denied_error" => ErrorKind::Auth,
        c if c.contains("rate_limit") || c == "engine_overloaded_error" => ErrorKind::RateLimit,
        "invalid_request_error" | "not_found_error" | "invalid_prompt" | "request_too_large" => {
            ErrorKind::InvalidRequest
        }
        _ => ErrorKind::Server,
    }
}

fn classify_status(status: u16) -> ErrorKind {
    match status {
        401 | 403 => ErrorKind::Auth,
        402 => ErrorKind::Billing,
        408 => ErrorKind::Timeout,
        429 => ErrorKind::RateLimit,
        400..=499 => ErrorKind::InvalidRequest,
        _ => ErrorKind::Server,
    }
}

/// `retry-after` (seconds) or `retry-after-ms`.
pub(crate) fn retry_after(headers: &HeaderMap) -> Option<Duration> {
    let get = |k: &str| headers.get(k)?.to_str().ok()?.trim().parse::<f64>().ok();
    if let Some(ms) = get("retry-after-ms") {
        return Some(Duration::from_secs_f64(ms.max(0.0) / 1000.0));
    }
    get("retry-after").map(|s| Duration::from_secs_f64(s.max(0.0)))
}

/// Shared classification of non-success HTTP responses for all three protocols.
pub fn classify_http(status: u16, headers: &HeaderMap, body: &str) -> ModelError {
    let (code, message) = match serde_json::from_str::<Value>(body) {
        Ok(v) => error_fields(&v),
        Err(_) => (String::new(), body.chars().take(500).collect()),
    };
    let mut kind = classify_status(status);
    if looks_like_billing(&code) {
        kind = ErrorKind::Billing;
    } else if matches!(status, 400 | 413) && looks_like_context_length(&code, &message) {
        kind = ErrorKind::ContextLength;
    }
    let text = if code.is_empty() {
        format!("HTTP {status}: {message}")
    } else {
        format!("HTTP {status} ({code}): {message}")
    };
    let e = ModelError::new(kind, text);
    if kind == ErrorKind::RateLimit {
        e.with_retry_after(retry_after(headers))
    } else {
        e
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn classify(status: u16, body: &str) -> ErrorKind {
        classify_http(status, &HeaderMap::new(), body).kind
    }

    #[test]
    fn http_classes() {
        assert_eq!(classify(401, "{}"), ErrorKind::Auth);
        assert_eq!(classify(402, "{}"), ErrorKind::Billing);
        assert_eq!(
            classify(
                429,
                r#"{"error":{"code":"insufficient_quota","message":"x"}}"#
            ),
            ErrorKind::Billing
        );
        assert_eq!(classify(429, "{}"), ErrorKind::RateLimit);
        assert_eq!(classify(400, "{}"), ErrorKind::InvalidRequest);
        assert_eq!(classify(529, "{}"), ErrorKind::Server);
        assert_eq!(classify(503, "<html>"), ErrorKind::Server);
        assert_eq!(classify(408, "{}"), ErrorKind::Timeout);
    }

    #[test]
    fn retry_after_header() {
        let mut h = HeaderMap::new();
        h.insert("retry-after", "2".parse().unwrap());
        let e = classify_http(429, &h, "{}");
        assert_eq!(e.retry_after, Some(Duration::from_secs(2)));
        h.insert("retry-after-ms", "250".parse().unwrap());
        assert_eq!(retry_after(&h), Some(Duration::from_millis(250)));
    }

    #[test]
    fn stream_error_codes() {
        assert_eq!(classify_code("502", "upstream"), ErrorKind::Server);
        assert_eq!(classify_code("overloaded_error", "x"), ErrorKind::Server);
        assert_eq!(classify_code("rate_limit_error", "x"), ErrorKind::RateLimit);
        assert_eq!(
            classify_code("invalid_request_error", "prompt is too long: 300000 tokens"),
            ErrorKind::ContextLength
        );
        assert_eq!(classify_code("402", "no credits"), ErrorKind::Billing);
    }
}
