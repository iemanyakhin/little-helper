//! Turns: one runner task per thread driving the agent loop, with steering, approvals, stop and
//! live fan-out (specs: threads, agent-loop; add-threads design §4, §5, §8; add-agent-loop
//! design §3–§8).

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use futures::StreamExt;
use futures::future::BoxFuture;
use futures::stream::BoxStream;
use lh_models::{ChatRequest, Event, Message, Part, Role, ToolCall};
use lh_proto::{
    Decision, EventKind, PostMessage, ProviderInfo, Risk, Thread, ThreadEvent, ThreadPatch,
    ThreadStatus, TokenUsage,
};
use tokio::sync::{broadcast, mpsc, oneshot};
use tokio_util::sync::CancellationToken;

use crate::composer;
use crate::memory::{self, Memory};
use crate::modules::{Active, ModuleRegistry};
use crate::settings::{AgentLimits, Settings};
use crate::store::{Store, StoreError};
use crate::temporal::TimeCtx;
use crate::tools::{self, Outcome, Registry, ToolCtx};

/// The model side of a turn: one streamed chat call. `lh_models::Client` in production, a
/// scripted fake in tests.
pub trait ModelClient: Send + Sync {
    fn stream(&self, req: ChatRequest) -> BoxStream<'static, Event>;

    /// Configured providers with key status and account catalogs, for `GET /v1/models`
    /// (spec: daemon-models). Test fakes list none unless they override it.
    fn providers(&self) -> BoxFuture<'static, Vec<ProviderInfo>> {
        Box::pin(async { Vec::new() })
    }

    /// Whether `provider` is configured (validates `default_model` writes).
    fn has_provider(&self, provider: &str) -> bool {
        let _ = provider;
        false
    }

    /// Whether the model address runs on a provider marked `local` (may see private memory
    /// facts; spec: memory-facts). Unknown providers are not local.
    fn is_local(&self, model: &str) -> bool {
        let _ = model;
        false
    }

    /// What routing needs to know about a model address (change add-model-routing). Test
    /// fakes know every model, have every key and are local only when `is_local` says so.
    fn facts(&self, model: &str) -> ModelFacts {
        ModelFacts {
            provider: model.split('/').next().unwrap_or("").to_string(),
            known: true,
            local: self.is_local(model),
            available: true,
            subscription: None,
        }
    }
}

/// A model address as routing sees it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ModelFacts {
    pub provider: String,
    /// The provider is configured.
    pub known: bool,
    /// Runs on this machine.
    pub local: bool,
    /// Its key is present or its account signed in.
    pub available: bool,
    /// `kimi-code` (a Kimi Code subscription key) or `chatgpt` (a ChatGPT plan via sign-in).
    pub subscription: Option<String>,
}

impl ModelClient for lh_models::Client {
    fn stream(&self, req: ChatRequest) -> BoxStream<'static, Event> {
        lh_models::Client::stream(self, req)
    }

    fn providers(&self) -> BoxFuture<'static, Vec<ProviderInfo>> {
        Box::pin(crate::models::providers(self.clone()))
    }

    fn has_provider(&self, provider: &str) -> bool {
        self.registry().get(provider).is_some()
    }

    fn is_local(&self, model: &str) -> bool {
        self.registry().resolve(model).is_ok_and(|(p, _)| p.local)
    }

    fn facts(&self, model: &str) -> ModelFacts {
        let provider = model.split('/').next().unwrap_or("").to_string();
        let Ok((p, _)) = self.registry().resolve(model) else {
            return ModelFacts {
                provider,
                ..ModelFacts::default()
            };
        };
        let subscription = if p.siwc {
            Some("chatgpt".to_string())
        } else if p.base_url.contains("api.kimi.com/coding") {
            Some("kimi-code".to_string())
        } else {
            None
        };
        ModelFacts {
            provider,
            known: true,
            local: p.local,
            available: matches!(
                self.key_status(p),
                lh_models::KeyStatus::Ok | lh_models::KeyStatus::NotNeeded
            ),
            subscription,
        }
    }
}

/// System prompt of every model call.
pub fn system_prompt() -> String {
    format!(
        "You are Little Helper, the user's personal assistant. Use the available tools when they help. Dates and times are computed by code, never by you: the current moment is given below; for any date or time in the user's words call time_resolve, and use time_add, time_diff and time_calendar for date arithmetic and weekdays. When time_resolve returns candidates, ask one short question instead of choosing. {} {}",
        DIAGRAM_RULE,
        tools::DATA_BLOCK_RULE
    )
}

/// Sentence of the system prompt about diagrams (spec: chat-diagrams, "Diagram guidance for
/// the model").
pub const DIAGRAM_RULE: &str = "The app draws fenced ```mermaid code blocks as diagrams (gantt, mindmap, flowchart, timeline). Answer with one when a picture helps more than text: a plan over time (gantt), a decomposition of a goal or project (mindmap), a process (flowchart), a sequence of events (timeline); keep the text around it short. Dates and numbers in a diagram come only from tools, never from you: for a project or goal call diagram_data and use its mermaid source, for other dates use the time tools. Keep labels short plain text without colons, semicolons, brackets or quotes.";

/// Result the model receives for a call the user denied.
pub const DENIED: &str = "denied by the user";

/// Live item for stream subscribers: committed events and ephemeral text deltas.
#[derive(Debug, Clone, PartialEq)]
// Committed events dominate; boxing them would only add an allocation per item.
#[allow(clippy::large_enum_variant)]
pub enum Live {
    Committed(ThreadEvent),
    Delta { turn_id: String, text: String },
}

const DAY_US: i64 = 86_400 * 1_000_000;

/// Longest title a rename keeps, in characters.
pub const TITLE_MAX_CHARS: usize = 200;

/// Capacity of each thread's broadcast channel; slower subscribers recover from the journal.
const LIVE_CAPACITY: usize = 256;

#[derive(Debug)]
pub enum ThreadsError {
    NotFound(String),
    /// No pending approval with this call id.
    ApprovalNotFound(String),
    /// No thread-wide approval in force for this tool.
    GrantNotFound(String),
    InvalidRequest(String),
    /// Refused by a privacy rule (a private fact for a cloud model).
    Forbidden(String),
    /// 409 with its own code (an undo that cannot run: `already_undone`, `undo_expired`,
    /// `undo_conflict`).
    Conflict(&'static str, String),
    Internal(String),
}

impl From<StoreError> for ThreadsError {
    fn from(e: StoreError) -> Self {
        match e {
            StoreError::NotFound(id) => ThreadsError::NotFound(id),
            StoreError::Db(m) => ThreadsError::Internal(m),
        }
    }
}

impl std::fmt::Display for ThreadsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ThreadsError::NotFound(id) => write!(f, "thread {id} not found"),
            ThreadsError::ApprovalNotFound(id) => {
                write!(f, "no pending approval for call {id} in this thread")
            }
            ThreadsError::GrantNotFound(tool) => {
                write!(
                    f,
                    "`{tool}` is not allowed for the whole thread in this thread"
                )
            }
            ThreadsError::InvalidRequest(m)
            | ThreadsError::Forbidden(m)
            | ThreadsError::Conflict(_, m)
            | ThreadsError::Internal(m) => f.write_str(m),
        }
    }
}

pub type Result<T, E = ThreadsError> = std::result::Result<T, E>;

/// A posted message waiting to start a turn or to be steered into the running one.
struct Post {
    user_seq: u64,
    model: String,
    epoch: u64,
}

#[derive(Default)]
struct Control {
    /// Bumped by every stop; queued posts from an older epoch are dropped.
    epoch: u64,
    current: Option<CancellationToken>,
}

/// Per-thread runtime: queue, live channel, stop control, pending approvals.
pub struct Runner {
    tx: mpsc::UnboundedSender<Post>,
    live: broadcast::Sender<Live>,
    control: Mutex<Control>,
    /// Serializes append + broadcast so subscribers see committed events in seq order.
    append_lock: tokio::sync::Mutex<()>,
    /// Pending approvals by call id (design §4).
    approvals: Mutex<HashMap<String, oneshot::Sender<Decision>>>,
}

impl Runner {
    pub fn subscribe(&self) -> broadcast::Receiver<Live> {
        self.live.subscribe()
    }
}

pub struct Threads {
    store: Store,
    models: Arc<dyn ModelClient>,
    tools: Arc<Registry>,
    settings: Settings,
    memory: Arc<Memory>,
    time: Arc<TimeCtx>,
    modules: Arc<ModuleRegistry>,
    runners: Mutex<HashMap<String, Arc<Runner>>>,
    /// Tasks, calendar and file roots for composer context (set once by the daemon).
    sources: OnceLock<composer::Sources>,
    /// Skills listed in the system prompt (change add-skills-registry).
    skills: OnceLock<Arc<crate::skills::Skills>>,
    /// Stopped when the user sends a new message (change add-tts).
    speaker: OnceLock<Arc<crate::speech::Speaker>>,
    /// Model routing (change add-model-routing).
    router: OnceLock<Arc<crate::routing::Router>>,
    /// `threads_changed` for list clients (change add-chat-organization).
    changes: broadcast::Sender<lh_proto::ThreadsChanged>,
    version: std::sync::atomic::AtomicU64,
    /// Runs inverse operations of undoable actions (change undoable-actions).
    reverter: OnceLock<crate::undo::Reverter>,
}

impl Threads {
    pub fn new(
        store: Store,
        models: Arc<dyn ModelClient>,
        tools: Arc<Registry>,
        settings: Settings,
        memory: Arc<Memory>,
        time: Arc<TimeCtx>,
        modules: Arc<ModuleRegistry>,
    ) -> Arc<Threads> {
        Arc::new(Threads {
            store,
            models,
            tools,
            settings,
            memory,
            time,
            modules,
            runners: Mutex::new(HashMap::new()),
            sources: OnceLock::new(),
            skills: OnceLock::new(),
            speaker: OnceLock::new(),
            router: OnceLock::new(),
            changes: broadcast::channel(LIVE_CAPACITY).0,
            version: std::sync::atomic::AtomicU64::new(0),
            reverter: OnceLock::new(),
        })
    }

    /// Set once by the daemon: the services inverse operations need.
    pub fn set_reverter(&self, r: crate::undo::Reverter) {
        let _ = self.reverter.set(r);
    }

    /// Undoable actions of a thread (all threads when `None`), newest first.
    pub async fn undo_list(&self, thread_id: Option<String>) -> Result<Vec<lh_proto::UndoEntry>> {
        Ok(self
            .store
            .call(move |db| db.list_undo(thread_id.as_deref(), 200))
            .await?)
    }

    /// Undo one action (`POST /v1/undo/{id}`): run its inverse operation while the entry has
    /// not expired, mark it undone and journal `action_undone` in its thread.
    pub async fn undo(self: &Arc<Self>, id: &str) -> Result<lh_proto::UndoEntry> {
        let key = id.to_string();
        let (mut entry, op, expires_us) = self
            .store
            .call(move |db| db.get_undo(&key))
            .await?
            .ok_or_else(|| ThreadsError::NotFound(format!("undo entry {id}")))?;
        if entry.undone_at.is_some() {
            return Err(ThreadsError::Conflict(
                "already_undone",
                format!("{} is already undone", entry.summary),
            ));
        }
        if self.store.db().clock_us() > expires_us {
            return Err(ThreadsError::Conflict(
                "undo_expired",
                format!("the undo window of «{}» has passed", entry.summary),
            ));
        }
        let op: crate::undo::UndoOp = serde_json::from_str(&op)
            .map_err(|e| ThreadsError::Internal(format!("undo entry {id}: {e}")))?;
        let r = self.reverter.get().cloned().unwrap_or_default();
        r.revert(&op).await.map_err(|e| match e {
            crate::undo::RevertError::Conflict(m) => ThreadsError::Conflict("undo_conflict", m),
            crate::undo::RevertError::Internal(m) => ThreadsError::Internal(m),
        })?;
        let key = id.to_string();
        match self.store.call(move |db| db.mark_undone(&key)).await? {
            Some(at) => entry.undone_at = Some(at),
            None => {
                return Err(ThreadsError::Conflict(
                    "already_undone",
                    format!("{} is already undone", entry.summary),
                ));
            }
        }
        // actions from a screen (the plan, change add-gantt) belong to no conversation
        if !entry.thread_id.is_empty() {
            let runner = self.runner(&entry.thread_id);
            self.append(
                &runner,
                &entry.thread_id,
                EventKind::ActionUndone {
                    undo_id: entry.id.clone(),
                    call_id: entry.call_id.clone(),
                    summary: entry.summary.clone(),
                },
            )
            .await?;
        }
        Ok(entry)
    }

    /// Tools allowed in every conversation of a workspace project.
    pub async fn project_grants(&self, workspace_id: &str) -> Result<Vec<lh_proto::ProjectGrant>> {
        let id = workspace_id.to_string();
        Ok(self.store.call(move |db| db.project_grants(&id)).await?)
    }

    /// Take back `allow_project` for a tool; `GrantNotFound` when it was not given.
    pub async fn revoke_project_grant(&self, workspace_id: &str, tool: &str) -> Result<()> {
        let (id, t) = (workspace_id.to_string(), tool.to_string());
        if self
            .store
            .call(move |db| db.delete_project_grant(&id, &t))
            .await?
        {
            Ok(())
        } else {
            Err(ThreadsError::GrantNotFound(tool.to_string()))
        }
    }

    /// `threads_changed` events from now on (spec: thread-organization, "List updates").
    pub fn subscribe_changes(&self) -> broadcast::Receiver<lh_proto::ThreadsChanged> {
        self.changes.subscribe()
    }

    /// Announce that something in the thread list changed.
    pub fn changed(&self, thread_id: Option<&str>) {
        let version = self
            .version
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst)
            + 1;
        let _ = self.changes.send(lh_proto::ThreadsChanged {
            version,
            thread_id: thread_id.map(String::from),
        });
    }

    /// Set the composer context sources (once; later calls are ignored).
    pub fn set_sources(&self, s: composer::Sources) {
        let _ = self.sources.set(s);
    }

    /// Set the model router (once; later calls are ignored).
    pub fn set_router(&self, r: Arc<crate::routing::Router>) {
        let _ = self.router.set(r);
    }

    pub fn router(&self) -> Option<&Arc<crate::routing::Router>> {
        self.router.get()
    }

    /// The model of a new turn (change add-model-routing): the message's or thread's model,
    /// else the project's `policy.default_model`, else `default_model`, else `auto` when a
    /// routing policy exists. `auto` and `class:<c>` are resolved now, so the journal names the
    /// model that answers.
    async fn turn_model(&self, thread_id: &str, explicit: Option<String>) -> Result<String> {
        let no_model = || {
            ThreadsError::InvalidRequest(lh_core::tr!(
                self.settings.lang(),
                "error.chat_no_model",
                path = self.settings.path().display()
            ))
        };
        let Some(router) = self.router.get() else {
            return explicit
                .or_else(|| self.settings.default_model())
                .ok_or_else(no_model);
        };
        let tid = thread_id.to_string();
        let workspace = self
            .store
            .call(move |db| db.thread_workspace(&tid))
            .await
            .ok()
            .flatten()
            .map(|w| w.id);
        let requested = match explicit {
            Some(m) => m,
            None => match router.project_default(workspace.as_deref()).await {
                Some(m) => m,
                None => match self.settings.default_model() {
                    Some(m) => m,
                    None if router.policy().1 => "auto".into(),
                    None => return Err(no_model()),
                },
            },
        };
        if requested != "auto" && !requested.starts_with("class:") {
            return Ok(requested);
        }
        let d = router
            .decide(
                &requested,
                &crate::routing::RouteCtx {
                    origin: crate::routing::Origin::Interactive,
                    task: "chat".into(),
                    workspace,
                },
            )
            .await;
        d.model.ok_or_else(|| {
            ThreadsError::InvalidRequest(d.notice.unwrap_or_else(|| "no model may be used".into()))
        })
    }

    /// Set the skills library (once; later calls are ignored).
    pub fn set_skills(&self, s: Arc<crate::skills::Skills>) {
        let _ = self.skills.set(s);
    }

    pub fn set_speaker(&self, s: Arc<crate::speech::Speaker>) {
        let _ = self.speaker.set(s);
    }

    /// The composer context sources, when the daemon set them.
    pub fn sources(&self) -> Option<&composer::Sources> {
        self.sources.get()
    }

    /// The temporal engine (spec: temporal).
    pub fn time(&self) -> &Arc<TimeCtx> {
        &self.time
    }

    pub fn store(&self) -> &Store {
        &self.store
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// The module registry (spec: module-registry).
    pub fn modules(&self) -> &Arc<ModuleRegistry> {
        &self.modules
    }

    /// The tools offered to the model.
    pub fn tools(&self) -> &Arc<Registry> {
        &self.tools
    }

    /// Modules and parts that are on now (read from the settings at every call).
    pub fn active_modules(&self) -> Active {
        self.modules.active(&self.settings.current())
    }

    pub fn models(&self) -> &Arc<dyn ModelClient> {
        &self.models
    }

    pub fn memory(&self) -> &Arc<Memory> {
        &self.memory
    }

    /// The runner of a thread, started on first use (the thread must exist).
    pub fn runner(self: &Arc<Self>, thread_id: &str) -> Arc<Runner> {
        let mut map = self.runners.lock().expect("runners");
        if let Some(r) = map.get(thread_id) {
            return r.clone();
        }
        let (tx, rx) = mpsc::unbounded_channel();
        let (live, _) = broadcast::channel(LIVE_CAPACITY);
        let r = Arc::new(Runner {
            tx,
            live,
            control: Mutex::new(Control::default()),
            append_lock: tokio::sync::Mutex::new(()),
            approvals: Mutex::new(HashMap::new()),
        });
        map.insert(thread_id.to_string(), r.clone());
        tokio::spawn(run_loop(self.clone(), thread_id.to_string(), r.clone(), rx));
        r
    }

    pub async fn create(&self, title: Option<String>) -> Result<Thread> {
        let t = self
            .store
            .call(move |db| db.create_thread(title.as_deref()))
            .await?;
        self.changed(Some(&t.id));
        Ok(t)
    }

    /// A thread that is not deleted (a deleted one is 404 until restored).
    pub async fn get(&self, id: &str) -> Result<Thread> {
        let t = self.get_any(id).await?;
        if t.deleted_at.is_some() {
            return Err(ThreadsError::NotFound(id.to_string()));
        }
        Ok(t)
    }

    /// A thread, deleted or not.
    async fn get_any(&self, id: &str) -> Result<Thread> {
        let id = id.to_string();
        Ok(self.store.call(move |db| db.get_thread(&id)).await?)
    }

    /// Threads that are neither archived nor deleted.
    pub async fn list(&self) -> Result<Vec<Thread>> {
        Ok(self.store.call(|db| db.list_threads()).await?)
    }

    /// `GET /v1/threads` with filters (spec: thread-organization, "Listing with filters").
    pub async fn query(&self, q: lh_proto::ThreadQuery) -> Result<Vec<Thread>> {
        Ok(self.store.call(move |db| db.query_threads(&q)).await?)
    }

    /// How long a deleted thread can be restored.
    pub fn keep_deleted_days(&self) -> u32 {
        self.settings.current().threads.keep_deleted_days
    }

    /// `DELETE /v1/threads/{id}`: soft delete; a running turn is stopped first.
    pub async fn delete(self: &Arc<Self>, id: &str) -> Result<lh_proto::ThreadDeleted> {
        self.get(id).await?;
        self.stop(id).await?;
        let key = id.to_string();
        let deleted_at = self.store.call(move |db| db.delete_thread(&key)).await?;
        self.changed(Some(id));
        let days = i64::from(self.keep_deleted_days());
        let purge_at = deleted_at
            .parse::<jiff::Timestamp>()
            .map(|t| crate::store::format_ts(t.as_microsecond() + days * DAY_US))
            .unwrap_or_default();
        Ok(lh_proto::ThreadDeleted {
            id: id.to_string(),
            deleted_at,
            purge_at,
        })
    }

    /// `POST /v1/threads/{id}/restore`: undo a delete (404 once purged).
    pub async fn restore(&self, id: &str) -> Result<Thread> {
        self.get_any(id).await?;
        let key = id.to_string();
        self.store.call(move |db| db.restore_thread(&key)).await?;
        self.changed(Some(id));
        self.get(id).await
    }

    /// Remove threads deleted more than `threads.keep_deleted_days` ago. Returns how many.
    pub async fn purge_deleted(&self) -> Result<usize> {
        let days = i64::from(self.keep_deleted_days());
        let ids = self
            .store
            .call(move |db| db.purge_deleted(days * DAY_US))
            .await?;
        if !ids.is_empty() {
            tracing::info!("purged {} deleted thread(s)", ids.len());
            self.changed(None);
        }
        Ok(ids.len())
    }

    /// `PATCH /v1/threads/{id}`: link a task project, set the thread's model (spec:
    /// composer-context, "Thread project").
    pub async fn patch(&self, id: &str, p: ThreadPatch) -> Result<Thread> {
        self.get(id).await?;
        if let Some(project) = p.project_id {
            let project = project
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            if project.is_some() && !self.active_modules().allows(composer::MODULE, None) {
                return Err(ThreadsError::InvalidRequest(
                    lh_core::i18n::t(self.settings.lang(), "error.projects_module_off").into(),
                ));
            }
            let key = id.to_string();
            let pid = project.clone();
            let found = self
                .store
                .call(move |db| db.set_thread_project(&key, pid.as_deref()))
                .await?;
            if !found {
                return Err(ThreadsError::InvalidRequest(format!(
                    "project {} not found",
                    project.unwrap_or_default()
                )));
            }
        }
        if let Some(model) = p.model {
            let model = model
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            if let Some(m) = &model {
                let provider = m.split_once('/').map(|(p, _)| p).unwrap_or("");
                if provider.is_empty() || !self.models.has_provider(provider) {
                    return Err(ThreadsError::InvalidRequest(format!(
                        "`{m}` is not a model of a configured provider; expected <provider>/<model>"
                    )));
                }
            }
            let key = id.to_string();
            self.store
                .call(move |db| db.set_thread_model(&key, model.as_deref()))
                .await?;
        }
        // spec: thread-organization, "Rename", "Pin", "Archive"
        if let Some(title) = p.title {
            let title = title.trim().to_string();
            if title.is_empty() {
                return Err(ThreadsError::InvalidRequest("empty title".into()));
            }
            let title: String = title.chars().take(TITLE_MAX_CHARS).collect();
            let key = id.to_string();
            self.store
                .call(move |db| db.set_thread_title(&key, &title))
                .await?;
        }
        if let Some(archived) = p.archived {
            let key = id.to_string();
            self.store
                .call(move |db| db.set_thread_archived(&key, archived))
                .await?;
        }
        if let Some(pinned) = p.pinned {
            let key = id.to_string();
            self.store
                .call(move |db| db.set_thread_pinned(&key, pinned))
                .await?;
        }
        // spec: workspace-links, "Thread linked to a project"
        if let Some(ws) = p.workspace_id {
            let ws = ws.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
            let key = id.to_string();
            let w = ws.clone();
            let found = self
                .store
                .call(move |db| db.set_thread_workspace(&key, w.as_deref()))
                .await?;
            if !found {
                return Err(ThreadsError::InvalidRequest(format!(
                    "project {} not found",
                    ws.unwrap_or_default()
                )));
            }
        }
        self.changed(Some(id));
        self.get(id).await
    }

    pub async fn events_after(&self, id: &str, after: u64) -> Result<Vec<ThreadEvent>> {
        let id = id.to_string();
        Ok(self
            .store
            .call(move |db| db.events_after(&id, after))
            .await?)
    }

    /// Append an event and publish it to live subscribers, in seq order.
    async fn append(
        &self,
        runner: &Runner,
        thread_id: &str,
        kind: EventKind,
    ) -> Result<ThreadEvent> {
        let _g = runner.append_lock.lock().await;
        let id = thread_id.to_string();
        let ev = self.store.call(move |db| db.append(&id, &kind)).await?;
        let _ = runner.live.send(Live::Committed(ev.clone()));
        // the list shows titles, order and «Нужно решение»: tool steps do not change it
        if matches!(
            ev.kind,
            EventKind::UserMessage { .. }
                | EventKind::AssistantMessage { .. }
                | EventKind::ApprovalRequested { .. }
                | EventKind::ApprovalResolved { .. }
                | EventKind::TurnFinished { .. }
                | EventKind::TurnFailed { .. }
                | EventKind::TurnStopped { .. }
                | EventKind::ActionDone { .. }
                | EventKind::ActionUndone { .. }
        ) {
            self.changed(Some(thread_id));
        }
        Ok(ev)
    }

    /// Append a `user_message` and hand it to the runner: it starts a turn, or is steered into
    /// the running one before its next model call. Returns the message's seq.
    ///
    /// A `tool_hint` must name a tool offered now; `context_refs` are resolved here, from the
    /// daemon's own stores, and journaled with the message (spec: composer-context).
    pub async fn post(self: &Arc<Self>, thread_id: &str, req: PostMessage) -> Result<u64> {
        let PostMessage {
            text,
            model,
            tool_hint,
            context_refs,
        } = req;
        if text.trim().is_empty() {
            return Err(ThreadsError::InvalidRequest(
                "`text` must not be empty".into(),
            ));
        }
        let thread = self.get(thread_id).await?;
        // a new message stops reading aloud (change add-tts)
        if let Some(s) = self.speaker.get() {
            s.stop();
        }
        let explicit = model
            .map(|m| m.trim().to_string())
            .filter(|m| !m.is_empty())
            .or(thread.model);
        let model = self.turn_model(thread_id, explicit).await?;
        let tool_hint = tool_hint
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty());
        if let Some(t) = &tool_hint
            && !self.tools.offered(t, &self.active_modules())
        {
            return Err(ThreadsError::InvalidRequest(format!(
                "`tool_hint`: no tool `{t}` is available now"
            )));
        }
        let resolved = composer::resolve(self, &context_refs, self.models.is_local(&model)).await?;
        let (context, context_private) = match resolved {
            Some(r) => (Some(r.text), r.private),
            None => (None, false),
        };
        let runner = self.runner(thread_id);
        let epoch = runner.control.lock().expect("control").epoch;
        let ev = self
            .append(
                &runner,
                thread_id,
                EventKind::UserMessage {
                    text,
                    tool_hint,
                    context_refs,
                    context,
                    context_private,
                },
            )
            .await?;
        let _ = runner.tx.send(Post {
            user_seq: ev.seq,
            model,
            epoch,
        });
        Ok(ev.seq)
    }

    /// Cancel the running turn and drop queued messages. Returns whether a turn was running.
    pub async fn stop(self: &Arc<Self>, thread_id: &str) -> Result<bool> {
        self.get(thread_id).await?;
        let runner = self.runner(thread_id);
        let mut c = runner.control.lock().expect("control");
        c.epoch += 1;
        Ok(match c.current.take() {
            Some(t) => {
                t.cancel();
                true
            }
            None => false,
        })
    }

    /// Resolve a pending approval; the runner journals `approval_resolved` and resumes.
    pub async fn approve(
        self: &Arc<Self>,
        thread_id: &str,
        call_id: &str,
        decision: Decision,
    ) -> Result<()> {
        self.get(thread_id).await?;
        let runner = self.runner(thread_id);
        let tx = runner
            .approvals
            .lock()
            .expect("approvals")
            .remove(call_id)
            .ok_or_else(|| ThreadsError::ApprovalNotFound(call_id.to_string()))?;
        tx.send(decision)
            .map_err(|_| ThreadsError::ApprovalNotFound(call_id.to_string()))
    }

    /// Revoke `allow_thread` for `tool` in a thread: journal `grant_revoked`, so its next
    /// call asks again (spec: agent-loop, "Revoking a thread-wide approval").
    pub async fn revoke_grant(
        self: &Arc<Self>,
        thread_id: &str,
        tool: &str,
    ) -> Result<ThreadEvent> {
        let events = self.events_after(thread_id, 0).await?;
        if !thread_grants(&events).contains(tool) {
            return Err(ThreadsError::GrantNotFound(tool.to_string()));
        }
        let runner = self.runner(thread_id);
        self.append(
            &runner,
            thread_id,
            EventKind::GrantRevoked {
                tool: tool.to_string(),
            },
        )
        .await
    }

    async fn set_status(&self, thread_id: &str, s: ThreadStatus) -> Result<()> {
        let id = thread_id.to_string();
        Ok(self.store.call(move |db| db.set_status(&id, s)).await?)
    }
}

/// How often deleted threads past `threads.keep_deleted_days` are purged.
pub const PURGE_EVERY: Duration = Duration::from_secs(6 * 3600);

/// Delay of the first purge after start (the daemon is busy starting; a short-lived daemon in
/// tests never holds its stores for a purge while another opens them).
pub const PURGE_FIRST_AFTER: Duration = Duration::from_secs(60);

/// Purge [`PURGE_FIRST_AFTER`] after start and every [`PURGE_EVERY`] while the daemon runs.
pub fn spawn_purge(threads: &Arc<Threads>) {
    let weak = Arc::downgrade(threads);
    tokio::spawn(async move {
        tokio::time::sleep(PURGE_FIRST_AFTER).await;
        loop {
            let Some(t) = weak.upgrade() else { return };
            if let Err(e) = t.purge_deleted().await {
                tracing::warn!("purging deleted threads failed: {e}");
            }
            drop(t);
            tokio::time::sleep(PURGE_EVERY).await;
        }
    });
}

async fn run_loop(
    threads: Arc<Threads>,
    thread_id: String,
    runner: Arc<Runner>,
    mut rx: mpsc::UnboundedReceiver<Post>,
) {
    while let Some(post) = rx.recv().await {
        let token = {
            let mut c = runner.control.lock().expect("control");
            if post.epoch != c.epoch {
                continue; // queued before a stop
            }
            let t = CancellationToken::new();
            c.current = Some(t.clone());
            t
        };
        let mut turn = Turn {
            threads: &threads,
            thread_id: &thread_id,
            runner: &runner,
            token: &token,
            turn_id: uuid::Uuid::now_v7().to_string(),
            clock: ActiveClock::start(),
            untrusted_seen: false,
            call_seqs: HashMap::new(),
            local: threads.models.is_local(&post.model),
            memory_ids: None,
            project_id: None,
            workspace: None,
            user_text: String::new(),
        };
        if let Err(e) = turn.run(&post, &mut rx).await {
            tracing::error!(thread = %thread_id, "turn failed internally: {e}");
        }
        runner.control.lock().expect("control").current = None;
        runner.approvals.lock().expect("approvals").clear();
        if let Err(e) = threads.set_status(&thread_id, ThreadStatus::Idle).await {
            tracing::error!(thread = %thread_id, "cannot set thread idle: {e}");
        }
    }
}

/// How a turn ended.
enum End {
    Done(String),
    Failed(String, String),
    Stopped,
}

fn limit(name: &str, detail: String) -> End {
    End::Failed(
        "limit".into(),
        format!("{name}: {detail} (set agent.{name} in settings.yaml)"),
    )
}

/// Turn wall time that does not count approval waits (design §8).
struct ActiveClock {
    spent: Duration,
    since: Option<Instant>,
}

impl ActiveClock {
    fn start() -> ActiveClock {
        ActiveClock {
            spent: Duration::ZERO,
            since: Some(Instant::now()),
        }
    }

    fn elapsed(&self) -> Duration {
        self.spent + self.since.map_or(Duration::ZERO, |s| s.elapsed())
    }

    fn pause(&mut self) {
        if let Some(s) = self.since.take() {
            self.spent += s.elapsed();
        }
    }

    fn resume(&mut self) {
        self.since.get_or_insert_with(Instant::now);
    }
}

fn add_usage(total: &mut TokenUsage, u: TokenUsage) {
    let add = |a: Option<u64>, b: Option<u64>| match (a, b) {
        (None, None) => None,
        (a, b) => Some(a.unwrap_or(0) + b.unwrap_or(0)),
    };
    total.input_tokens = add(total.input_tokens, u.input_tokens);
    total.output_tokens = add(total.output_tokens, u.output_tokens);
}

/// One model call's result.
struct Step {
    text: String,
    calls: Vec<ToolCall>,
    usage: TokenUsage,
    end: StepEnd,
}

enum StepEnd {
    Done(String),
    Failed(String, String),
    Stopped,
    TimedOut,
}

/// Why tool execution ended the turn early.
enum Abort {
    End(End),
    Err(ThreadsError),
}

impl From<ThreadsError> for Abort {
    fn from(e: ThreadsError) -> Self {
        Abort::Err(e)
    }
}

struct Turn<'a> {
    threads: &'a Arc<Threads>,
    thread_id: &'a str,
    runner: &'a Runner,
    token: &'a CancellationToken,
    turn_id: String,
    clock: ActiveClock,
    /// An untrusted tool result was added in this turn (design §6).
    untrusted_seen: bool,
    /// Journal seq of each `tool_call` event of this turn, by call id.
    call_seqs: HashMap<String, u64>,
    /// The turn's model runs on a local provider (may see private facts).
    local: bool,
    /// Fact ids of the last journaled `memory_context` of this turn.
    memory_ids: Option<Vec<String>>,
    /// The thread's project, read before every model call.
    project_id: Option<String>,
    /// The thread's effective workspace project, read before every model call.
    workspace: Option<crate::store::workspaces::WorkspaceRow>,
    /// The latest user message, read before every batch of tool calls (memory tools run
    /// without a card only when it asks explicitly; change undoable-actions).
    user_text: String,
}

impl Turn<'_> {
    async fn append(&self, kind: EventKind) -> Result<ThreadEvent> {
        self.threads.append(self.runner, self.thread_id, kind).await
    }

    fn remaining(&self, limits: &AgentLimits) -> Duration {
        Duration::from_secs(limits.max_turn_seconds).saturating_sub(self.clock.elapsed())
    }

    async fn run(&mut self, post: &Post, rx: &mut mpsc::UnboundedReceiver<Post>) -> Result<()> {
        {
            let (tid, id, model, seq) = (
                self.turn_id.clone(),
                self.thread_id.to_string(),
                post.model.clone(),
                post.user_seq,
            );
            self.threads
                .store
                .call(move |db| {
                    db.insert_turn(&tid, &id, &model, seq)?;
                    db.set_status(&id, ThreadStatus::Running)
                })
                .await?;
        }
        self.append(EventKind::TurnStarted {
            turn_id: self.turn_id.clone(),
            model: post.model.clone(),
            user_seq: post.user_seq,
        })
        .await?;
        let limits = self.threads.settings.current().agent;
        let mut usage = TokenUsage::default();
        let mut steps: u32 = 0;
        let end = loop {
            if steps >= limits.max_steps {
                break limit(
                    "max_steps",
                    format!(
                        "the turn made {steps} model calls (limit {})",
                        limits.max_steps
                    ),
                );
            }
            let used = usage.input_tokens.unwrap_or(0) + usage.output_tokens.unwrap_or(0);
            if used > limits.max_turn_tokens {
                break limit(
                    "max_turn_tokens",
                    format!(
                        "the turn used {used} tokens (limit {})",
                        limits.max_turn_tokens
                    ),
                );
            }
            if steps > 0 {
                self.steer(rx).await?;
            }
            steps += 1;
            let step = self.model_step(&post.model, &limits).await?;
            add_usage(&mut usage, step.usage);
            let reason = match step.end {
                StepEnd::Done(r) => r,
                other => {
                    if !step.text.is_empty() {
                        self.append(EventKind::AssistantMessage {
                            turn_id: self.turn_id.clone(),
                            text: step.text,
                            partial: true,
                        })
                        .await?;
                    }
                    break match other {
                        StepEnd::Failed(c, m) => End::Failed(c, m),
                        StepEnd::Stopped => End::Stopped,
                        _ => self.time_limit(&limits),
                    };
                }
            };
            if step.calls.is_empty() {
                self.commit_answer(step.text).await?;
                break End::Done(reason);
            }
            if !step.text.is_empty() {
                self.commit_answer(step.text).await?;
            }
            for c in &step.calls {
                let ev = self
                    .append(EventKind::ToolCall {
                        turn_id: self.turn_id.clone(),
                        call_id: c.id.clone(),
                        tool: c.name.clone(),
                        args: c.args.clone(),
                    })
                    .await?;
                self.call_seqs.insert(c.id.clone(), ev.seq);
            }
            match self.run_tools(&step.calls, &limits).await {
                Ok(()) => {}
                Err(Abort::End(e)) => break e,
                Err(Abort::Err(e)) => return Err(e),
            }
        };
        let turn_id = self.turn_id.clone();
        let finished = matches!(end, End::Done(_));
        let (kind, status) = match end {
            End::Done(stop_reason) => (
                EventKind::TurnFinished {
                    turn_id: turn_id.clone(),
                    stop_reason,
                    usage,
                },
                "finished",
            ),
            End::Failed(class, message) => (
                EventKind::TurnFailed {
                    turn_id: turn_id.clone(),
                    class,
                    message,
                },
                "failed",
            ),
            End::Stopped => (
                EventKind::TurnStopped {
                    turn_id: turn_id.clone(),
                },
                "stopped",
            ),
        };
        self.append(kind).await?;
        self.threads
            .store
            .call(move |db| db.finish_turn(&turn_id, status))
            .await?;
        if let Some(r) = self.threads.router.get() {
            r.spend_changed();
        }
        // Memory extraction runs in the background and never affects the turn (spec:
        // memory-review); it is not started when no extraction model applies.
        if finished && memory::extraction_model(self.threads).is_some() {
            tokio::spawn(memory::extract_after_turn(
                self.threads.clone(),
                memory::FinishedTurn {
                    thread_id: self.thread_id.to_string(),
                    turn_id: self.turn_id.clone(),
                    user_seq: post.user_seq,
                    model: post.model.clone(),
                },
            ));
        }
        Ok(())
    }

    fn time_limit(&self, limits: &AgentLimits) -> End {
        limit(
            "max_turn_seconds",
            format!(
                "the turn ran longer than {} s, not counting approval waits",
                limits.max_turn_seconds
            ),
        )
    }

    /// Journal a complete assistant text after the weekday/date post-check (spec: temporal,
    /// "Answer post-check"): each mismatched weekday is recomputed from its date and recorded
    /// as a `temporal_fix` event before the corrected `assistant_message`.
    async fn commit_answer(&self, text: String) -> Result<()> {
        let today = self.threads.time.now().date();
        let (fixed, fixes) = lh_time::check::fix_weekdays(&text, today);
        for f in fixes {
            tracing::info!(thread = %self.thread_id, original = %f.original, fixed = %f.fixed, "weekday corrected in an answer");
            self.append(EventKind::TemporalFix {
                turn_id: self.turn_id.clone(),
                original: f.original,
                fixed: f.fixed,
            })
            .await?;
        }
        self.append(EventKind::AssistantMessage {
            turn_id: self.turn_id.clone(),
            text: fixed,
            partial: false,
        })
        .await?;
        Ok(())
    }

    /// Deliver messages posted while the turn ran (design §7).
    async fn steer(&self, rx: &mut mpsc::UnboundedReceiver<Post>) -> Result<()> {
        let epoch = self.runner.control.lock().expect("control").epoch;
        while let Ok(p) = rx.try_recv() {
            if p.epoch != epoch {
                continue;
            }
            self.append(EventKind::SteerApplied {
                turn_id: self.turn_id.clone(),
                user_seq: p.user_seq,
            })
            .await?;
        }
        Ok(())
    }

    /// The system prompt with the memory block for the latest user message (spec:
    /// memory-retrieval, "Context for each model call"), journaling `memory_context` when the
    /// set of facts differs from the last one sent in this turn. Retrieval errors are logged
    /// and the call goes out without memory.
    async fn system_with_memory(&mut self, messages: &[Message]) -> Result<String> {
        let mut system = system_prompt();
        let hints = self
            .threads
            .modules
            .off_hints(&self.threads.active_modules(), self.threads.settings.lang());
        if !hints.is_empty() {
            system.push_str("\n\n");
            system.push_str(&hints);
        }
        let query: String = messages
            .iter()
            .rev()
            .find(|m| m.role == Role::User)
            .map(|m| {
                m.parts
                    .iter()
                    .filter_map(|p| match p {
                        Part::Text(t) => Some(t.as_str()),
                        _ => None,
                    })
                    .collect::<Vec<_>>()
                    .join("\n")
            })
            .unwrap_or_default();
        if let Some(w) = &self.workspace {
            system.push_str("\n\n");
            system.push_str(&composer::workspace_block(w));
        }
        if let Some(skills) = self.threads.skills.get()
            && let Some(block) = skills
                .prompt_block(
                    self.workspace
                        .as_ref()
                        .map(|w| std::path::PathBuf::from(&w.path)),
                )
                .await
        {
            system.push_str("\n\n");
            system.push_str(&block);
        }
        if let Some(pid) = &self.project_id
            && let Some(block) = composer::project_block(self.threads, pid).await
        {
            system.push_str("\n\n");
            // under a workspace project the outcome is its «Результат» (spec: workspace-links)
            match block.strip_prefix("Проект: ") {
                Some(rest) if self.workspace.is_some() => {
                    system.push_str("Результат: ");
                    system.push_str(rest);
                }
                _ => system.push_str(&block),
            }
        }
        // the "now" context (and a calendar when the message has a date in it)
        system.push_str("\n\n");
        system.push_str(&self.threads.time.context_block(&query).await);
        let budget = self.threads.settings.current().memory.context_tokens;
        let block = match self
            .threads
            .memory
            .context(
                &query,
                self.local,
                budget,
                self.workspace
                    .as_ref()
                    .map(|w| lh_projects::scope_of(&w.id))
                    .as_deref(),
            )
            .await
        {
            Ok(b) => b,
            Err(e) => {
                tracing::warn!(thread = %self.thread_id, "memory context unavailable: {e}");
                None
            }
        };
        let ids = block
            .as_ref()
            .map(|b| b.fact_ids.clone())
            .unwrap_or_default();
        if let Some(b) = block {
            system.push_str("\n\n");
            system.push_str(&b.text);
        }
        let changed = match &self.memory_ids {
            None => !ids.is_empty(),
            Some(prev) => prev != &ids,
        };
        if changed {
            self.append(EventKind::MemoryContext {
                turn_id: self.turn_id.clone(),
                fact_ids: ids.clone(),
            })
            .await?;
            self.memory_ids = Some(ids);
        }
        Ok(system)
    }

    /// One streamed model call with the history rebuilt from the journal (design §3).
    async fn model_step(&mut self, model: &str, limits: &AgentLimits) -> Result<Step> {
        let events = self.threads.events_after(self.thread_id, 0).await?;
        self.project_id = self.threads.get(self.thread_id).await?.project_id;
        let tid = self.thread_id.to_string();
        self.workspace = self
            .threads
            .store()
            .call(move |db| db.thread_workspace(&tid))
            .await
            .unwrap_or_else(|e| {
                tracing::warn!("thread project unreadable: {e}");
                None
            });
        let messages = history(&events, self.local);
        let system = self.system_with_memory(&messages).await?;
        self.threads
            .tools
            .prepare_dynamic(self.workspace.as_ref().map(|w| w.id.as_str()))
            .await;
        let req = ChatRequest {
            model: model.to_string(),
            system: Some(system),
            messages,
            // module state is read at every model call (spec: module-registry)
            tools: self.threads.tools.specs_in(
                &self.threads.active_modules(),
                self.workspace.as_ref().map(|w| w.id.as_str()),
            ),
            ..ChatRequest::default()
        };
        // turns are interactive: the user is in the conversation (spec: model-routing)
        let route = crate::routing::RouteCtx {
            origin: crate::routing::Origin::Interactive,
            task: "chat".into(),
            workspace: self.workspace.as_ref().map(|w| w.id.clone()),
        };
        let mut stream =
            crate::routing::ROUTE.sync_scope(route, || self.threads.models.stream(req));
        let deadline = tokio::time::sleep(self.remaining(limits));
        tokio::pin!(deadline);
        let mut step = Step {
            text: String::new(),
            calls: Vec::new(),
            usage: TokenUsage::default(),
            end: StepEnd::Stopped,
        };
        step.end = loop {
            let ev = tokio::select! {
                biased;
                _ = self.token.cancelled() => break StepEnd::Stopped,
                _ = &mut deadline => break StepEnd::TimedOut,
                ev = stream.next() => ev,
            };
            match ev {
                Some(Event::TextDelta(t)) => {
                    step.text.push_str(&t);
                    let _ = self.runner.live.send(Live::Delta {
                        turn_id: self.turn_id.clone(),
                        text: t,
                    });
                }
                Some(Event::ToolCall(c)) => step.calls.push(c),
                Some(Event::Usage(u)) => {
                    step.usage = TokenUsage {
                        input_tokens: u.input_tokens,
                        output_tokens: u.output_tokens,
                    }
                }
                Some(Event::Done(r)) => break StepEnd::Done(r.as_str().to_string()),
                Some(Event::Error(e)) => {
                    break StepEnd::Failed(e.kind.as_str().to_string(), e.message);
                }
                None => {
                    break StepEnd::Failed(
                        "server".into(),
                        "model stream ended without a result".into(),
                    );
                }
            }
        };
        drop(stream); // cancels the HTTP request when stopped
        Ok(step)
    }

    fn ctx(&self, call: &ToolCall) -> ToolCtx {
        ToolCtx {
            thread_id: self.thread_id.to_string(),
            turn_id: self.turn_id.clone(),
            call_id: call.id.clone(),
            event_seq: self.call_seqs.get(&call.id).copied().unwrap_or(0),
            model_local: self.local,
            project_id: self.project_id.clone(),
            workspace_id: self.workspace.as_ref().map(|w| w.id.clone()),
            workspace_name: self.workspace.as_ref().map(|w| w.name.clone()),
            lang: self.threads.settings.lang(),
            user_text: self.user_text.clone(),
            done: crate::undo::DoneSink::default(),
        }
    }

    async fn record(&mut self, call: &ToolCall, o: Outcome) -> Result<()> {
        if o.untrusted {
            self.untrusted_seen = true;
        }
        self.append(EventKind::ToolResult {
            turn_id: self.turn_id.clone(),
            call_id: call.id.clone(),
            tool: call.name.clone(),
            content: o.content,
            is_error: o.is_error,
            duration_ms: o.duration.as_millis() as u64,
            untrusted: o.untrusted,
            original_bytes: o.original_bytes,
        })
        .await?;
        Ok(())
    }

    /// Execute one model answer's tool calls: all-`read` batches concurrently, anything else
    /// one at a time with approvals. Results are journaled in call order.
    async fn run_tools(
        &mut self,
        calls: &[ToolCall],
        limits: &AgentLimits,
    ) -> std::result::Result<(), Abort> {
        let reg = self.threads.tools.clone();
        // read tools see it too (`speak` runs only when asked; change add-tts)
        self.user_text = self.latest_user_text().await?;
        // Read calls run together unless one of them must ask (a project policy).
        let asks: Vec<Option<String>> = calls
            .iter()
            .map(|c| {
                if reg.risk(&c.name) == Risk::Read && reg.check(&c.name, &c.args).is_ok() {
                    reg.asks_in(&c.name, &c.args, &self.ctx(c))
                } else {
                    None
                }
            })
            .collect();
        if calls.iter().all(|c| reg.risk(&c.name) == Risk::Read) && asks.iter().all(Option::is_none)
        {
            let active = self.threads.active_modules();
            let ctxs: Vec<ToolCtx> = calls.iter().map(|c| self.ctx(c)).collect();
            let all = futures::future::join_all(
                calls
                    .iter()
                    .zip(&ctxs)
                    .map(|(c, ctx)| reg.execute_in(&c.name, c.args.clone(), ctx, &active)),
            );
            let outcomes = tokio::select! {
                biased;
                _ = self.token.cancelled() => return Err(Abort::End(End::Stopped)),
                _ = tokio::time::sleep(self.remaining(limits)) => {
                    return Err(Abort::End(self.time_limit(limits)));
                }
                o = all => o,
            };
            for (c, o) in calls.iter().zip(outcomes) {
                self.record(c, o).await?;
            }
            return Ok(());
        }
        let untrusted_before = self.untrusted_seen;
        // 1. Check and describe every call; the ones that must ask are asked together, in
        //    one card (change undoable-actions).
        let mut plans: Vec<Plan> = Vec::with_capacity(calls.len());
        for (c, policy_reason) in calls.iter().zip(asks) {
            let risk = reg.risk(&c.name);
            let asks = policy_reason.is_some();
            let active = self.threads.active_modules();
            // Unknown tools and invalid arguments never reach the user: they fail when run.
            let valid = reg.check_in(&c.name, &c.args, &active).is_ok();
            if !valid || (risk == Risk::Read && !asks) {
                plans.push(Plan::Run);
                continue;
            }
            // Risky calls are checked and described (diff, command) before anyone is asked;
            // a call that cannot run fails at once instead of asking the user (design §3).
            let ctx = self.ctx(c);
            let details = match reg.prepare_in(&c.name, &c.args, &ctx) {
                Ok(d) => d,
                Err(e) => {
                    plans.push(Plan::Fail(e));
                    continue;
                }
            };
            let quiet = !asks
                && !(risk == Risk::External && self.untrusted_seen)
                && reg.without_asking(&c.name, &c.args, &ctx);
            if quiet || !self.needs_approval(&c.name, risk).await? {
                plans.push(Plan::Run);
                continue;
            }
            let reason = match policy_reason {
                Some(r) => Some(r),
                None => self.untrusted_reason(c, risk).await?,
            };
            plans.push(Plan::Ask(details, reason));
        }
        let ask: Vec<(&ToolCall, Risk, Option<String>, Option<String>)> = calls
            .iter()
            .zip(&plans)
            .filter_map(|(c, p)| match p {
                Plan::Ask(d, r) => Some((c, reg.risk(&c.name), d.clone(), r.clone())),
                _ => None,
            })
            .collect();
        let mut decisions: HashMap<String, Decision> = HashMap::new();
        if !ask.is_empty() {
            match self.wait_approvals(&ask).await? {
                Some(d) => decisions = d,
                None => return Err(Abort::End(End::Stopped)),
            }
        }
        // 2. Run in call order.
        for (c, plan) in calls.iter().zip(plans) {
            let risk = reg.risk(&c.name);
            let fail = match plan {
                Plan::Fail(e) => Some(e),
                Plan::Ask(..) if decisions.get(&c.id) == Some(&Decision::Deny) => {
                    Some(DENIED.into())
                }
                Plan::Ask(..) => None,
                // An untrusted result earlier in this batch: an external call asks again.
                Plan::Run if risk == Risk::External && self.untrusted_seen && !untrusted_before => {
                    let reason = self.untrusted_reason(c, risk).await?.or_else(|| {
                        Some(
                            lh_core::i18n::t(self.ctx(c).lang, "approval.reason.untrusted")
                                .to_string(),
                        )
                    });
                    let details = reg
                        .prepare_in(&c.name, &c.args, &self.ctx(c))
                        .ok()
                        .flatten();
                    match self.wait_approvals(&[(c, risk, details, reason)]).await? {
                        Some(d) if d.get(&c.id) == Some(&Decision::Deny) => Some(DENIED.into()),
                        Some(_) => None,
                        None => return Err(Abort::End(End::Stopped)),
                    }
                }
                Plan::Run => None,
            };
            if let Some(content) = fail {
                self.record(
                    c,
                    Outcome {
                        content,
                        is_error: true,
                        original_bytes: None,
                        untrusted: false,
                        duration: Duration::ZERO,
                    },
                )
                .await?;
                continue;
            }
            let ctx = self.ctx(c);
            // Module state is read again for every call: an earlier call of this batch (or the
            // user, while an approval waited) may have turned a module off.
            let active = self.threads.active_modules();
            let o = tokio::select! {
                biased;
                _ = self.token.cancelled() => return Err(Abort::End(End::Stopped)),
                _ = tokio::time::sleep(self.remaining(limits)) => {
                    return Err(Abort::End(self.time_limit(limits)));
                }
                o = reg.execute_in(&c.name, c.args.clone(), &ctx, &active) => o,
            };
            let ok = !o.is_error;
            self.record(c, o).await?;
            let done = ctx.done.take();
            if ok {
                self.report_done(c, done).await?;
            }
        }
        Ok(())
    }

    /// The text of the latest user message in the thread.
    async fn latest_user_text(&self) -> Result<String> {
        let events = self.threads.events_after(self.thread_id, 0).await?;
        Ok(events
            .iter()
            .rev()
            .find_map(|e| match &e.kind {
                EventKind::UserMessage { text, .. } => Some(text.clone()),
                _ => None,
            })
            .unwrap_or_default())
    }

    /// Journal `action_done` for what a call did, storing each inverse operation for
    /// [`crate::undo::UNDO_WINDOW_MINUTES`] (change undoable-actions).
    async fn report_done(&self, c: &ToolCall, done: Vec<crate::undo::Done>) -> Result<()> {
        for d in done {
            let (undo_id, expires_at) = match &d.op {
                Some(op) => {
                    let n = crate::store::undo::NewUndo {
                        thread_id: self.thread_id.to_string(),
                        turn_id: self.turn_id.clone(),
                        call_id: c.id.clone(),
                        tool: c.name.clone(),
                        summary: d.summary.clone(),
                        op: serde_json::to_string(op)
                            .map_err(|e| ThreadsError::Internal(e.to_string()))?,
                        window_us: crate::undo::UNDO_WINDOW_MINUTES * 60 * 1_000_000,
                    };
                    let e = self
                        .threads
                        .store
                        .call(move |db| db.insert_undo(&n))
                        .await?;
                    (Some(e.id), Some(e.expires_at))
                }
                None => (None, None),
            };
            self.append(EventKind::ActionDone {
                turn_id: self.turn_id.clone(),
                call_id: c.id.clone(),
                tool: c.name.clone(),
                summary: d.summary,
                undo_id,
                expires_at,
            })
            .await?;
        }
        Ok(())
    }

    /// `write`/`external` calls ask unless `allow_thread` was given for the tool; `external`
    /// calls after untrusted content in this turn always ask (design §5, §6).
    async fn needs_approval(&self, tool: &str, risk: Risk) -> Result<bool> {
        if risk == Risk::External && self.untrusted_seen || self.threads.tools.always_ask(tool) {
            return Ok(true);
        }
        Ok(!self.granted(tool).await?)
    }

    /// `allow_thread` in this thread or `allow_project` in its project is in force for `tool`.
    async fn granted(&self, tool: &str) -> Result<bool> {
        if let Some(ws) = &self.workspace {
            let (id, t) = (ws.id.clone(), tool.to_string());
            if self
                .threads
                .store
                .call(move |db| db.has_project_grant(&id, &t))
                .await?
            {
                return Ok(true);
            }
        }
        let events = self.threads.events_after(self.thread_id, 0).await?;
        Ok(thread_grants(&events).contains(tool))
    }

    /// The card's reason when the untrusted-content rule asks although `allow_thread` was given
    /// for the tool (spec: agent-loop, "Untrusted content rule").
    async fn untrusted_reason(&self, c: &ToolCall, risk: Risk) -> Result<Option<String>> {
        if !(risk == Risk::External && self.untrusted_seen)
            || self.threads.tools.always_ask(&c.name)
        {
            return Ok(None);
        }
        Ok(self
            .granted(&c.name)
            .await?
            .then(|| lh_core::i18n::t(self.ctx(c).lang, "approval.reason.untrusted").to_string()))
    }

    /// Journal the requests (one card when there are several), wait for the user or a stop;
    /// `None` when stopped. Each answer is journaled as it comes; `allow_project` in a thread
    /// with a project stores a project grant, without a project it counts as `allow_thread`.
    async fn wait_approvals(
        &mut self,
        ask: &[(&ToolCall, Risk, Option<String>, Option<String>)],
    ) -> Result<Option<HashMap<String, Decision>>> {
        let mut rxs = futures::stream::FuturesUnordered::new();
        // register before the requests are visible, so an immediate answer finds them
        for (c, ..) in ask {
            let (tx, rx) = oneshot::channel();
            self.runner
                .approvals
                .lock()
                .expect("approvals")
                .insert(c.id.clone(), tx);
            let id = c.id.clone();
            rxs.push(async move { (id, rx.await.ok()) });
        }
        // status first: whoever sees the request already sees the thread waiting
        self.threads
            .set_status(self.thread_id, ThreadStatus::WaitingApproval)
            .await?;
        let batch = (ask.len() > 1).then(|| {
            Box::new(lh_proto::ApprovalBatch {
                id: uuid::Uuid::now_v7().to_string(),
                size: ask.len() as u32,
            })
        });
        let project = self.workspace.as_ref().map(|w| w.name.clone());
        for (c, risk, details, reason) in ask {
            self.append(EventKind::ApprovalRequested {
                turn_id: self.turn_id.clone(),
                call_id: c.id.clone(),
                tool: c.name.clone(),
                args: c.args.clone(),
                risk: *risk,
                details: details.clone(),
                reason: reason.clone(),
                batch: batch.clone(),
                project: project.clone(),
            })
            .await?;
        }
        self.clock.pause();
        let mut got: HashMap<String, Decision> = HashMap::new();
        let mut stopped = false;
        while got.len() < ask.len() {
            let next = tokio::select! {
                biased;
                _ = self.token.cancelled() => None,
                n = futures::StreamExt::next(&mut rxs) => n,
            };
            let Some((id, d)) = next else {
                stopped = true;
                break;
            };
            let Some(mut d) = d else {
                stopped = true;
                break;
            };
            let tool = ask
                .iter()
                .find(|a| a.0.id == id)
                .map(|a| a.0.name.clone())
                .unwrap_or_default();
            if d == Decision::AllowProject {
                match &self.workspace {
                    Some(ws) => {
                        let (wid, t) = (ws.id.clone(), tool.clone());
                        self.threads
                            .store
                            .call(move |db| db.put_project_grant(&wid, &t))
                            .await?;
                    }
                    None => d = Decision::AllowThread,
                }
            }
            self.runner.approvals.lock().expect("approvals").remove(&id);
            self.append(EventKind::ApprovalResolved {
                turn_id: self.turn_id.clone(),
                call_id: id.clone(),
                tool,
                decision: d,
            })
            .await?;
            got.insert(id, d);
        }
        self.clock.resume();
        if stopped {
            for (c, ..) in ask {
                if got.contains_key(&c.id) {
                    continue;
                }
                self.runner
                    .approvals
                    .lock()
                    .expect("approvals")
                    .remove(&c.id);
                self.append(EventKind::ApprovalResolved {
                    turn_id: self.turn_id.clone(),
                    call_id: c.id.clone(),
                    tool: c.name.clone(),
                    decision: Decision::Deny,
                })
                .await?;
            }
            return Ok(None);
        }
        self.threads
            .set_status(self.thread_id, ThreadStatus::Running)
            .await?;
        Ok(Some(got))
    }
}

/// What the runner does with one call of a batch.
enum Plan {
    Run,
    /// Fails without asking (the error from `prepare`).
    Fail(String),
    /// Asks: details and reason for the card.
    Ask(Option<String>, Option<String>),
}

/// Tools allowed for the whole thread, rebuilt from the journal in order (design §5): an
/// `allow_thread` grants, a later `grant_revoked` takes it back.
pub fn thread_grants(events: &[ThreadEvent]) -> HashSet<&str> {
    grants_in_force(events).into_iter().map(|e| e.0).collect()
}

/// The grants in force with the event that granted each: `(tool, seq, ts)`, in grant order.
pub fn grants_in_force(events: &[ThreadEvent]) -> Vec<(&str, u64, &str)> {
    let mut out: Vec<(&str, u64, &str)> = Vec::new();
    for e in events {
        match &e.kind {
            EventKind::ApprovalResolved {
                tool,
                decision: Decision::AllowThread,
                ..
            } => {
                if !out.iter().any(|g| g.0 == tool.as_str()) {
                    out.push((tool, e.seq, &e.ts));
                }
            }
            EventKind::GrantRevoked { tool } => out.retain(|g| g.0 != tool.as_str()),
            _ => {}
        }
    }
    out
}

/// Result given to the model for a call whose turn ended before it produced one.
pub const NO_RESULT: &str = "the turn ended before this tool call produced a result";

/// Builds the model history: assistant steps (text and tool calls), tool results, users.
#[derive(Default)]
struct HistoryBuilder {
    out: Vec<Message>,
    asst: Vec<Part>,
    /// Call ids of the open assistant step, in order.
    calls: Vec<String>,
    results: HashMap<String, Part>,
    /// Summaries of actions the user undid since the last user message.
    undone: Vec<String>,
}

impl HistoryBuilder {
    /// Close the current assistant step: the assistant message, then one tool message with a
    /// result for every call (synthesized when missing), in call order.
    fn flush(&mut self) {
        if !self.asst.is_empty() {
            self.out
                .push(Message::assistant(std::mem::take(&mut self.asst)));
        }
        if !self.calls.is_empty() {
            let parts = self
                .calls
                .drain(..)
                .map(|id| {
                    self.results
                        .remove(&id)
                        .unwrap_or_else(|| Part::ToolResult {
                            call_id: id,
                            content: NO_RESULT.into(),
                            is_error: true,
                        })
                })
                .collect();
            self.out.push(Message {
                role: Role::Tool,
                parts,
            });
        }
        self.results.clear();
    }

    fn user(&mut self, text: &str) {
        self.flush();
        if self.undone.is_empty() {
            self.out.push(Message::user(text));
        } else {
            let notes: Vec<String> = self
                .undone
                .drain(..)
                .map(|s| format!("[The user undid this action: {s}]"))
                .collect();
            self.out
                .push(Message::user(&format!("{}\n\n{text}", notes.join("\n"))));
        }
    }

    /// Whether the current step already has results (so new assistant output is a new step).
    fn step_done(&self) -> bool {
        !self.results.is_empty()
    }
}

/// Note given to a cloud model in place of context that holds a private fact.
pub const PRIVATE_CONTEXT_OMITTED: &str = "[Контекст от пользователя скрыт: он содержит личный факт, который отправляется только локальной модели]";

/// The model's text of a `user_message`: the text, then the tool hint, then the resolved
/// context.
fn user_text(k: &EventKind, local: bool) -> String {
    let EventKind::UserMessage {
        text,
        tool_hint,
        context,
        context_private,
        ..
    } = k
    else {
        return String::new();
    };
    let mut s = text.clone();
    if let Some(t) = tool_hint {
        s.push_str(&format!(
            "\n\n[The user asked to use the tool `{t}` for this message. Approval rules still apply.]"
        ));
    }
    if let Some(c) = context {
        s.push_str("\n\n");
        s.push_str(if *context_private && !local {
            PRIVATE_CONTEXT_OMITTED
        } else {
            c
        });
    }
    s
}

/// Conversation history from the journal (design §3): user messages where their turn started
/// or where they were steered in, assistant text and tool calls of every step, tool results
/// (truncation note, untrusted data blocks). Messages left in the queue by a stop come after
/// the stopped turn; messages posted during a still running turn are left out until steered.
///
/// A user message carries its tool hint and resolved context (spec: composer-context); context
/// holding a private fact is replaced by a note unless `local`.
pub fn history(events: &[ThreadEvent], local: bool) -> Vec<Message> {
    let mut placed: HashSet<u64> = HashSet::new();
    let mut texts: HashMap<u64, String> = HashMap::new();
    for e in events {
        match &e.kind {
            k @ EventKind::UserMessage { .. } => {
                texts.insert(e.seq, user_text(k, local));
            }
            EventKind::TurnStarted { user_seq, .. } | EventKind::SteerApplied { user_seq, .. } => {
                placed.insert(*user_seq);
            }
            _ => {}
        }
    }
    let mut b = HistoryBuilder::default();
    let mut in_turn = false;
    let mut deferred: Vec<&str> = Vec::new();
    let text_of = |seq: &u64| texts.get(seq).map(String::as_str).unwrap_or_default();
    for e in events {
        match &e.kind {
            EventKind::UserMessage { .. } => {
                if placed.contains(&e.seq) {
                } else if in_turn {
                    deferred.push(text_of(&e.seq));
                } else {
                    b.user(text_of(&e.seq));
                }
            }
            EventKind::TurnStarted { user_seq, .. } => {
                in_turn = true;
                b.user(text_of(user_seq));
            }
            EventKind::SteerApplied { user_seq, .. } => {
                b.user(text_of(user_seq));
            }
            EventKind::AssistantMessage { text, .. } => {
                if b.step_done() {
                    b.flush();
                }
                if !text.is_empty() {
                    b.asst.push(Part::Text(text.clone()));
                }
            }
            EventKind::ToolCall {
                call_id,
                tool,
                args,
                ..
            } => {
                if b.step_done() {
                    b.flush();
                }
                b.asst.push(Part::ToolCall(ToolCall {
                    id: call_id.clone(),
                    name: tool.clone(),
                    args: args.clone(),
                }));
                b.calls.push(call_id.clone());
            }
            EventKind::ToolResult {
                call_id,
                tool,
                content,
                is_error,
                untrusted,
                original_bytes,
                ..
            } => {
                b.results.insert(
                    call_id.clone(),
                    Part::ToolResult {
                        call_id: call_id.clone(),
                        content: tools::for_model(tool, content, *original_bytes, *untrusted),
                        is_error: *is_error,
                    },
                );
            }
            EventKind::TurnFinished { .. }
            | EventKind::TurnFailed { .. }
            | EventKind::TurnStopped { .. } => {
                b.flush();
                in_turn = false;
                for t in deferred.drain(..) {
                    b.user(t);
                }
            }
            EventKind::ApprovalRequested { .. }
            | EventKind::ApprovalResolved { .. }
            | EventKind::MemoryContext { .. }
            | EventKind::TemporalFix { .. }
            | EventKind::GrantRevoked { .. }
            | EventKind::ActionDone { .. } => {}
            // The model learns what the user undid with the next user message.
            EventKind::ActionUndone { summary, .. } => b.undone.push(summary.clone()),
        }
    }
    b.flush();
    b.out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn ev(seq: u64, kind: EventKind) -> ThreadEvent {
        ThreadEvent {
            seq,
            ts: String::new(),
            kind,
        }
    }

    fn started(t: &str, user_seq: u64) -> EventKind {
        EventKind::TurnStarted {
            turn_id: t.into(),
            model: "m".into(),
            user_seq,
        }
    }

    fn answer(t: &str, text: &str) -> EventKind {
        EventKind::AssistantMessage {
            turn_id: t.into(),
            text: text.into(),
            partial: false,
        }
    }

    fn finished(t: &str) -> EventKind {
        EventKind::TurnFinished {
            turn_id: t.into(),
            stop_reason: "end_turn".into(),
            usage: TokenUsage::default(),
        }
    }

    fn user(text: &str) -> EventKind {
        EventKind::user(text)
    }

    fn shape(h: &[Message]) -> Vec<String> {
        h.iter()
            .map(|m| {
                let parts: Vec<String> = m
                    .parts
                    .iter()
                    .map(|p| match p {
                        Part::Text(t) => t.clone(),
                        Part::ToolCall(c) => format!("call:{}", c.id),
                        Part::ToolResult { call_id, .. } => format!("result:{call_id}"),
                    })
                    .collect();
                format!("{:?}:{}", m.role, parts.join(","))
            })
            .collect()
    }

    #[test]
    fn history_pairs_answers_with_their_question() {
        // q1, turn1 started, q2 (posted during the final answer), answer1, finished1,
        // turn2 started for q2, q3 posted while turn 2 runs (not yet steered)
        let events = vec![
            ev(1, user("q1")),
            ev(2, started("t1", 1)),
            ev(3, user("q2")),
            ev(4, answer("t1", "a1")),
            ev(5, finished("t1")),
            ev(6, started("t2", 3)),
            ev(7, user("q3")),
        ];
        assert_eq!(
            shape(&history(&events, false)),
            ["User:q1", "Assistant:a1", "User:q2"]
        );
    }

    #[test]
    fn history_with_tools_and_steering() {
        let call = |id: &str| EventKind::ToolCall {
            turn_id: "t".into(),
            call_id: id.into(),
            tool: "time_now".into(),
            args: json!({}),
        };
        let result = |id: &str| EventKind::ToolResult {
            turn_id: "t".into(),
            call_id: id.into(),
            tool: "time_now".into(),
            content: "r".into(),
            is_error: false,
            duration_ms: 1,
            untrusted: false,
            original_bytes: None,
        };
        let events = vec![
            ev(1, user("q")),
            ev(2, started("t", 1)),
            ev(3, answer("t", "let me check")),
            ev(4, call("c1")),
            ev(5, call("c2")),
            ev(6, user("use UTC")),
            ev(7, result("c1")),
            ev(8, result("c2")),
            ev(
                9,
                EventKind::SteerApplied {
                    turn_id: "t".into(),
                    user_seq: 6,
                },
            ),
            ev(10, call("c3")),
            ev(
                11,
                EventKind::TurnStopped {
                    turn_id: "t".into(),
                },
            ),
        ];
        let h = history(&events, false);
        assert_eq!(
            shape(&h),
            [
                "User:q",
                "Assistant:let me check,call:c1,call:c2",
                "Tool:result:c1,result:c2",
                "User:use UTC",
                "Assistant:call:c3",
                "Tool:result:c3",
            ]
        );
        // the call cut off by the stop gets a synthesized error result
        assert!(matches!(
            &h[5].parts[0],
            Part::ToolResult { content, is_error: true, .. } if content == NO_RESULT
        ));
    }

    #[test]
    fn grants_rebuilt_from_journal() {
        let events = vec![ev(
            1,
            EventKind::ApprovalResolved {
                turn_id: "t".into(),
                call_id: "c".into(),
                tool: "note_write".into(),
                decision: Decision::AllowThread,
            },
        )];
        assert!(thread_grants(&events).contains("note_write"));
        assert!(thread_grants(&events[..0]).is_empty());
    }
}
