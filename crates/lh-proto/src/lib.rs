//! Wire types of the Little Helper HTTP API (version [`API_VERSION`]).

use serde::{Deserialize, Serialize};

/// Integer API version; bumped on incompatible changes.
pub const API_VERSION: u32 = 1;

/// Default daemon address (loopback only until remote access gets auth).
pub const DEFAULT_LISTEN: &str = "127.0.0.1:38470";

/// `GET /v1/health` response.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Health {
    pub status: String,
    pub version: String,
    pub api: u32,
    pub os: String,
    pub uptime_s: u64,
}

/// Error body for every non-2xx response: `{ "error": { "code", "message" } }`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ApiError {
    pub error: ApiErrorBody,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ApiErrorBody {
    pub code: String,
    pub message: String,
}

impl ApiError {
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        ApiError {
            error: ApiErrorBody {
                code: code.into(),
                message: message.into(),
            },
        }
    }
}

/// File in the data directory holding the local API token (spec: daemon-auth).
pub const API_TOKEN_FILE: &str = "api-token";

/// Environment variable that overrides the token file for clients.
pub const API_TOKEN_ENV: &str = "LH_API_TOKEN";

/// Thread status (spec: threads).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThreadStatus {
    Idle,
    Running,
}

impl ThreadStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            ThreadStatus::Idle => "idle",
            ThreadStatus::Running => "running",
        }
    }
}

/// A conversation. Timestamps are RFC 3339 UTC with microseconds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Thread {
    pub id: String,
    pub title: Option<String>,
    pub status: ThreadStatus,
    pub created_at: String,
    pub updated_at: String,
}

/// `POST /v1/threads` body.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct CreateThread {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
}

/// `GET /v1/threads` response, newest update first.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ThreadList {
    pub threads: Vec<Thread>,
}

/// `POST /v1/threads/{id}/messages` body.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PostMessage {
    pub text: String,
    /// Model address `<provider>/<model>`; the `default_model` setting when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
}

/// `POST /v1/threads/{id}/messages` response (sent before the answer).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MessagePosted {
    pub thread_id: String,
    /// Sequence number of the appended `user_message`.
    pub seq: u64,
}

/// `POST /v1/threads/{id}/stop` response.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Stopped {
    /// Whether a running turn was cancelled.
    pub stopped: bool,
}

/// Token usage reported by the model.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenUsage {
    pub input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
}

/// Committed journal event payload, tagged by `type`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum EventKind {
    UserMessage {
        text: String,
    },
    TurnStarted {
        turn_id: String,
        model: String,
        /// Seq of the `user_message` this turn answers.
        user_seq: u64,
    },
    AssistantMessage {
        turn_id: String,
        text: String,
        /// True when the turn was stopped or failed before the answer completed.
        #[serde(default)]
        partial: bool,
    },
    TurnFinished {
        turn_id: String,
        stop_reason: String,
        usage: TokenUsage,
    },
    TurnFailed {
        turn_id: String,
        /// Error class (`auth`, `rate_limit`, …, or `interrupted` after a daemon restart).
        class: String,
        message: String,
    },
    TurnStopped {
        turn_id: String,
    },
}

impl EventKind {
    /// The `type` tag.
    pub fn type_name(&self) -> &'static str {
        match self {
            EventKind::UserMessage { .. } => "user_message",
            EventKind::TurnStarted { .. } => "turn_started",
            EventKind::AssistantMessage { .. } => "assistant_message",
            EventKind::TurnFinished { .. } => "turn_finished",
            EventKind::TurnFailed { .. } => "turn_failed",
            EventKind::TurnStopped { .. } => "turn_stopped",
        }
    }

    /// The turn this event belongs to (none for `user_message`).
    pub fn turn_id(&self) -> Option<&str> {
        match self {
            EventKind::UserMessage { .. } => None,
            EventKind::TurnStarted { turn_id, .. }
            | EventKind::AssistantMessage { turn_id, .. }
            | EventKind::TurnFinished { turn_id, .. }
            | EventKind::TurnFailed { turn_id, .. }
            | EventKind::TurnStopped { turn_id } => Some(turn_id),
        }
    }
}

/// One committed event of a thread journal.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ThreadEvent {
    pub seq: u64,
    pub ts: String,
    #[serde(flatten)]
    pub kind: EventKind,
}

/// `GET /v1/threads/{id}/events` response.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EventList {
    pub events: Vec<ThreadEvent>,
}

/// Ephemeral SSE `text_delta` payload (never stored).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextDelta {
    pub turn_id: String,
    pub text: String,
}

/// SSE event name of [`TextDelta`].
pub const TEXT_DELTA: &str = "text_delta";

/// Result of one environment check (`lh doctor`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CheckStatus {
    Ok,
    Warn,
    Fail,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Check {
    pub id: String,
    pub status: CheckStatus,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DoctorReport {
    pub checks: Vec<Check>,
    pub ok: bool,
}

impl DoctorReport {
    pub fn new(checks: Vec<Check>) -> Self {
        let ok = checks.iter().all(|c| c.status != CheckStatus::Fail);
        DoctorReport { checks, ok }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_body_shape() {
        let v = serde_json::to_value(ApiError::new("not_found", "no route")).unwrap();
        assert_eq!(v["error"]["code"], "not_found");
    }

    #[test]
    fn event_wire_shape() {
        let e = ThreadEvent {
            seq: 3,
            ts: "2026-12-01T00:00:00.000000Z".into(),
            kind: EventKind::AssistantMessage {
                turn_id: "t".into(),
                text: "При".into(),
                partial: true,
            },
        };
        let v = serde_json::to_value(&e).unwrap();
        assert_eq!(v["type"], "assistant_message");
        assert_eq!(v["seq"], 3);
        assert_eq!(v["partial"], true);
        assert_eq!(serde_json::from_value::<ThreadEvent>(v).unwrap(), e);
    }

    #[test]
    fn report_ok_only_without_fail() {
        let c = |s| Check {
            id: "x".into(),
            status: s,
            message: String::new(),
        };
        assert!(DoctorReport::new(vec![c(CheckStatus::Ok), c(CheckStatus::Warn)]).ok);
        assert!(!DoctorReport::new(vec![c(CheckStatus::Ok), c(CheckStatus::Fail)]).ok);
        assert_eq!(serde_json::to_value(CheckStatus::Warn).unwrap(), "warn");
    }
}
