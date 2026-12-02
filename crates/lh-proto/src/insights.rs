//! Usage, activity and permissions wire types (spec: daemon-insights).

use serde::{Deserialize, Serialize};

use crate::Risk;

/// Tokens, finished turns and cost of one group (a model, a day or everything).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct UsageTotals {
    pub turns: u64,
    pub input_tokens: u64,
    pub output_tokens: u64,
    /// USD of the priced turns; `None` when nothing in the group was priced.
    pub cost_usd: Option<f64>,
}

/// Usage of one model address (`provider/model`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelUsage {
    pub model: String,
    #[serde(flatten)]
    pub totals: UsageTotals,
}

/// Usage of one local day (`YYYY-MM-DD` in the daemon's time zone).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DayUsage {
    pub date: String,
    #[serde(flatten)]
    pub totals: UsageTotals,
}

/// `GET /v1/usage?days=` response.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UsageReport {
    pub days: u32,
    /// First day of the window (local date).
    pub from: String,
    /// Today (local date).
    pub to: String,
    /// Most tokens first.
    pub models: Vec<ModelUsage>,
    /// Days with usage, oldest first.
    pub per_day: Vec<DayUsage>,
    pub total: UsageTotals,
    /// Models with usage but no entry in `usage.prices`.
    pub unpriced: Vec<String>,
}

/// One turn in `GET /v1/activity`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TurnSummary {
    pub thread_id: String,
    #[serde(default)]
    pub thread_title: Option<String>,
    pub turn_id: String,
    pub model: String,
    pub started_at: String,
    #[serde(default)]
    pub finished_at: Option<String>,
    /// `running`, `finished`, `failed`, `stopped` or `interrupted`.
    pub status: String,
    /// Error class of a failed turn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_class: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub tool_calls: u32,
    pub approvals: u32,
    #[serde(default)]
    pub input_tokens: Option<u64>,
    #[serde(default)]
    pub output_tokens: Option<u64>,
    #[serde(default)]
    pub cost_usd: Option<f64>,
}

/// `GET /v1/activity?limit=` response, newest first.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct ActivityList {
    pub turns: Vec<TurnSummary>,
}

/// A registered tool and how it is approved.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolPermission {
    pub name: String,
    pub risk: Risk,
    /// Asks on every call, even after `allow_thread`.
    pub always_ask: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub module: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part: Option<String>,
    /// Offered to the model now (its module and part are on).
    pub active: bool,
}

/// An `allow_thread` in force.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ThreadGrant {
    pub thread_id: String,
    #[serde(default)]
    pub thread_title: Option<String>,
    pub tool: String,
    /// Time of the `approval_resolved` event that granted it.
    pub granted_at: String,
    pub seq: u64,
}

/// `GET /v1/permissions` response.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct PermissionsView {
    pub tools: Vec<ToolPermission>,
    /// Newest first.
    pub grants: Vec<ThreadGrant>,
}

/// `POST /v1/threads/{id}/grants/{tool}/revoke` response.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GrantRevoked {
    pub thread_id: String,
    pub tool: String,
    /// Seq of the `grant_revoked` event.
    pub seq: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_usage_is_flat() {
        let m = ModelUsage {
            model: "fake/a".into(),
            totals: UsageTotals {
                turns: 1,
                input_tokens: 2,
                output_tokens: 3,
                cost_usd: None,
            },
        };
        assert_eq!(
            serde_json::to_value(&m).unwrap(),
            serde_json::json!({"model": "fake/a", "turns": 1, "input_tokens": 2, "output_tokens": 3, "cost_usd": null})
        );
    }
}
