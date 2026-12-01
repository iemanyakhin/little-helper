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
