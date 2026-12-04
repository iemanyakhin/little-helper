//! What the app commands do, without Tauri types, so tests drive it against an in-process
//! `lhd` (design §2, §9). The API token stays in here: no result or stream item carries it.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures::StreamExt;
use lh_client::service::{self, Ctx};
use lh_client::{Daemon, StreamItem};
use lh_proto::brief::Brief;
use lh_proto::calendar::CalendarEvents;
use lh_proto::{
    AcceptCandidate, AcceptRequest, ActivityList, CandidateList, CandidateRejected, ClarifyCard,
    ClarifyOutcome, Decision, EditFact, EraseFact, FactErased, FactHit, FactHits, FactList,
    GrantRevoked, InboxItem, McpAccess, McpLog, MemoryCandidate, MemoryFact, ModelList, ModuleList,
    NowAnswer, PermissionsView, Reindexed, Rejected, SetPinned, SetPrivate, SettingsView, TaskItem,
    Thread, ThreadEvent, UsageReport,
};
use serde::{Deserialize, Serialize};

/// Default global shortcut of the quick ask window.
pub const DEFAULT_SHORTCUT: &str = "Alt+Shift+Space";
/// Desktop-only settings file in the config directory.
pub const DESKTOP_FILE: &str = "desktop.json";
/// How long `install_service` waits for the started daemon to answer.
pub const START_TIMEOUT: Duration = Duration::from_secs(15);

/// Error returned to the webview: `not_running`, an API error code, or `failed`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CmdError {
    pub code: String,
    pub message: String,
}

impl CmdError {
    pub fn new(code: &str, message: impl Into<String>) -> CmdError {
        CmdError {
            code: code.into(),
            message: message.into(),
        }
    }
}

impl From<lh_client::Error> for CmdError {
    fn from(e: lh_client::Error) -> Self {
        match e {
            lh_client::Error::NotRunning => {
                CmdError::new("not_running", "the daemon is not running")
            }
            // an unknown route: the running service is older than the app (add-api-compat-check)
            lh_client::Error::Api(a) if lh_proto::compat::is_unknown_route(&a) => CmdError::new(
                lh_proto::compat::OUTDATED_CODE,
                format!(
                    "the service is older than the app; update it with `{}`",
                    lh_proto::compat::UPDATE_COMMAND
                ),
            ),
            lh_client::Error::Api(a) => CmdError::new(&a.error.code, a.error.message),
            lh_client::Error::Other(m) => CmdError::new("failed", m),
        }
    }
}

pub type Result<T> = std::result::Result<T, CmdError>;

mod extensions;
mod goals;
pub mod onboarding;
mod people;
pub mod plan;
pub mod productivity;
mod search;
mod speech;
pub mod threads;
mod undo;
mod voice;
mod workspaces;

/// `health` result: which screen the app shows.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DaemonStatus {
    pub running: bool,
    pub address: String,
    pub version: Option<String>,
    pub error: Option<String>,
    /// The daemon's API level (absent when it is not running).
    pub api: Option<u32>,
    /// Feature groups of this build the running daemon lacks (spec: desktop-app, "Outdated
    /// service").
    pub missing: Vec<String>,
    /// The running service is older than the app: `lh service update`.
    pub outdated: bool,
    /// Version of this app (and of the `lhd` it carries).
    pub app_version: String,
}

/// `send_message` result.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Sent {
    pub thread: Thread,
    /// Seq of the user message; follow the thread after `seq - 1` to see it.
    pub seq: u64,
}

/// `memory_get` result: the fact and all its versions, oldest first.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FactDetail {
    pub fact: MemoryFact,
    pub history: Vec<MemoryFact>,
}

/// `memory_update` input: the fields to change (absent ones are kept).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct FactUpdate {
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub pinned: Option<bool>,
    #[serde(default)]
    pub private: Option<bool>,
}

/// An id from the webview used in a URL path: ids are `[A-Za-z0-9_-]`, anything else is
/// rejected rather than escaped.
fn path_segment(id: &str) -> Result<&str> {
    if !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        Ok(id)
    } else {
        Err(CmdError::new(
            "invalid_request",
            format!("invalid id `{id}`"),
        ))
    }
}

/// Percent-encode a query value (everything but unreserved characters).
pub fn query_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// `<config>/desktop.json`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct DesktopSettings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quick_shortcut: Option<String>,
}

/// Builds the service context (the real OS manager in the app, a fake in tests).
pub type ServiceFactory = Arc<dyn Fn() -> Ctx + Send + Sync>;

pub struct Core {
    base: String,
    data_dir: PathBuf,
    config_dir: PathBuf,
    token_env: Option<String>,
    service: ServiceFactory,
    lhd_candidates: Vec<PathBuf>,
    follows: Mutex<HashMap<String, tokio::task::AbortHandle>>,
}

impl Core {
    pub fn new(
        base: &str,
        paths: &lh_platform::paths::Paths,
        token_env: Option<String>,
        service: ServiceFactory,
        lhd_candidates: Vec<PathBuf>,
    ) -> Core {
        Core {
            base: base.trim_end_matches('/').to_string(),
            data_dir: paths.data.clone(),
            config_dir: paths.config.clone(),
            token_env,
            service,
            lhd_candidates,
            follows: Mutex::new(HashMap::new()),
        }
    }

    /// The app in this process: `LH_DAEMON` or the default address, the current data
    /// directory, the OS service manager, and `lhd` next to the app executable.
    pub fn system() -> Core {
        let base = std::env::var("LH_DAEMON")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| format!("http://{}", lh_proto::DEFAULT_LISTEN));
        Core::new(
            &base,
            &lh_platform::paths::current(),
            std::env::var(lh_proto::API_TOKEN_ENV).ok(),
            Arc::new(Ctx::system),
            lhd_candidates(std::env::current_exe().ok()),
        )
    }

    /// A client with the current token (re-read every time: the service creates it on its
    /// first start, possibly after the app started).
    fn daemon(&self) -> Daemon {
        Daemon::new(
            &self.base,
            lh_client::token_from(self.token_env.clone(), &self.data_dir),
        )
    }

    pub async fn health(&self) -> DaemonStatus {
        match self.daemon().health().await {
            Ok(h) => {
                let compat = lh_proto::compat::Compat::check(&h);
                DaemonStatus {
                    running: true,
                    address: self.base.clone(),
                    outdated: compat.outdated(),
                    missing: compat.missing,
                    api: Some(h.api),
                    version: Some(h.version),
                    error: None,
                    app_version: env!("CARGO_PKG_VERSION").into(),
                }
            }
            Err(e) => DaemonStatus {
                running: false,
                address: self.base.clone(),
                version: None,
                error: Some(e.to_string()),
                api: None,
                missing: vec![],
                outdated: false,
                app_version: env!("CARGO_PKG_VERSION").into(),
            },
        }
    }

    /// Install and start the background service (as `lh service install`), then wait until
    /// the daemon answers.
    pub async fn install_service(&self) -> Result<DaemonStatus> {
        let lhd = service::first_executable(&self.lhd_candidates)
            .map_err(|e| CmdError::new("lhd_not_found", e.to_string()))?;
        let factory = self.service.clone();
        // Copies lhd to the pinned location; on macOS an ad-hoc build is signed with the dev
        // identity as `lh service install` does, and refused without one (install_failed).
        tokio::task::spawn_blocking(move || {
            let ctx = factory();
            let signer = service::system_signer(ctx.os(), false);
            let sign = signer.as_ref().map(service::sign_fn);
            service::install_with(
                &ctx,
                &lhd,
                false,
                sign.as_ref().map(|f| f as service::Signer<'_>),
            )
        })
        .await
        .map_err(|e| CmdError::new("failed", e.to_string()))?
        .map_err(|e| CmdError::new("install_failed", format!("{e:#}")))?;
        self.wait_running().await
    }

    pub async fn list_threads(&self) -> Result<Vec<Thread>> {
        Ok(self.daemon().threads().await?)
    }

    pub async fn get_events(&self, thread_id: &str, after: u64) -> Result<Vec<ThreadEvent>> {
        Ok(self.daemon().events(thread_id, after).await?)
    }

    /// Send `text`; without `thread_id` a new thread titled after the text is created first.
    pub async fn send_message(
        &self,
        thread_id: Option<String>,
        text: &str,
        model: Option<String>,
    ) -> Result<Sent> {
        self.send_message_with(thread_id, text, model, None, vec![])
            .await
    }

    /// [`Core::send_message`] with a tool hint and context references (spec:
    /// composer-context); the daemon resolves the references, the app never sends content.
    pub async fn send_message_with(
        &self,
        thread_id: Option<String>,
        text: &str,
        model: Option<String>,
        tool_hint: Option<String>,
        context_refs: Vec<lh_proto::ContextRef>,
    ) -> Result<Sent> {
        let text = text.trim();
        if text.is_empty() {
            return Err(CmdError::new("invalid_request", "empty message"));
        }
        let d = self.daemon();
        let thread = match thread_id {
            Some(id) => d.thread(&id).await?,
            None => d.create_thread(Some(title_of(text))).await?,
        };
        let model = model.filter(|m| !m.trim().is_empty());
        let posted = d
            .post_message_full(
                &thread.id,
                &lh_proto::PostMessage {
                    text: text.to_string(),
                    model,
                    tool_hint: tool_hint.filter(|t| !t.trim().is_empty()),
                    context_refs,
                },
            )
            .await?;
        Ok(Sent {
            thread,
            seq: posted.seq,
        })
    }

    /// Create an empty thread titled after `text` (the first message), so the window can follow
    /// it before sending: the first answer then streams from its first delta.
    pub async fn create_thread(&self, text: &str) -> Result<Thread> {
        let text = text.trim();
        if text.is_empty() {
            return Err(CmdError::new("invalid_request", "empty message"));
        }
        Ok(self.daemon().create_thread(Some(title_of(text))).await?)
    }

    pub async fn stop(&self, thread_id: &str) -> Result<bool> {
        Ok(self.daemon().stop(thread_id).await?.stopped)
    }

    pub async fn resolve_approval(
        &self,
        thread_id: &str,
        call_id: &str,
        decision: Decision,
    ) -> Result<Decision> {
        Ok(self
            .daemon()
            .approve(thread_id, call_id, decision)
            .await?
            .decision)
    }

    pub async fn list_models(&self) -> Result<ModelList> {
        Ok(self.daemon().models().await?)
    }

    pub async fn get_settings(&self) -> Result<SettingsView> {
        Ok(self.daemon().settings().await?)
    }

    pub async fn set_default_model(&self, model: &str) -> Result<SettingsView> {
        Ok(self.daemon().set_default_model(model).await?)
    }

    /// Modules with their parts and what is active now (`GET /v1/modules`).
    pub async fn list_modules(&self) -> Result<ModuleList> {
        Ok(self.daemon().modules().await?)
    }

    /// Turn a module (or one of its parts) on or off: `PATCH /v1/settings` with
    /// `modules.<id>.enabled` (or `modules.<id>.<part>`). The webview gets no general settings
    /// write: keys such as `tools.fs.roots` stay out of its reach (redesign-desktop-shell
    /// design §3); the daemon validates module and part names.
    pub async fn set_module(
        &self,
        id: &str,
        part: Option<String>,
        enabled: bool,
    ) -> Result<SettingsView> {
        let id = path_segment(id)?;
        let key = match part.as_deref() {
            Some(p) => path_segment(p)?.to_string(),
            None => "enabled".to_string(),
        };
        let patch = serde_json::json!({ "modules": { id: { key: enabled } } });
        Ok(self.daemon().patch_settings(&patch).await?)
    }

    // ---- memory (add-memory-ui; proxies `/v1/memory/*`) ----

    /// Current facts, newest first (search and kind filter are applied in the window).
    pub async fn memory_list(&self) -> Result<Vec<MemoryFact>> {
        Ok(self
            .daemon()
            .get::<FactList>("/v1/memory/facts")
            .await?
            .facts)
    }

    /// One fact (current or past) with its history, oldest first.
    pub async fn memory_get(&self, id: &str) -> Result<FactDetail> {
        let d = self.daemon();
        let id = path_segment(id)?;
        let fact = d.get(&format!("/v1/memory/facts/{id}")).await?;
        let history = d
            .get::<FactList>(&format!("/v1/memory/facts/{id}/history"))
            .await?
            .facts;
        Ok(FactDetail { fact, history })
    }

    /// Apply a change from the Memory screen: a new text or kind makes a new version (the old
    /// one stays in the history); pinned and private change the flags in place. Returns the
    /// fact as it is afterwards.
    pub async fn memory_update(&self, id: &str, u: FactUpdate) -> Result<MemoryFact> {
        let d = self.daemon();
        let mut id = path_segment(id)?.to_string();
        let mut fact: Option<MemoryFact> = None;
        let text = u.text.map(|t| t.trim().to_string());
        if text.as_deref() == Some("") {
            return Err(CmdError::new("invalid_request", "empty fact text"));
        }
        if text.is_some() || u.kind.is_some() {
            let f: MemoryFact = d
                .patch(
                    &format!("/v1/memory/facts/{id}"),
                    &EditFact {
                        text,
                        kind: u.kind,
                        entities: None,
                    },
                )
                .await?;
            id = f.id.clone();
            fact = Some(f);
        }
        if let Some(pinned) = u.pinned {
            fact = Some(
                d.post(&format!("/v1/memory/facts/{id}/pin"), &SetPinned { pinned })
                    .await?,
            );
        }
        if let Some(private) = u.private {
            fact = Some(
                d.post(
                    &format!("/v1/memory/facts/{id}/private"),
                    &SetPrivate { private },
                )
                .await?,
            );
        }
        match fact {
            Some(f) => Ok(f),
            None => Err(CmdError::new("invalid_request", "nothing to change")),
        }
    }

    /// Stop remembering a fact; it stays in the history.
    pub async fn memory_forget(&self, id: &str) -> Result<MemoryFact> {
        let id = path_segment(id)?;
        Ok(self
            .daemon()
            .post(
                &format!("/v1/memory/facts/{id}/forget"),
                &serde_json::json!({}),
            )
            .await?)
    }

    /// Delete a fact and its whole history (the window asks for confirmation first).
    pub async fn memory_erase(&self, id: &str) -> Result<FactErased> {
        let id = path_segment(id)?;
        Ok(self
            .daemon()
            .post(
                &format!("/v1/memory/facts/{id}/erase"),
                &EraseFact { confirm: true },
            )
            .await?)
    }

    /// Pending candidates (the review queue).
    pub async fn memory_candidates(&self) -> Result<Vec<MemoryCandidate>> {
        Ok(self
            .daemon()
            .get::<CandidateList>("/v1/memory/candidates")
            .await?
            .candidates)
    }

    /// Accept a candidate, optionally with edited text; returns the new current fact.
    pub async fn memory_accept(&self, id: &str, text: Option<String>) -> Result<MemoryFact> {
        let id = path_segment(id)?;
        let text = text.map(|t| t.trim().to_string()).filter(|t| !t.is_empty());
        Ok(self
            .daemon()
            .post(
                &format!("/v1/memory/candidates/{id}/accept"),
                &AcceptCandidate { text },
            )
            .await?)
    }

    pub async fn memory_reject(&self, id: &str) -> Result<CandidateRejected> {
        let id = path_segment(id)?;
        Ok(self
            .daemon()
            .post(
                &format!("/v1/memory/candidates/{id}/reject"),
                &serde_json::json!({}),
            )
            .await?)
    }

    // ---- add-ui-modes: mode, Extended screens, productivity screens ----

    /// Simple or Extended mode: `PATCH /v1/settings` with `ui.mode` only.
    pub async fn set_ui_mode(&self, mode: &str) -> Result<SettingsView> {
        if mode != "simple" && mode != "extended" {
            return Err(CmdError::new(
                "invalid_request",
                format!("unknown mode `{mode}`; expected simple or extended"),
            ));
        }
        let patch = serde_json::json!({ "ui": { "mode": mode } });
        Ok(self.daemon().patch_settings(&patch).await?)
    }

    /// Tokens and cost per model and day (`GET /v1/usage`).
    pub async fn usage(&self, days: u32) -> Result<UsageReport> {
        Ok(self.daemon().get(&format!("/v1/usage?days={days}")).await?)
    }

    /// Recent turns of all threads (`GET /v1/activity`).
    pub async fn activity(&self, limit: usize) -> Result<ActivityList> {
        Ok(self
            .daemon()
            .get(&format!("/v1/activity?limit={limit}"))
            .await?)
    }

    /// Tools and thread-wide approvals (`GET /v1/permissions`).
    pub async fn permissions(&self) -> Result<PermissionsView> {
        Ok(self.daemon().get("/v1/permissions").await?)
    }

    /// Revoke `allow_thread` for a tool in a thread.
    pub async fn revoke_grant(&self, thread_id: &str, tool: &str) -> Result<GrantRevoked> {
        let id = path_segment(thread_id)?;
        let tool = path_segment(tool)?;
        Ok(self
            .daemon()
            .post(
                &format!("/v1/threads/{id}/grants/{tool}/revoke"),
                &serde_json::json!({}),
            )
            .await?)
    }

    /// Requests of external clients to the memory (`GET /v1/mcp/log`), newest first.
    pub async fn mcp_log(&self, limit: usize) -> Result<Vec<McpAccess>> {
        Ok(self
            .daemon()
            .get::<McpLog>(&format!("/v1/mcp/log?limit={limit}"))
            .await?
            .entries)
    }

    /// Memory search with fused scores, as the agent sees it (an internal caller: not logged
    /// as an MCP request).
    pub async fn memory_search(
        &self,
        q: &str,
        limit: usize,
        history: bool,
    ) -> Result<Vec<FactHit>> {
        let path = format!(
            "/v1/memory/search?q={}&limit={limit}&history={history}",
            query_escape(q.trim())
        );
        Ok(self.daemon().get::<FactHits>(&path).await?.facts)
    }

    /// Rebuild the memory search index; returns the number of indexed facts.
    pub async fn memory_reindex(&self) -> Result<Reindexed> {
        Ok(self
            .daemon()
            .post("/v1/memory/reindex", &serde_json::json!({}))
            .await?)
    }

    /// Inbox items with a status (`inbox`, `processed`, `trashed`, `all`).
    pub async fn inbox_list(&self, status: &str) -> Result<Vec<InboxItem>> {
        Ok(self.daemon().inbox(path_segment(status)?).await?.items)
    }

    /// Inbox items with a fresh clarify suggestion.
    pub async fn inbox_suggestions(&self) -> Result<Vec<ClarifyCard>> {
        Ok(self.daemon().cards().await?.cards)
    }

    /// Ask the model for a suggestion for one item.
    pub async fn inbox_clarify(&self, id: &str) -> Result<ClarifyCard> {
        Ok(self.daemon().clarify(path_segment(id)?).await?)
    }

    /// Accept an item's suggestion as it is.
    /// Accept a card: every part, with the edits of `req` (`parts: [{part: N, edit}]` edits
    /// one part of a split card; spec: tasks-clarify, "Split suggestions").
    pub async fn inbox_accept(&self, id: &str, req: &AcceptRequest) -> Result<ClarifyOutcome> {
        Ok(self.daemon().accept_card(path_segment(id)?, req).await?)
    }

    /// Reject a card, or only part `part` (1-based) of a split card.
    pub async fn inbox_reject(&self, id: &str, part: Option<usize>) -> Result<Rejected> {
        let id = path_segment(id)?;
        Ok(match part {
            Some(n) => self.daemon().reject_part(id, n).await?,
            None => self.daemon().reject_card(id).await?,
        })
    }

    /// Task items with a status (`next`, `waiting`, `someday`, …, `all`).
    pub async fn tasks_list(&self, status: &str) -> Result<Vec<TaskItem>> {
        Ok(self.daemon().tasks(path_segment(status)?).await?.items)
    }

    /// "What now": next actions ranked by the daemon (`GET /v1/now`, spec: tasks-lists),
    /// optionally only for these GTD contexts (`/now @телефон` in the composer).
    pub async fn tasks_now(
        &self,
        limit: Option<usize>,
        contexts: Option<Vec<String>>,
    ) -> Result<NowAnswer> {
        let contexts = contexts.unwrap_or_default();
        Ok(self.daemon().what_now(&contexts, None, None, limit).await?)
    }

    /// Built-in composer commands and the tools the agent can call now (spec:
    /// composer-context, "Command menu").
    pub async fn composer_commands(&self) -> Result<lh_proto::ComposerCommands> {
        Ok(self.daemon().composer_commands().await?)
    }

    /// Candidates for the `@` picker (spec: composer-context, "Context picker search").
    pub async fn composer_context(
        &self,
        q: &str,
        model: Option<String>,
        thread_id: Option<String>,
    ) -> Result<lh_proto::ContextSearch> {
        let model = model.filter(|m| !m.trim().is_empty());
        Ok(self
            .daemon()
            .composer_context(q, model.as_deref(), thread_id.as_deref())
            .await?)
    }

    /// Link a thread to a task project (`None` unlinks; spec: composer-context, "Thread
    /// project").
    pub async fn set_thread_project(
        &self,
        thread_id: &str,
        project_id: Option<String>,
    ) -> Result<Thread> {
        let patch = lh_proto::ThreadPatch {
            project_id: Some(project_id.filter(|p| !p.trim().is_empty())),
            ..Default::default()
        };
        Ok(self
            .daemon()
            .patch_thread(path_segment(thread_id)?, &patch)
            .await?)
    }

    /// Set the thread's model (`/model`; `None` clears it).
    pub async fn set_thread_model(&self, thread_id: &str, model: Option<String>) -> Result<Thread> {
        let patch = lh_proto::ThreadPatch {
            model: Some(model.filter(|m| !m.trim().is_empty())),
            ..Default::default()
        };
        Ok(self
            .daemon()
            .patch_thread(path_segment(thread_id)?, &patch)
            .await?)
    }

    /// Active task projects (the composer's project picker).
    pub async fn projects_list(&self) -> Result<Vec<lh_proto::Project>> {
        Ok(self.daemon().projects("active").await?.projects)
    }

    /// `/capture <text>`: put the text into the Inbox from the app.
    pub async fn inbox_capture(&self, text: &str) -> Result<InboxItem> {
        let text = text.trim();
        if text.is_empty() {
            return Err(CmdError::new("invalid_request", "empty text"));
        }
        Ok(self
            .daemon()
            .capture(&lh_proto::NewInboxItem {
                text: text.to_string(),
                source: Some(lh_proto::InboxSource {
                    channel: "app".into(),
                    reference: None,
                }),
                attachments: vec![],
            })
            .await?)
    }

    /// `/remember <fact>`: a review candidate from this thread (never a stored fact).
    pub async fn memory_propose(&self, thread_id: &str, text: &str) -> Result<MemoryCandidate> {
        let d = self.daemon();
        let id = path_segment(thread_id)?;
        let seq = d.events(id, 0).await?.last().map_or(0, |e| e.seq);
        Ok(d.post(
            "/v1/memory/candidates",
            &lh_proto::ProposeCandidate {
                text: text.trim().to_string(),
                kind: None,
                entities: vec![],
                source: lh_proto::FactSource::Thread {
                    thread_id: id.to_string(),
                    seq,
                },
            },
        )
        .await?)
    }

    /// Mark a next action done (`POST /v1/tasks/{id}/complete`, spec: tasks-lists).
    pub async fn task_complete(&self, id: &str) -> Result<lh_proto::Completed> {
        Ok(self.daemon().complete_task(path_segment(id)?).await?)
    }

    /// Today's calendar for the Today screen (read-only; spec: calendar-read, "Calendar API"):
    /// whether an account is connected and, if so, today's events in the daemon's zone with
    /// `stale`/`issues` as the daemon reports them. A failed read is an error, never an empty day.
    pub async fn calendar_today(&self) -> Result<TodayCalendar> {
        let d = self.daemon();
        if d.calendar_accounts().await?.accounts.is_empty() {
            return Ok(TodayCalendar {
                connected: false,
                events: None,
            });
        }
        Ok(TodayCalendar {
            connected: true,
            events: Some(d.calendar_events_days(None, 1).await?),
        })
    }

    /// Re-read the calendars (`POST /v1/calendar/sync`, add-calendar-live-updates), then
    /// today's calendar as [`Core::calendar_today`].
    pub async fn calendar_sync(&self) -> Result<TodayCalendar> {
        let d = self.daemon();
        if !d.calendar_accounts().await?.accounts.is_empty() {
            d.calendar_sync().await?;
        }
        self.calendar_today().await
    }

    /// Today's latest brief (`GET /v1/briefs/today`, spec: daily-brief); `None` before the
    /// first brief of the day.
    pub async fn brief_today(&self) -> Result<Option<Brief>> {
        match self.daemon().brief_today().await {
            Ok(b) => Ok(Some(b)),
            Err(lh_client::Error::Api(a)) if a.error.code == "not_found" => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    /// Follow `thread_id` after `after` and hand every item to `sink` until it returns false
    /// or the follow under the same `key` (a window) is replaced or stopped. Returns once the
    /// daemon has subscribed this follow, so nothing sent afterwards is missed.
    pub async fn follow(
        &self,
        key: &str,
        thread_id: &str,
        after: u64,
        sink: impl Fn(StreamItem) -> bool + Send + 'static,
    ) -> Result<()> {
        let mut stream = self.daemon().follow_connected(thread_id, after).await?;
        let task = tokio::spawn(async move {
            while let Some(item) = stream.next().await {
                if !sink(item) {
                    return;
                }
            }
        });
        if let Some(old) = self
            .follows
            .lock()
            .expect("follows")
            .insert(key.to_string(), task.abort_handle())
        {
            old.abort();
        }
        Ok(())
    }

    pub fn unfollow(&self, key: &str) {
        if let Some(h) = self.follows.lock().expect("follows").remove(key) {
            h.abort();
        }
    }

    pub fn desktop_settings(&self) -> DesktopSettings {
        std::fs::read_to_string(self.config_dir.join(DESKTOP_FILE))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    pub fn save_desktop_settings(&self, s: &DesktopSettings) -> Result<()> {
        let path = self.config_dir.join(DESKTOP_FILE);
        std::fs::create_dir_all(&self.config_dir)
            .and_then(|()| {
                lh_platform::fs::write_private(
                    &path,
                    serde_json::to_string_pretty(s).expect("json").as_bytes(),
                )
            })
            .map_err(|e| CmdError::new("failed", format!("cannot write {}: {e}", path.display())))
    }

    /// The configured quick ask shortcut.
    pub fn shortcut(&self) -> String {
        self.desktop_settings()
            .quick_shortcut
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| DEFAULT_SHORTCUT.to_string())
    }
}

/// `calendar_today`: `events` is absent when no calendar account is connected.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TodayCalendar {
    pub connected: bool,
    pub events: Option<CalendarEvents>,
}

/// Where the app looks for `lhd` (design §4): next to the app executable (also where a bundled
/// sidecar lands), then `target/debug/lhd` of this checkout in debug builds.
pub fn lhd_candidates(exe: Option<PathBuf>) -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Some(exe) = exe {
        let exe = exe.canonicalize().unwrap_or(exe);
        if let Some(dir) = exe.parent() {
            v.push(dir.join(exe_name("lhd")));
        }
    }
    if cfg!(debug_assertions) {
        v.push(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../../target/debug")
                .join(exe_name("lhd")),
        );
    }
    v
}

fn exe_name(n: &str) -> String {
    format!("{n}{}", std::env::consts::EXE_SUFFIX)
}

/// Thread title from the first message: its first line, at most 60 characters.
pub fn title_of(text: &str) -> String {
    let line = text.lines().next().unwrap_or("").trim();
    if line.chars().count() > 60 {
        let cut: String = line.chars().take(59).collect();
        format!("{}…", cut.trim_end())
    } else {
        line.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_values_escaped() {
        assert_eq!(
            query_escape("Шарик & co"),
            "%D0%A8%D0%B0%D1%80%D0%B8%D0%BA%20%26%20co"
        );
        assert_eq!(query_escape("a-b_c.d~"), "a-b_c.d~");
    }

    #[test]
    fn titles() {
        assert_eq!(title_of("Привет\nвторая строка"), "Привет");
        let long = "а".repeat(100);
        assert_eq!(title_of(&long).chars().count(), 60);
    }

    #[test]
    fn candidates_start_next_to_the_app() {
        let c = lhd_candidates(Some(PathBuf::from("/nonexistent/App/lh-desktop")));
        assert_eq!(
            c[0],
            PathBuf::from("/nonexistent/App").join(exe_name("lhd"))
        );
    }
}
