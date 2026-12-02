//! Model routing API types (change add-model-routing): `/v1/routing`, `/v1/route/explain`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// `<config>/policy.yaml`. Every field is optional; without the file only the built-in rules
/// apply (subscription key terms, project privacy, explicit models).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct RoutingPolicy {
    /// Model chains per class (`fast`, `default`, `deep`, `private`), best first:
    /// `{deep: [chatgpt/gpt-6-luna, kimi/kimi-k3.1-pro]}`.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub classes: BTreeMap<String, Vec<String>>,
    /// Class per task kind (`chat`, `code`, `brief`, `clarify`, `extract`, `temporal`, `review`,
    /// `goals`, `background`); unset kinds use the built-in table.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub tasks: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "Budget::is_empty")]
    pub budget: Budget,
    /// Use terms per provider id or subscription kind (`kimi-code`, `chatgpt`): `interactive`
    /// (only turns the user is in), `agent` (also work the user started, such as code tasks) or
    /// `any` (also scheduled background jobs).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub keys: BTreeMap<String, String>,
}

/// Spending limits in USD, from `usage.prices` and the journal (`/v1/usage`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Budget {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub daily_usd: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub monthly_usd: Option<f64>,
    /// `downgrade` (default: priced models are skipped, a cheaper class is used) or `block`
    /// (priced models fail with a budget error).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on_exceeded: Option<String>,
}

impl Budget {
    pub fn is_empty(&self) -> bool {
        self.daily_usd.is_none() && self.monthly_usd.is_none() && self.on_exceeded.is_none()
    }
}

/// Spending so far, local days.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Spend {
    pub today_usd: f64,
    pub month_usd: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub daily_limit_usd: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub monthly_limit_usd: Option<f64>,
    /// A limit is reached.
    pub exceeded: bool,
    /// Models used without a price (their spend is unknown).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unpriced: Vec<String>,
}

/// One rule the router applied.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RouteStep {
    /// `request`, `project`, `task`, `privacy`, `terms`, `available`, `budget`, `fallback`.
    pub rule: String,
    pub detail: String,
}

/// The router's choice for one model call.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RouteDecision {
    /// The model to call; `None` when no model may be used.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// What was asked for: a model, `auto` or `class:<c>`.
    pub requested: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub class: Option<String>,
    pub task: String,
    /// `interactive`, `agent` or `background`.
    pub origin: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace: Option<String>,
    pub steps: Vec<RouteStep>,
    /// A cheaper, local or other model than asked for was chosen.
    pub downgraded: bool,
    /// Text for the user when downgraded or refused.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notice: Option<String>,
    /// RFC 3339 time of the decision (recent list only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<String>,
}

/// `POST /v1/route/explain`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExplainRequest {
    /// A task kind (`chat`, `code`, …) or a free-text task to classify.
    pub task: String,
    /// `interactive` (default), `agent` or `background`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<String>,
    /// Project id or name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace: Option<String>,
    /// A model, `auto` (default) or `class:<c>`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
}

/// `GET /v1/routing`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RoutingView {
    pub file: String,
    /// `policy.yaml` exists.
    pub configured: bool,
    pub policy: RoutingPolicy,
    /// The class table in effect (built-in defaults filled in).
    pub task_classes: BTreeMap<String, String>,
    /// Use terms in effect per subscription kind and configured provider.
    pub key_terms: BTreeMap<String, String>,
    pub spend: Spend,
    /// Latest decisions, newest first (at most 50).
    pub recent: Vec<RouteDecision>,
}
