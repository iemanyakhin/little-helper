//! Uniform error classes across providers (spec: model-providers, "Error classes").

use std::fmt;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ErrorKind {
    Auth,
    /// Out of credits or over a spending limit (e.g. HTTP 402). Never retried.
    Billing,
    RateLimit,
    ContextLength,
    InvalidRequest,
    InvalidOutput,
    Server,
    Network,
    Timeout,
    /// The model got stuck repeating the same short text (e.g. `000…`); the stream was cut.
    DegenerateOutput,
}

impl ErrorKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ErrorKind::Auth => "auth",
            ErrorKind::Billing => "billing",
            ErrorKind::RateLimit => "rate_limit",
            ErrorKind::ContextLength => "context_length",
            ErrorKind::InvalidRequest => "invalid_request",
            ErrorKind::InvalidOutput => "invalid_output",
            ErrorKind::Server => "server",
            ErrorKind::Network => "network",
            ErrorKind::Timeout => "timeout",
            ErrorKind::DegenerateOutput => "degenerate_output",
        }
    }

    /// Classes the client retries (before the first event only).
    pub fn is_retryable(self) -> bool {
        matches!(
            self,
            ErrorKind::RateLimit | ErrorKind::Server | ErrorKind::Network | ErrorKind::Timeout
        )
    }
}

impl fmt::Display for ErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A classified failure. `message` never contains an API key (see [`ModelError::redact`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelError {
    pub kind: ErrorKind,
    pub message: String,
    /// Server-requested wait (`retry-after`), for `rate_limit`.
    pub retry_after: Option<Duration>,
    /// Raw model output, for `invalid_output`.
    pub raw: Option<String>,
    /// Never retry, even when the class is retryable (e.g. a ChatGPT plan usage limit).
    pub no_retry: bool,
}

impl ModelError {
    pub fn new(kind: ErrorKind, message: impl Into<String>) -> ModelError {
        ModelError {
            kind,
            message: message.into(),
            retry_after: None,
            raw: None,
            no_retry: false,
        }
    }

    pub fn invalid_output(message: impl Into<String>, raw: impl Into<String>) -> ModelError {
        ModelError {
            raw: Some(raw.into()),
            ..ModelError::new(ErrorKind::InvalidOutput, message)
        }
    }

    /// Mark as final: the client does not retry it.
    pub fn no_retry(mut self) -> ModelError {
        self.no_retry = true;
        self
    }

    /// Whether the client may retry this error (before any event was emitted).
    pub fn is_retryable(&self) -> bool {
        self.kind.is_retryable() && !self.no_retry
    }

    pub fn with_retry_after(mut self, d: Option<Duration>) -> ModelError {
        self.retry_after = d;
        self
    }

    /// Replace every occurrence of `secret` in the message and raw text with `***`.
    pub fn redact(mut self, secret: &str) -> ModelError {
        if secret.is_empty() {
            return self;
        }
        self.message = self.message.replace(secret, "***");
        if let Some(raw) = &mut self.raw {
            *raw = raw.replace(secret, "***");
        }
        self
    }
}

impl fmt::Display for ModelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.kind, self.message)
    }
}

impl std::error::Error for ModelError {}
