//! Wire types of the Little Helper HTTP API (version [`API_VERSION`]).

use serde::{Deserialize, Serialize};

pub mod auth;
pub mod brief;
pub mod calendar;
pub mod code;
pub mod compat;
pub mod composer;
pub mod files;
pub mod goals;
pub mod inbox;
pub mod insights;
pub mod lists;
pub mod mcp;
pub mod people;
pub mod plan;
pub mod reminders;
pub mod review;
pub mod routing;
pub mod search;
pub mod secrets;
pub mod skills;
pub mod speech;
pub mod sse;
pub mod tasks;
pub mod telegram;
pub mod voice;
pub mod workspaces;

pub use composer::*;
pub use inbox::*;
pub use insights::*;
pub use lists::*;
pub use tasks::*;

/// Integer API version; bumped on incompatible changes. 2: `/v1/health` lists `features`
/// (spec: daemon-health, "Feature list").
pub const API_VERSION: u32 = 2;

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
    /// Feature groups the daemon serves ([`compat::FEATURES`]); absent before API 2.
    #[serde(default)]
    pub features: Vec<String>,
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
    /// A turn is running but waits for the user to resolve a tool approval.
    WaitingApproval,
}

impl ThreadStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            ThreadStatus::Idle => "idle",
            ThreadStatus::Running => "running",
            ThreadStatus::WaitingApproval => "waiting_approval",
        }
    }

    pub fn parse(s: &str) -> Option<ThreadStatus> {
        Some(match s {
            "idle" => ThreadStatus::Idle,
            "running" => ThreadStatus::Running,
            "waiting_approval" => ThreadStatus::WaitingApproval,
            _ => return None,
        })
    }
}

/// Risk class of a tool (spec: agent-loop). `write` and `external` calls need approval.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Risk {
    /// Only reads data; runs without asking.
    Read,
    /// Changes the user's data.
    Write,
    /// Reaches the outside world (sends, posts, pays).
    External,
}

impl Risk {
    pub fn as_str(self) -> &'static str {
        match self {
            Risk::Read => "read",
            Risk::Write => "write",
            Risk::External => "external",
        }
    }
}

/// The user's answer to an approval request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Decision {
    Allow,
    Deny,
    /// Allow this call and later calls of the same tool in this thread.
    AllowThread,
    /// Allow this call and later calls of the same tool in every conversation of the thread's
    /// project (change undoable-actions); a thread without a project treats it as
    /// `allow_thread`.
    AllowProject,
}

impl Decision {
    pub fn as_str(self) -> &'static str {
        match self {
            Decision::Allow => "allow",
            Decision::Deny => "deny",
            Decision::AllowThread => "allow_thread",
            Decision::AllowProject => "allow_project",
        }
    }

    /// `allow`, `deny`, `allow_thread` (or `allow-thread`), `allow_project` (or
    /// `allow-project`).
    pub fn parse(s: &str) -> Option<Decision> {
        Some(match s {
            "allow" => Decision::Allow,
            "deny" => Decision::Deny,
            "allow_thread" | "allow-thread" => Decision::AllowThread,
            "allow_project" | "allow-project" => Decision::AllowProject,
            _ => return None,
        })
    }
}

/// `POST /v1/threads/{id}/approvals/{call_id}` body.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResolveApproval {
    pub decision: Decision,
}

/// `POST /v1/threads/{id}/approvals/{call_id}` response.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ApprovalResolved {
    pub call_id: String,
    pub decision: Decision,
}

/// A conversation. Timestamps are RFC 3339 UTC with microseconds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Thread {
    pub id: String,
    pub title: Option<String>,
    pub status: ThreadStatus,
    pub created_at: String,
    pub updated_at: String,
    /// Task project (outcome) the thread is linked to (spec: composer-context).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_id: Option<String>,
    /// Outcome of that project, for display.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    /// Model used when a message names none (set by `/model`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Workspace project the thread is linked to directly (spec: workspace-links).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace_id: Option<String>,
    /// Name of that workspace project, for display.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace: Option<String>,
    /// Pinned to the top of the list (spec: thread-organization).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pinned: bool,
    /// When the thread was archived; archived threads leave the default list.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archived_at: Option<String>,
    /// When the thread was deleted (restorable until it is purged).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deleted_at: Option<String>,
    /// Where the thread came from when not a client: `telegram` for the bot's day threads.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// Model of the latest turn (the thread's model may be unset).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_model: Option<String>,
    /// A search hit's text around the match (`GET /v1/threads?q=`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snippet: Option<String>,
}

/// Thread source of the Telegram chat's day threads.
pub const THREAD_SOURCE_TELEGRAM: &str = "telegram";

/// `GET /v1/threads` query (spec: thread-organization, "Listing with filters"). Without
/// parameters: threads that are neither archived nor deleted.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ThreadQuery {
    /// Workspace project id, or `none` for threads without a project.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    /// Only archived threads.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub archived: bool,
    /// Only deleted threads that are not purged yet.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub deleted: bool,
    /// Words to find in the title or the messages (case-insensitive; every word must match).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub q: Option<String>,
}

/// Value of [`ThreadQuery::project`] for threads without a project.
pub const NO_PROJECT: &str = "none";

/// `DELETE /v1/threads/{id}` response: restorable until `purge_at`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ThreadDeleted {
    pub id: String,
    pub deleted_at: String,
    pub purge_at: String,
}

/// SSE event name of `GET /v1/threads/changes` (data: [`ThreadsChanged`]).
pub const THREADS_CHANGED: &str = "threads_changed";

/// SSE data of [`THREADS_CHANGED`]: something in the thread list changed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ThreadsChanged {
    /// Bumped on every change.
    pub version: u64,
    /// The thread that changed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thread_id: Option<String>,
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
    /// The user asked to use this tool for the message (approval rules unchanged).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_hint: Option<String>,
    /// Context the daemon resolves and attaches (at most [`MAX_CONTEXT_REFS`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub context_refs: Vec<ContextRef>,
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
        /// Tool the user asked to use (spec: composer-context).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tool_hint: Option<String>,
        /// References the user attached.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        context_refs: Vec<ContextRef>,
        /// The references resolved by the daemon when the message was posted (bounded).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        context: Option<String>,
        /// `context` holds a private memory fact (sent only to local models).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        context_private: bool,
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
    /// The model asked for a tool call (arguments as given by the model).
    ToolCall {
        turn_id: String,
        call_id: String,
        tool: String,
        args: serde_json::Value,
    },
    /// The result of a tool call as stored for the model (at most 32 KiB of `content`).
    ToolResult {
        turn_id: String,
        call_id: String,
        tool: String,
        content: String,
        #[serde(default)]
        is_error: bool,
        #[serde(default)]
        duration_ms: u64,
        /// The output comes from outside the user and is passed to the model as data.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        untrusted: bool,
        /// Size in bytes of the original output when `content` was truncated.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        original_bytes: Option<u64>,
    },
    /// A `write`/`external` call waits for the user.
    ApprovalRequested {
        turn_id: String,
        call_id: String,
        tool: String,
        args: serde_json::Value,
        risk: Risk,
        /// What the call will do, for the user: a unified diff for file writes, the exact
        /// command, working folder and network setting for shell commands.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        details: Option<String>,
        /// Why the user is asked although the call would otherwise not ask (localized): the
        /// untrusted-content rule overriding `allow_thread`, or a project policy.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
        /// Several calls of one model step asked together (change undoable-actions): the app
        /// shows them as one card with «Разрешить все (n)».
        #[serde(default, skip_serializing_if = "Option::is_none")]
        batch: Option<Box<ApprovalBatch>>,
        /// Name of the thread's project when `allow_project` is offered.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        project: Option<String>,
    },
    ApprovalResolved {
        turn_id: String,
        call_id: String,
        tool: String,
        decision: Decision,
    },
    /// The `user_message` with seq `user_seq` was delivered into this running turn.
    SteerApplied {
        turn_id: String,
        user_seq: u64,
    },
    /// The remembered facts sent with the turn's model call (spec: memory-retrieval,
    /// "Transparency event"): journaled before the first call that carries facts and again
    /// when a later call of the turn carries another set.
    MemoryContext {
        turn_id: String,
        fact_ids: Vec<String>,
    },
    /// A weekday/date pair in the answer did not match and was corrected before the answer
    /// was committed (spec: temporal, "Answer post-check"): `original` → `fixed` fragment.
    TemporalFix {
        turn_id: String,
        original: String,
        fixed: String,
    },
    /// The user revoked `allow_thread` for `tool` in this thread (spec: agent-loop,
    /// "Revoking a thread-wide approval"): its next call asks again.
    GrantRevoked {
        tool: String,
    },
    /// A call that changed the user's data without asking, or after an approval, finished
    /// (change undoable-actions): a localized one-line `summary` («Добавил задачу „…“») and,
    /// while it can be undone, the undo entry and when it expires.
    ActionDone {
        turn_id: String,
        call_id: String,
        tool: String,
        summary: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        undo_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        expires_at: Option<String>,
    },
    /// The user undid an action (`POST /v1/undo/{id}`).
    ActionUndone {
        undo_id: String,
        call_id: String,
        summary: String,
    },
}

/// Calls asked together in one card: an id shared by the batch and its size.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApprovalBatch {
    pub id: String,
    pub size: u32,
}

/// One undoable action (`GET /v1/undo`, change undoable-actions).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UndoEntry {
    pub id: String,
    pub thread_id: String,
    pub turn_id: String,
    pub call_id: String,
    pub tool: String,
    pub summary: String,
    pub created_at: String,
    pub expires_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub undone_at: Option<String>,
}

/// `GET /v1/undo` response.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UndoList {
    pub entries: Vec<UndoEntry>,
}

/// A tool allowed in every conversation of a project (`allow_project`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectGrant {
    pub workspace_id: String,
    pub tool: String,
    pub granted_at: String,
}

/// `GET /v1/workspaces/{id}/grants` response.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectGrants {
    pub grants: Vec<ProjectGrant>,
}

impl EventKind {
    /// A plain `user_message` (no tool hint, no context).
    pub fn user(text: impl Into<String>) -> EventKind {
        EventKind::UserMessage {
            text: text.into(),
            tool_hint: None,
            context_refs: Vec::new(),
            context: None,
            context_private: false,
        }
    }

    /// The `type` tag.
    pub fn type_name(&self) -> &'static str {
        match self {
            EventKind::UserMessage { .. } => "user_message",
            EventKind::TurnStarted { .. } => "turn_started",
            EventKind::AssistantMessage { .. } => "assistant_message",
            EventKind::TurnFinished { .. } => "turn_finished",
            EventKind::TurnFailed { .. } => "turn_failed",
            EventKind::TurnStopped { .. } => "turn_stopped",
            EventKind::ToolCall { .. } => "tool_call",
            EventKind::ToolResult { .. } => "tool_result",
            EventKind::ApprovalRequested { .. } => "approval_requested",
            EventKind::ApprovalResolved { .. } => "approval_resolved",
            EventKind::SteerApplied { .. } => "steer_applied",
            EventKind::MemoryContext { .. } => "memory_context",
            EventKind::TemporalFix { .. } => "temporal_fix",
            EventKind::GrantRevoked { .. } => "grant_revoked",
            EventKind::ActionDone { .. } => "action_done",
            EventKind::ActionUndone { .. } => "action_undone",
        }
    }

    /// The turn this event belongs to (none for `user_message`).
    pub fn turn_id(&self) -> Option<&str> {
        match self {
            EventKind::UserMessage { .. }
            | EventKind::GrantRevoked { .. }
            | EventKind::ActionUndone { .. } => None,
            EventKind::TurnStarted { turn_id, .. }
            | EventKind::AssistantMessage { turn_id, .. }
            | EventKind::TurnFinished { turn_id, .. }
            | EventKind::TurnFailed { turn_id, .. }
            | EventKind::TurnStopped { turn_id }
            | EventKind::ToolCall { turn_id, .. }
            | EventKind::ToolResult { turn_id, .. }
            | EventKind::ApprovalRequested { turn_id, .. }
            | EventKind::ApprovalResolved { turn_id, .. }
            | EventKind::SteerApplied { turn_id, .. }
            | EventKind::MemoryContext { turn_id, .. }
            | EventKind::TemporalFix { turn_id, .. }
            | EventKind::ActionDone { turn_id, .. } => Some(turn_id),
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

/// Credential state of a provider (spec: daemon-models). Never carries the key itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeyState {
    /// A static key is stored.
    Ok,
    /// A static key is needed but not stored (or cannot be read).
    Missing,
    /// The provider needs no key (local models).
    NotNeeded,
    /// OAuth provider with a signed-in account.
    SignedIn,
    /// OAuth provider without a usable sign-in.
    SignedOut,
}

/// A model of a provider's account catalog (e.g. the ChatGPT plan's visible models).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CatalogEntry {
    pub id: String,
    pub display_name: String,
}

/// One configured provider in `GET /v1/models`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProviderInfo {
    pub id: String,
    /// Wire protocol, e.g. `openai-responses`.
    pub protocol: String,
    /// Model ids listed in the configuration.
    pub models: Vec<String>,
    pub key: KeyState,
    /// Why the key state is `missing`/`signed_out` when it could not be read (no secrets).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key_error: Option<String>,
    /// The signed-in account's catalog (ChatGPT plan), when the provider has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub catalog: Option<Vec<CatalogEntry>>,
    /// Why the catalog could not be fetched.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub catalog_error: Option<String>,
}

/// `GET /v1/models` response.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelList {
    pub providers: Vec<ProviderInfo>,
}

/// `GET`/`PATCH /v1/settings` response (spec: settings, "Typed settings document").
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SettingsView {
    pub default_model: Option<String>,
    /// The effective settings document: `settings.yaml` with every default filled in.
    #[serde(default)]
    pub values: serde_json::Value,
    /// After a PATCH: changed keys that apply only after the daemon restarts.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub restart_required: Vec<String>,
}

/// The simplest `PATCH /v1/settings` body. The endpoint takes any JSON merge patch
/// (RFC 7396) of the settings document; this struct is the `default_model` case.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SettingsPatch {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_model: Option<String>,
}

/// SSE event name on `GET /v1/settings/events`.
pub const SETTINGS_CHANGED: &str = "settings_changed";

/// Where a settings change came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SettingsSource {
    /// `PATCH /v1/settings`, the CLI or an approved `settings_change`.
    Api,
    /// The user edited `settings.yaml`.
    File,
}

/// `settings_changed` event data (spec: settings, "Settings change events").
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SettingsChanged {
    /// Dotted keys whose effective value changed, e.g. `modules.productivity.enabled`.
    pub keys: Vec<String>,
    pub source: SettingsSource,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub restart_required: Vec<String>,
}

/// A screen, tool or scheduler job of a module and whether it is active now.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModuleItem {
    pub id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub title: String,
    /// The part it belongs to, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part: Option<String>,
    pub active: bool,
}

/// A switchable part of a module, e.g. `goals` in `productivity`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModulePart {
    pub id: String,
    pub title: String,
    /// The part's own flag (`modules.<id>.<part>`), regardless of the module flag.
    pub enabled: bool,
}

/// One module in `GET /v1/modules` (spec: module-registry).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModuleInfo {
    pub id: String,
    pub title: String,
    pub description: String,
    pub enabled: bool,
    pub parts: Vec<ModulePart>,
    pub screens: Vec<ModuleItem>,
    pub tools: Vec<ModuleItem>,
    pub jobs: Vec<ModuleItem>,
}

/// `GET /v1/modules` response.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModuleList {
    pub modules: Vec<ModuleInfo>,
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

/// Where a memory fact or candidate came from (spec: memory-facts).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum FactSource {
    Manual,
    /// A thread event (the user message of the turn, or the tool call that stored it).
    Thread {
        thread_id: String,
        seq: u64,
    },
    /// Proposed by another agent over MCP (spec: memory-mcp-server); only candidates have it.
    Mcp {
        /// Client name from the MCP `initialize` request, e.g. `claude-code`.
        client: String,
    },
}

impl FactSource {
    /// Short label: `manual`, `thread <id> event <seq>`, `mcp:<client>`.
    pub fn label(&self) -> String {
        match self {
            FactSource::Manual => "manual".into(),
            FactSource::Thread { thread_id, seq } => format!("thread {thread_id} event {seq}"),
            FactSource::Mcp { client } => format!("mcp:{client}"),
        }
    }
}

/// One `GET /v1/memory/search` result: a fact, whether it is current, and its fused score.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FactHit {
    #[serde(flatten)]
    pub fact: MemoryFact,
    pub current: bool,
    pub score: f64,
}

/// `GET /v1/memory/search?q=&limit=&history=&external=&client=` response, best first.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FactHits {
    pub facts: Vec<FactHit>,
}

/// `POST /v1/memory/candidates` body: a fact proposed by an external agent (spec:
/// memory-mcp-server, "Proposals only as candidates"). `source` must be `{"type": "mcp", ...}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProposeCandidate {
    pub text: String,
    /// Default `fact`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub entities: Vec<String>,
    pub source: FactSource,
}

/// `GET /v1/mcp` response: what the MCP server may offer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct McpStatus {
    /// `mcp.allow_propose` in settings.yaml: `memory_propose` is listed and accepted.
    pub allow_propose: bool,
}

/// One MCP tool call recorded by the daemon (spec: memory-mcp-server, "Access log").
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct McpAccess {
    /// RFC 3339 UTC.
    pub time: String,
    pub client: String,
    /// `memory_search`, `memory_get` or `memory_propose`.
    pub tool: String,
    /// The query, fact id or proposed text.
    pub query: String,
    /// Number of results (facts returned or candidates created).
    pub results: u64,
}

/// `GET /v1/mcp/log?limit=` response, newest first.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct McpLog {
    pub entries: Vec<McpAccess>,
}

/// A remembered fact (`/v1/memory/facts`). Times are RFC 3339 UTC.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MemoryFact {
    pub id: String,
    pub text: String,
    /// `preference`, `fact`, `person`, `rule` or `other`.
    pub kind: String,
    pub entities: Vec<String>,
    pub scope: String,
    pub valid_from: String,
    /// Empty while the fact is current.
    pub valid_to: Option<String>,
    pub recorded_at: String,
    pub source: FactSource,
    pub confidence: f64,
    pub private: bool,
    pub pinned: bool,
    /// The fact this one replaced.
    #[serde(default)]
    pub supersedes: Option<String>,
    /// The fact that replaced this one.
    #[serde(default)]
    pub superseded_by: Option<String>,
}

/// `POST /v1/memory/reindex` response.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Reindexed {
    /// Facts (current and past) in the rebuilt index.
    pub facts: usize,
}

/// `POST /v1/memory/privatize-people` body (change fix-acceptance-2026-12-03).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrivatizePeople {
    /// Mark the found facts private; `false` (default) is a dry run that changes nothing.
    #[serde(default)]
    pub apply: bool,
}

/// `POST /v1/memory/privatize-people` response: non-private facts about other people outside
/// the user scope (project memory), current and past versions.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PeopleFactsPrivatized {
    pub facts: Vec<MemoryFact>,
    /// Whether they were marked private (else a dry run).
    pub applied: bool,
}

/// `GET /v1/memory/facts` and `GET /v1/memory/facts/{id}/history` response.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FactList {
    pub facts: Vec<MemoryFact>,
}

/// `POST /v1/memory/facts` body: a manual fact.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct NewFactRequest {
    pub text: String,
    /// Default `fact`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub entities: Vec<String>,
    #[serde(default)]
    pub private: bool,
    #[serde(default)]
    pub pinned: bool,
    /// `user` (default) or `project:<id>` of a registered project (spec: project-memory).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
}

/// `PATCH /v1/memory/facts/{id}` body: a new version of the fact (absent fields are kept).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct EditFact {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entities: Option<Vec<String>>,
}

/// `POST /v1/memory/facts/{id}/erase` body; `confirm` must be `true`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct EraseFact {
    #[serde(default)]
    pub confirm: bool,
}

/// Response of erase.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FactErased {
    pub erased: String,
}

/// `POST /v1/memory/facts/{id}/pin` body.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SetPinned {
    pub pinned: bool,
}

/// `POST /v1/memory/facts/{id}/private` body.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SetPrivate {
    pub private: bool,
}

/// An extracted fact waiting for the user's decision (spec: memory-review).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MemoryCandidate {
    pub id: String,
    pub text: String,
    pub kind: String,
    pub entities: Vec<String>,
    pub private: bool,
    pub source: FactSource,
    /// The current fact this candidate would replace when accepted.
    #[serde(default)]
    pub replaces: Option<String>,
    /// Text of that fact, for display.
    #[serde(default)]
    pub replaces_text: Option<String>,
    pub created_at: String,
}

/// `GET /v1/memory/candidates` response.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CandidateList {
    pub candidates: Vec<MemoryCandidate>,
}

/// `POST /v1/memory/candidates/{id}/accept` body: optionally edited text.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AcceptCandidate {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}

/// Response of reject.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CandidateRejected {
    pub rejected: String,
}

/// A commit of the memory backup repository (spec: git-backup).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BackupCommit {
    pub id: String,
    pub message: String,
    /// RFC 3339.
    pub time: String,
}

/// `GET /v1/backup` response: the state of the memory backup.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BackupStatus {
    /// The backup repository (`<data>/backup`).
    pub dir: String,
    /// Whether the repository exists yet (it is created by the first commit).
    pub initialized: bool,
    pub last_commit: Option<BackupCommit>,
    /// Memory or settings differ from the last commit.
    pub pending: bool,
    /// Seconds until the debounced commit runs (when one is scheduled).
    pub commit_in_s: Option<u64>,
    /// The remote URL with any credentials removed.
    pub remote: Option<String>,
    /// Commits not on the remote yet.
    pub unpushed: u64,
    /// Error of the last push attempt (cleared by a successful push).
    pub push_error: Option<String>,
    /// RFC 3339 time of the last successful push.
    pub last_push: Option<String>,
    /// Error of the last export or commit (e.g. git missing).
    pub error: Option<String>,
    pub include_private: bool,
}

/// `POST /v1/backup/now` response.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BackupDone {
    /// A new commit was made (false: nothing changed).
    pub committed: bool,
    pub commit: Option<BackupCommit>,
    /// Exported facts (current and past) and entities.
    pub facts: usize,
    pub entities: usize,
    /// Facts left out as private.
    pub private_excluded: usize,
    /// A push to the remote was started in the background.
    pub pushing: bool,
}

/// `POST /v1/backup/remote` body: set the remote, or clear it with `null`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SetBackupRemote {
    pub url: Option<String>,
}

/// `POST /v1/backup/restore` body.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RestoreBackup {
    /// Git URL or absolute path of a backup repository.
    pub source: String,
    /// Replace existing memory (a copy of the old store is kept).
    #[serde(default)]
    pub replace: bool,
}

/// `POST /v1/backup/restore` response.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Restored {
    /// Restored facts (current and past) and how many of them are current.
    pub facts: usize,
    pub current: usize,
    /// Where the previous memory and backup were moved (with `replace`).
    pub previous: Option<String>,
    /// The remote of the new backup repository (credentials removed).
    pub remote: Option<String>,
    /// `settings.yaml` was restored too (only when none existed).
    pub settings_restored: bool,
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
    fn tool_event_wire_shape() {
        let k = EventKind::ToolResult {
            turn_id: "t".into(),
            call_id: "c".into(),
            tool: "time_now".into(),
            content: "{}".into(),
            is_error: false,
            duration_ms: 3,
            untrusted: false,
            original_bytes: None,
        };
        let v = serde_json::to_value(&k).unwrap();
        assert_eq!(v["type"], "tool_result");
        assert!(v.get("untrusted").is_none() && v.get("original_bytes").is_none());
        assert_eq!(serde_json::from_value::<EventKind>(v).unwrap(), k);
        assert_eq!(
            serde_json::to_value(Decision::AllowThread).unwrap(),
            "allow_thread"
        );
        assert_eq!(Decision::parse("allow-thread"), Some(Decision::AllowThread));
        assert_eq!(
            ThreadStatus::parse(ThreadStatus::WaitingApproval.as_str()),
            Some(ThreadStatus::WaitingApproval)
        );
    }

    #[test]
    fn mcp_source_wire_form() {
        let s = FactSource::Mcp {
            client: "claude-code".into(),
        };
        let v = serde_json::to_value(&s).unwrap();
        assert_eq!(
            v,
            serde_json::json!({"type": "mcp", "client": "claude-code"})
        );
        assert_eq!(serde_json::from_value::<FactSource>(v).unwrap(), s);
        assert_eq!(s.label(), "mcp:claude-code");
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
