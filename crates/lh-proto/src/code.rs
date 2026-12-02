//! Code tasks through the Codex app-server (change add-codex-executor): `/v1/code/jobs`.

use serde::{Deserialize, Serialize};

/// `POST /v1/code/jobs`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewCodeJob {
    /// Project id or name (a `code` project).
    pub workspace: String,
    pub task: String,
    /// A Codex model (`gpt-…`) or a routing address (`chatgpt/<model>`, `auto`, `class:deep`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Read-only sandbox: Codex may look but not change files.
    #[serde(default)]
    pub read_only: bool,
}

/// One thing that happened in a job.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodeEvent {
    pub seq: u64,
    /// `status`, `message` (agent text, streamed), `command`, `file_change`, `approval`,
    /// `diff`, `error`.
    pub kind: String,
    pub text: String,
}

/// An approval Codex is waiting for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodeApproval {
    pub id: String,
    /// `command` or `file_change`.
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// A code task and its progress.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CodeJob {
    pub id: String,
    pub workspace_id: String,
    pub workspace_name: String,
    pub path: String,
    pub task: String,
    /// `starting`, `running`, `waiting_approval`, `completed`, `failed`, `interrupted`.
    pub status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Codex sandbox: `workspace-write` or `read-only`.
    pub sandbox: String,
    /// Codex approval policy (`on-request`).
    pub approval_policy: String,
    pub network: bool,
    /// `siwc` (Little Helper's ChatGPT sign-in) or `codex` (Codex's own login).
    pub auth: String,
    pub created_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finished_at: Option<String>,
    pub events: Vec<CodeEvent>,
    pub approvals: Vec<CodeApproval>,
    /// The agent's final message.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// Unified diff of the turn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diff: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_tokens: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_tokens: Option<u64>,
}

/// `GET /v1/code/jobs`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CodeJobList {
    pub jobs: Vec<CodeJob>,
}

/// `POST /v1/code/jobs/{id}/approvals/{approval}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodeDecision {
    /// `accept`, `accept_for_session`, `decline` or `cancel`.
    pub decision: String,
}
