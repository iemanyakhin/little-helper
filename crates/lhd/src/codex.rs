//! Code tasks through the Codex app-server (change add-codex-executor; spec: codex-executor;
//! ADR 0006 §4).
//!
//! A job runs `codex app-server` over stdio in a `code` project: `initialize` (+ `initialized`),
//! login with Little Helper's ChatGPT sign-in (`account/login/start {type: chatgptAuthTokens}`,
//! `CODEX_HOME` in the data folder so the user's own Codex login and config stay untouched),
//! `thread/start` and `turn/start` in the project folder, then notifications until
//! `turn/completed`. Codex's approval requests (commands, file changes) wait for the user's
//! decision through the API; `account/chatgptAuthTokens/refresh` is answered with fresh tokens.
//! Protocol checked against `codex app-server generate-ts` of codex-cli 0.169.1 (JSON-RPC lines
//! without the `jsonrpc` field).
//!
//! Sandbox mapping (never `danger-full-access`): default `workspace-write` with the project as
//! the only writable root and network off unless `codex.yaml` turns it on and the project's
//! `policy.shell_run_network` does not forbid it; `read_only` jobs use `read-only`. Approval
//! policy `on-request`: Codex asks when it wants to leave the sandbox.
//!
//! Routing: a job is `agent` work of task `code`; the ChatGPT plan's use terms must allow agent
//! work, and a requested `auto`/`class:`/`chatgpt/<model>` is resolved by the router (a model of
//! another provider cannot run in Codex and leaves Codex's default model).
//!
//! Defaults (change fix-codex-defaults): without `auth` in `codex.yaml` a sign-in that cannot log
//! Codex in (no account id) falls back to Codex's own login when `~/.codex/auth.json` exists. The
//! model is checked against `model/list`: one Codex does not offer (also Codex's configured
//! model, read with `config/read`) becomes the list's default, and a model refused as «not
//! supported» is retried once with another and remembered.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures::future::BoxFuture;
use lh_proto::code::{CodeApproval, CodeEvent, CodeJob, CodeJobList, NewCodeJob};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt};
use tokio::sync::{mpsc, oneshot};

use crate::routing::{Origin, RouteCtx, Router};
use crate::store::format_ts;
use crate::workspaces::Workspaces;

/// Executor settings in the config directory.
pub const CONFIG_FILE: &str = "codex.yaml";
/// How long one protocol request may take before the turn starts.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(60);
/// Events kept per job.
const MAX_EVENTS: usize = 2000;
/// Jobs kept in memory.
const MAX_JOBS: usize = 50;
/// Why a sign-in without an account id cannot log Codex in.
const NO_ACCOUNT_ID: &str = "the ChatGPT sign-in carries no account id for Codex; set `auth: codex` in codex.yaml to use Codex's own login";

#[derive(Debug, thiserror::Error)]
pub enum CodeError {
    #[error("{0}")]
    Invalid(String),
    #[error("{0}")]
    NotFound(String),
    #[error("{0}")]
    Conflict(String),
    #[error("{0}")]
    Unavailable(String),
}

impl CodeError {
    pub fn code(&self) -> &'static str {
        match self {
            CodeError::Invalid(_) => "invalid_request",
            CodeError::NotFound(_) => "not_found",
            CodeError::Conflict(_) => "conflict",
            CodeError::Unavailable(_) => "codex_unavailable",
        }
    }
}

pub type Result<T> = std::result::Result<T, CodeError>;

/// `codex.yaml`.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct CodexConfig {
    /// The Codex program (default: found by `lh_platform::paths::codex_binary`).
    pub command: Option<String>,
    /// Arguments (default `["app-server"]`).
    pub args: Option<Vec<String>>,
    /// `siwc` (Little Helper's ChatGPT sign-in) or `codex` (Codex's own login in `~/.codex`).
    /// Unset: `siwc`, or `codex` when the sign-in cannot log Codex in and Codex has a login.
    pub auth: Option<String>,
    /// Default model of jobs.
    pub model: Option<String>,
    /// Network inside the sandbox (default off).
    pub network: Option<bool>,
}

pub fn read_config(dir: &Path) -> std::result::Result<CodexConfig, String> {
    let p = dir.join(CONFIG_FILE);
    let c: CodexConfig = match std::fs::read_to_string(&p) {
        Ok(t) if t.trim().is_empty() => CodexConfig::default(),
        Ok(t) => serde_norway::from_str(&t).map_err(|e| format!("{}: {e}", p.display()))?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => CodexConfig::default(),
        Err(e) => return Err(format!("{}: {e}", p.display())),
    };
    if let Some(a) = &c.auth
        && !matches!(a.as_str(), "siwc" | "codex")
    {
        return Err(format!("{}: auth must be siwc or codex", p.display()));
    }
    Ok(c)
}

/// Tokens for `chatgptAuthTokens`.
pub struct CodexTokens {
    pub access_token: String,
    /// The ChatGPT account id Codex needs; `None` when the sign-in's token carries none.
    pub account_id: Option<String>,
    pub plan: Option<String>,
}

/// Where the ChatGPT tokens for Codex come from (the daemon's sign-in; a fake in tests).
pub trait CodexAuth: Send + Sync {
    fn tokens(&self) -> BoxFuture<'_, std::result::Result<CodexTokens, String>>;
}

/// The daemon's ChatGPT sign-in as a token source for Codex.
pub struct SiwcAuth(pub Arc<lh_models::auth::chatgpt::ChatgptAuth>);

impl CodexAuth for SiwcAuth {
    fn tokens(&self) -> BoxFuture<'_, std::result::Result<CodexTokens, String>> {
        Box::pin(async move {
            let (t, account_id, plan) = self.0.codex_tokens().await.map_err(|e| e.to_string())?;
            Ok(CodexTokens {
                access_token: t.expose().to_string(),
                account_id,
                plan,
            })
        })
    }
}

/// One running or finished job.
struct Job {
    state: Mutex<CodeJob>,
    /// Decisions awaited by approval id.
    decisions: Mutex<HashMap<String, oneshot::Sender<String>>>,
    stop: Mutex<Option<oneshot::Sender<()>>>,
    seq: AtomicU64,
}

impl Job {
    fn event(&self, kind: &str, text: impl Into<String>) {
        let text = text.into();
        let mut s = self.state.lock().expect("job");
        let seq = self.seq.fetch_add(1, Ordering::SeqCst) + 1;
        // streamed agent text joins the previous message event, which moves to the
        // new seq so that pollers with `?after=` receive the grown text again (#25)
        if kind == "message"
            && let Some(last) = s.events.last_mut()
            && last.kind == "message"
        {
            last.text.push_str(&text);
            last.seq = seq;
            return;
        }
        s.events.push(CodeEvent {
            seq,
            kind: kind.into(),
            text,
        });
        if s.events.len() > MAX_EVENTS {
            s.events.remove(0);
        }
    }

    fn set_status(&self, st: &str) {
        let changed = {
            let mut s = self.state.lock().expect("job");
            let changed = s.status != st;
            s.status = st.into();
            changed
        };
        if changed {
            self.event("status", st);
        }
    }

    fn snapshot(&self, after: u64) -> CodeJob {
        let mut j = self.state.lock().expect("job").clone();
        j.events.retain(|e| e.seq > after);
        j
    }
}

/// The code task executor.
pub struct Codex {
    config_dir: PathBuf,
    data_dir: PathBuf,
    home: PathBuf,
    /// Codex's own folder (`~/.codex`), whose `auth.json` makes `auth: codex` possible.
    codex_user_dir: PathBuf,
    workspaces: Arc<Workspaces>,
    router: Arc<Router>,
    auth: Option<Arc<dyn CodexAuth>>,
    jobs: Mutex<BTreeMap<String, Arc<Job>>>,
    /// Models Codex refused as not supported for the account (kept until the daemon restarts).
    unsupported: Arc<Mutex<HashSet<String>>>,
}

fn now() -> String {
    format_ts(jiff::Timestamp::now().as_microsecond())
}

impl Codex {
    pub fn new(
        config_dir: PathBuf,
        data_dir: PathBuf,
        home: PathBuf,
        codex_user_dir: PathBuf,
        workspaces: Arc<Workspaces>,
        router: Arc<Router>,
        auth: Option<Arc<dyn CodexAuth>>,
    ) -> Codex {
        Codex {
            config_dir,
            data_dir,
            home,
            codex_user_dir,
            workspaces,
            router,
            auth,
            jobs: Mutex::new(BTreeMap::new()),
            unsupported: Arc::new(Mutex::new(HashSet::new())),
        }
    }

    fn job(&self, id: &str) -> Result<Arc<Job>> {
        self.jobs
            .lock()
            .expect("jobs")
            .get(id)
            .cloned()
            .ok_or_else(|| CodeError::NotFound(format!("no code job `{id}`")))
    }

    /// `GET /v1/code/jobs`: newest first, without events.
    pub fn list(&self) -> CodeJobList {
        let jobs = self.jobs.lock().expect("jobs");
        let mut v: Vec<CodeJob> = jobs.values().map(|j| j.snapshot(u64::MAX)).collect();
        v.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        CodeJobList { jobs: v }
    }

    /// `GET /v1/code/jobs/{id}?after=`.
    pub fn get(&self, id: &str, after: u64) -> Result<CodeJob> {
        Ok(self.job(id)?.snapshot(after))
    }

    /// `POST /v1/code/jobs/{id}/approvals/{approval}`.
    pub fn decide(&self, id: &str, approval: &str, decision: &str) -> Result<CodeJob> {
        let wire = match decision {
            "accept" => "accept",
            "accept_for_session" => "acceptForSession",
            "decline" => "decline",
            "cancel" => "cancel",
            d => {
                return Err(CodeError::Invalid(format!(
                    "unknown decision `{d}`; use accept, accept_for_session, decline or cancel"
                )));
            }
        };
        let job = self.job(id)?;
        let tx = job
            .decisions
            .lock()
            .expect("decisions")
            .remove(approval)
            .ok_or_else(|| CodeError::NotFound(format!("no pending approval `{approval}`")))?;
        let _ = tx.send(wire.to_string());
        job.event("approval", format!("{approval}: {decision}"));
        Ok(job.snapshot(0))
    }

    /// `POST /v1/code/jobs/{id}/stop`: interrupt the turn.
    pub fn stop(&self, id: &str) -> Result<CodeJob> {
        let job = self.job(id)?;
        if let Some(tx) = job.stop.lock().expect("stop").take() {
            let _ = tx.send(());
        }
        // pending approvals are cancelled
        for (_, tx) in job.decisions.lock().expect("decisions").drain() {
            let _ = tx.send("cancel".into());
        }
        Ok(job.snapshot(0))
    }

    /// `POST /v1/code/jobs`: check the project, auth and terms, then run the job in the
    /// background.
    pub async fn start(&self, req: NewCodeJob) -> Result<CodeJob> {
        if req.task.trim().is_empty() {
            return Err(CodeError::Invalid("`task` must not be empty".into()));
        }
        let row = self
            .workspaces
            .row(&req.workspace)
            .await
            .map_err(|e| CodeError::NotFound(e.to_string()))?;
        let dir = PathBuf::from(&row.path);
        let manifest = lh_projects::manifest::Manifest::read(&dir)
            .ok()
            .flatten()
            .ok_or_else(|| {
                CodeError::Invalid(format!("project `{}` has no .lh/project.yaml", row.name))
            })?;
        if manifest.template.as_deref() != Some("code") {
            return Err(CodeError::Invalid(format!(
                "code tasks run only in code projects; `{}` uses the template `{}` (create one with `lh new --template code <name>`)",
                row.name,
                manifest.template.as_deref().unwrap_or("none")
            )));
        }
        if manifest.policy.privacy == "local-only" {
            return Err(CodeError::Invalid(format!(
                "project `{}` is local-only; Codex sends code to OpenAI",
                row.name
            )));
        }
        let cfg = read_config(&self.config_dir).map_err(CodeError::Invalid)?;
        let mut notes = Vec::new();
        let auth = match cfg.auth.as_deref() {
            Some("codex") => "codex".to_string(),
            explicit => {
                // the default falls back to Codex's own login when the sign-in cannot log
                // Codex in; an explicit `auth: siwc` stays strict
                let problem = match &self.auth {
                    None => Some((
                        CodeError::Unavailable(
                            "no ChatGPT sign-in for Codex: run `lh login chatgpt`".into(),
                        ),
                        "there is no ChatGPT sign-in",
                    )),
                    Some(a) => match a.tokens().await {
                        Ok(t) if t.account_id.is_some() => None,
                        Ok(_) => Some((
                            CodeError::Unavailable(NO_ACCOUNT_ID.into()),
                            "the ChatGPT sign-in carries no account id for Codex",
                        )),
                        Err(e) => Some((
                            CodeError::Unavailable(format!(
                                "the ChatGPT sign-in cannot log Codex in: {e}"
                            )),
                            "the ChatGPT sign-in cannot log Codex in",
                        )),
                    },
                };
                match problem {
                    None => "siwc".to_string(),
                    Some((e, why))
                        if explicit.is_none()
                            && self.codex_user_dir.join("auth.json").is_file() =>
                    {
                        tracing::info!(reason = %e, "code task falls back to Codex's own login");
                        notes.push(format!(
                            "{why}; using Codex's own login ({}) — set `auth: codex` in codex.yaml to make it permanent",
                            self.codex_user_dir.display()
                        ));
                        "codex".to_string()
                    }
                    Some((e, _)) => return Err(e),
                }
            }
        };
        let ctx = RouteCtx {
            origin: Origin::Agent,
            task: "code".into(),
            workspace: Some(row.id.clone()),
        };
        // the ChatGPT plan must allow agent work (policy.yaml `keys`)
        let (policy, _) = self.router.policy();
        let term = crate::routing::term_for(
            &policy,
            &crate::threads::ModelFacts {
                provider: "chatgpt".into(),
                subscription: Some("chatgpt".into()),
                ..Default::default()
            },
        );
        if term == "interactive" {
            return Err(CodeError::Invalid(
                "the ChatGPT plan is limited to interactive turns in policy.yaml (keys.chatgpt); code tasks are agent work".into(),
            ));
        }
        let requested = req.model.clone().or(cfg.model.clone());
        let model = match requested.as_deref().map(str::trim) {
            None | Some("") => None,
            Some(m) if m == "auto" || m.starts_with("class:") || m.contains('/') => {
                let d = self.router.decide(m, &ctx).await;
                match d.model.as_deref().and_then(|x| x.split_once('/')) {
                    Some(("chatgpt", name)) => Some(name.to_string()),
                    Some((p, _)) => {
                        notes.push(format!(
                            "routing chose a {p} model, which Codex cannot run; Codex uses its default model"
                        ));
                        None
                    }
                    None => {
                        return Err(CodeError::Invalid(d.notice.unwrap_or_else(|| {
                            "no model may be used for this code task".into()
                        })));
                    }
                }
            }
            Some(m) => Some(m.to_string()),
        };
        let network = manifest
            .policy
            .shell_run_network(cfg.network.unwrap_or(false));
        let id = uuid::Uuid::now_v7().to_string();
        let job = Arc::new(Job {
            state: Mutex::new(CodeJob {
                id: id.clone(),
                workspace_id: row.id.clone(),
                workspace_name: row.name.clone(),
                path: row.path.clone(),
                task: req.task.clone(),
                status: "starting".into(),
                model: model.clone(),
                sandbox: if req.read_only {
                    "read-only".into()
                } else {
                    "workspace-write".into()
                },
                approval_policy: "on-request".into(),
                network,
                auth: auth.clone(),
                created_at: now(),
                finished_at: None,
                events: Vec::new(),
                approvals: Vec::new(),
                message: None,
                diff: None,
                error: None,
                input_tokens: None,
                output_tokens: None,
            }),
            decisions: Mutex::new(HashMap::new()),
            stop: Mutex::new(None),
            seq: AtomicU64::new(0),
        });
        for n in notes {
            job.event("status", n);
        }
        {
            let mut jobs = self.jobs.lock().expect("jobs");
            let running = jobs.values().any(|j| {
                let s = j.state.lock().expect("job");
                s.workspace_id == row.id
                    && matches!(
                        s.status.as_str(),
                        "starting" | "running" | "waiting_approval"
                    )
            });
            if running {
                return Err(CodeError::Conflict(format!(
                    "a code task is already running in `{}`",
                    row.name
                )));
            }
            jobs.insert(id.clone(), job.clone());
            while jobs.len() > MAX_JOBS {
                let oldest = jobs.keys().next().cloned().expect("non-empty");
                jobs.remove(&oldest);
            }
        }
        let (stop_tx, stop_rx) = oneshot::channel();
        *job.stop.lock().expect("stop") = Some(stop_tx);
        let run = Run {
            job: job.clone(),
            cfg,
            auth: if auth == "siwc" {
                self.auth.clone()
            } else {
                None
            },
            codex_home: (auth == "siwc").then(|| self.data_dir.join("codex-home")),
            home: self.home.clone(),
            dir,
            model,
            read_only: req.read_only,
            network,
            unsupported: self.unsupported.clone(),
        };
        tracing::info!(job = %id, project = %row.name, "code task started");
        tokio::spawn(async move {
            let job = run.job.clone();
            if let Err(e) = run.go(stop_rx).await {
                job.state.lock().expect("job").error = Some(e.clone());
                job.event("error", e);
                job.set_status("failed");
            }
            job.state.lock().expect("job").finished_at = Some(now());
            job.decisions.lock().expect("decisions").clear();
            job.state.lock().expect("job").approvals.clear();
            tracing::info!(job = %job.state.lock().expect("job").id, "code task finished");
        });
        Ok(job.snapshot(0))
    }
}

/// The program to start: `codex.yaml` `command`, else a known Codex location.
fn program(cfg: &CodexConfig, home: &Path) -> std::result::Result<(String, Vec<String>), String> {
    let args = cfg
        .args
        .clone()
        .unwrap_or_else(|| vec!["app-server".into()]);
    if let Some(c) = &cfg.command {
        return Ok((c.clone(), args));
    }
    lh_platform::paths::codex_binary(home)
        .map(|p| (p.display().to_string(), args))
        .ok_or_else(|| {
            "Codex is not installed: install the Codex app or CLI, or set `command` in codex.yaml"
                .to_string()
        })
}

/// A JSON-RPC peer over the app-server's stdio.
struct Rpc {
    out: mpsc::UnboundedSender<String>,
    pending: Mutex<HashMap<u64, oneshot::Sender<Value>>>,
    next: AtomicU64,
}

impl Rpc {
    async fn request(&self, method: &str, params: Value) -> std::result::Result<Value, String> {
        let id = self.next.fetch_add(1, Ordering::SeqCst);
        let (tx, rx) = oneshot::channel();
        self.pending.lock().expect("pending").insert(id, tx);
        let _ = self
            .out
            .send(json!({"id": id, "method": method, "params": params}).to_string());
        let msg = tokio::time::timeout(REQUEST_TIMEOUT, rx)
            .await
            .map_err(|_| format!("Codex did not answer `{method}`"))?
            .map_err(|_| "Codex exited".to_string())?;
        match msg.get("error") {
            Some(e) => Err(format!(
                "Codex refused `{method}`: {}",
                e.get("message").and_then(Value::as_str).unwrap_or("error")
            )),
            None => Ok(msg.get("result").cloned().unwrap_or(Value::Null)),
        }
    }

    fn notify(&self, method: &str, params: Value) {
        let _ = self
            .out
            .send(json!({"method": method, "params": params}).to_string());
    }

    fn respond(&self, id: &Value, result: Value) {
        let _ = self
            .out
            .send(json!({"id": id, "result": result}).to_string());
    }

    fn respond_error(&self, id: &Value, code: i64, message: &str) {
        let _ = self
            .out
            .send(json!({"id": id, "error": {"code": code, "message": message}}).to_string());
    }
}

struct Run {
    job: Arc<Job>,
    cfg: CodexConfig,
    auth: Option<Arc<dyn CodexAuth>>,
    codex_home: Option<PathBuf>,
    home: PathBuf,
    dir: PathBuf,
    model: Option<String>,
    read_only: bool,
    network: bool,
    unsupported: Arc<Mutex<HashSet<String>>>,
}

/// Models Codex offers to this account (`model/list`), `None` when it cannot tell.
struct Offered {
    /// Every model id, hidden ones included.
    all: Vec<String>,
    /// The picker's default first, then the other visible models.
    preferred: Vec<String>,
}

impl Offered {
    fn has(&self, m: &str) -> bool {
        self.all.iter().any(|x| x == m)
    }

    /// The first preferred model not refused before.
    fn fallback(&self, refused: &HashSet<String>) -> Option<String> {
        self.preferred
            .iter()
            .find(|m| !refused.contains(*m))
            .cloned()
    }
}

/// `model/list` (all pages, hidden models too); `None` when Codex does not answer it.
async fn offered_models(rpc: &Rpc) -> Option<Offered> {
    let mut all = Vec::new();
    let mut default = Vec::new();
    let mut visible = Vec::new();
    let mut cursor: Option<String> = None;
    for _ in 0..10 {
        let r = rpc
            .request(
                "model/list",
                json!({"cursor": cursor, "limit": 100, "includeHidden": true}),
            )
            .await
            .ok()?;
        for m in r.get("data").and_then(Value::as_array)? {
            let Some(id) = m
                .get("model")
                .or_else(|| m.get("id"))
                .and_then(Value::as_str)
            else {
                continue;
            };
            all.push(id.to_string());
            if m.get("isDefault").and_then(Value::as_bool) == Some(true) {
                default.push(id.to_string());
            } else if m.get("hidden").and_then(Value::as_bool) != Some(true) {
                visible.push(id.to_string());
            }
        }
        cursor = r
            .get("nextCursor")
            .and_then(Value::as_str)
            .map(String::from);
        if cursor.is_none() {
            break;
        }
    }
    if all.is_empty() {
        return None;
    }
    default.extend(visible);
    Some(Offered {
        all,
        preferred: default,
    })
}

/// Whether an error says the model cannot be used with this account, e.g. «The 'gpt-5.5'
/// model is not supported when using Codex with a ChatGPT account».
pub fn model_not_supported(error: &str) -> bool {
    let e = error.to_lowercase();
    e.contains("model") && (e.contains("not supported") || e.contains("unsupported"))
}

impl Run {
    fn retry_note(&self, bad: &str, next: Option<&str>) {
        tracing::info!(model = %bad, "Codex refused the model; retrying");
        self.job.event(
            "status",
            format!(
                "Codex does not support {bad} for this account; retrying with {}",
                next.unwrap_or("Codex's default model")
            ),
        );
    }

    /// The model for `thread/start`: the requested one, or none so Codex uses its configured
    /// default, unless Codex does not offer it to this account (or refused it before); then
    /// Codex's default model from `model/list`.
    async fn choose_model(&self, rpc: &Rpc, offered: Option<&Offered>) -> Option<String> {
        let refused = self.unsupported.lock().expect("unsupported").clone();
        let (wanted, whose) = match &self.model {
            Some(m) => (m.clone(), "the requested model"),
            None => {
                // Codex's configured model (`config.toml` `model`)
                let configured = rpc
                    .request(
                        "config/read",
                        json!({"cwd": self.dir.display().to_string()}),
                    )
                    .await
                    .ok()
                    .and_then(|r| {
                        r.pointer("/config/model")
                            .and_then(Value::as_str)
                            .map(String::from)
                    });
                match configured {
                    Some(m) => (m, "Codex's configured model"),
                    None => return None,
                }
            }
        };
        let usable = !refused.contains(&wanted) && offered.is_none_or(|o| o.has(&wanted));
        if usable {
            return self.model.clone();
        }
        match offered.and_then(|o| o.fallback(&refused)) {
            Some(f) => {
                self.job.event(
                    "status",
                    format!(
                        "{whose} {wanted} is not available to this account in Codex; using {f}"
                    ),
                );
                Some(f)
            }
            None => self.model.clone(),
        }
    }

    async fn go(self, stop: oneshot::Receiver<()>) -> std::result::Result<(), String> {
        let (prog, args) = program(&self.cfg, &self.home)?;
        let mut cmd = tokio::process::Command::new(&prog);
        cmd.args(&args)
            .current_dir(&self.dir)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .kill_on_drop(true);
        if let Some(h) = &self.codex_home {
            std::fs::create_dir_all(h).map_err(|e| format!("{}: {e}", h.display()))?;
            cmd.env("CODEX_HOME", h);
        }
        let mut child = cmd
            .spawn()
            .map_err(|e| format!("cannot start Codex (`{prog}`): {e}"))?;
        let mut stdin = child.stdin.take().ok_or("no stdin")?;
        let stdout = child.stdout.take().ok_or("no stdout")?;
        let stderr_tail = Arc::new(Mutex::new(VecDeque::<String>::new()));
        if let Some(err) = child.stderr.take() {
            let tail = stderr_tail.clone();
            tokio::spawn(async move {
                let mut lines = tokio::io::BufReader::new(err).lines();
                while let Ok(Some(l)) = lines.next_line().await {
                    let mut q = tail.lock().expect("tail");
                    if q.len() >= 10 {
                        q.pop_front();
                    }
                    q.push_back(l.chars().take(300).collect());
                }
            });
        }
        let (out_tx, mut out_rx) = mpsc::unbounded_channel::<String>();
        tokio::spawn(async move {
            while let Some(line) = out_rx.recv().await {
                if stdin.write_all(line.as_bytes()).await.is_err()
                    || stdin.write_all(b"\n").await.is_err()
                    || stdin.flush().await.is_err()
                {
                    break;
                }
            }
        });
        let rpc = Arc::new(Rpc {
            out: out_tx,
            pending: Mutex::new(HashMap::new()),
            next: AtomicU64::new(1),
        });
        let (done_tx, mut done_rx) = mpsc::unbounded_channel::<(String, Option<String>)>();
        {
            let rpc = rpc.clone();
            let job = self.job.clone();
            let auth = self.auth.clone();
            tokio::spawn(async move {
                let mut lines = tokio::io::BufReader::new(stdout).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    let Ok(msg) = serde_json::from_str::<Value>(&line) else {
                        continue;
                    };
                    let method = msg.get("method").and_then(Value::as_str).map(String::from);
                    match (method, msg.get("id").cloned()) {
                        (Some(m), Some(id)) => {
                            let (rpc, job, auth) = (rpc.clone(), job.clone(), auth.clone());
                            let params = msg.get("params").cloned().unwrap_or(Value::Null);
                            tokio::spawn(async move {
                                server_request(&rpc, &job, auth.as_deref(), &m, id, params).await;
                            });
                        }
                        (Some(m), None) => {
                            let params = msg.get("params").cloned().unwrap_or(Value::Null);
                            if let Some(end) = notification(&job, &m, &params) {
                                let _ = done_tx.send(end);
                            }
                        }
                        (None, Some(id)) => {
                            if let Some(n) = id.as_u64()
                                && let Some(tx) = rpc.pending.lock().expect("pending").remove(&n)
                            {
                                let _ = tx.send(msg);
                            }
                        }
                        (None, None) => {}
                    }
                }
                // stdout closed: pending requests fail
                rpc.pending.lock().expect("pending").clear();
                let _ = done_tx.send(("failed".into(), Some("Codex exited".into())));
            });
        }
        let with_tail = |e: String| {
            let t: Vec<String> = stderr_tail.lock().expect("tail").iter().cloned().collect();
            if t.is_empty() {
                e
            } else {
                format!("{e}; stderr: {}", t.join(" | "))
            }
        };
        rpc.request(
            "initialize",
            json!({
                "clientInfo": {"name": "little_helper", "title": "Little Helper", "version": lh_core::VERSION},
                "capabilities": null
            }),
        )
        .await
        .map_err(with_tail)?;
        rpc.notify("initialized", json!({}));
        if let Some(auth) = &self.auth {
            let t = auth.tokens().await?;
            let account_id = t.account_id.ok_or(NO_ACCOUNT_ID)?;
            rpc.request(
                "account/login/start",
                json!({
                    "type": "chatgptAuthTokens",
                    "accessToken": t.access_token,
                    "chatgptAccountId": account_id,
                    "chatgptPlanType": t.plan,
                }),
            )
            .await
            .map_err(with_tail)?;
        }
        let dir = self.dir.display().to_string();
        let offered = offered_models(&rpc).await;
        let mut model = self.choose_model(&rpc, offered.as_ref()).await;
        let sandbox_policy = if self.read_only {
            json!({"type": "readOnly", "networkAccess": false})
        } else {
            json!({
                "type": "workspaceWrite",
                "writableRoots": [dir],
                "networkAccess": self.network,
                "excludeTmpdirEnvVar": false,
                "excludeSlashTmp": false,
            })
        };
        let task = self.job.state.lock().expect("job").task.clone();
        let mut stop = stop;
        let mut retried = false;
        let (status, error) = loop {
            let mut thread_params = json!({
                "cwd": dir,
                "approvalPolicy": "on-request",
                "sandbox": if self.read_only { "read-only" } else { "workspace-write" },
                "serviceName": "little_helper",
            });
            if let Some(m) = &model {
                thread_params["model"] = json!(m);
            }
            // a model Codex refuses for this account: once, with another model
            let refused = |e: &str, model: &Option<String>, used: Option<String>| {
                if retried || !model_not_supported(e) {
                    return None;
                }
                let bad = model.clone().or(used)?;
                let mut set = self.unsupported.lock().expect("unsupported");
                set.insert(bad.clone());
                let next = offered.as_ref().and_then(|o| o.fallback(&set));
                // without another model, only dropping an explicit one can help
                if next.is_none() && model.is_none() {
                    return None;
                }
                Some((bad, next))
            };
            let started = match rpc.request("thread/start", thread_params).await {
                Ok(s) => s,
                Err(e) => match refused(&e, &model, None) {
                    Some((bad, next)) => {
                        self.retry_note(&bad, next.as_deref());
                        (model, retried) = (next, true);
                        continue;
                    }
                    None => return Err(with_tail(e)),
                },
            };
            let thread_id = started
                .pointer("/thread/id")
                .and_then(Value::as_str)
                .ok_or("Codex returned no thread id")?
                .to_string();
            let used = started
                .get("model")
                .and_then(Value::as_str)
                .map(String::from);
            if let Some(m) = &used {
                self.job.state.lock().expect("job").model = Some(m.clone());
            }
            self.job.set_status("running");
            let turn = rpc
                .request(
                    "turn/start",
                    json!({
                        "threadId": thread_id,
                        "input": [{"type": "text", "text": task, "text_elements": []}],
                        "cwd": dir,
                        "approvalPolicy": "on-request",
                        "sandboxPolicy": sandbox_policy,
                    }),
                )
                .await;
            let turn = match turn {
                Ok(t) => t,
                Err(e) => match refused(&e, &model, used) {
                    Some((bad, next)) => {
                        self.retry_note(&bad, next.as_deref());
                        (model, retried) = (next, true);
                        continue;
                    }
                    None => return Err(with_tail(e)),
                },
            };
            let turn_id = turn
                .pointer("/turn/id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let end = loop {
                tokio::select! {
                    end = done_rx.recv() => break end.unwrap_or(("failed".into(), Some("Codex exited".into()))),
                    _ = &mut stop => {
                        self.job.event("status", "stop requested");
                        let _ = rpc
                            .request("turn/interrupt", json!({"threadId": thread_id, "turnId": turn_id}))
                            .await;
                        stop = oneshot::channel().1;
                    }
                }
            };
            if end.0 == "failed"
                && let Some(e) = &end.1
                && let Some((bad, next)) = refused(e, &model, used)
            {
                self.retry_note(&bad, next.as_deref());
                (model, retried) = (next, true);
                continue;
            }
            break end;
        };
        if let Some(e) = &error {
            self.job.state.lock().expect("job").error = Some(e.clone());
            self.job.event("error", e.clone());
        }
        self.job.set_status(match status.as_str() {
            "completed" => "completed",
            "interrupted" => "interrupted",
            _ => "failed",
        });
        let _ = child.start_kill();
        Ok(())
    }
}

/// Handle a notification; `Some((status, error))` when the turn ended.
fn notification(job: &Job, method: &str, p: &Value) -> Option<(String, Option<String>)> {
    match method {
        "item/agentMessage/delta" => {
            if let Some(d) = p.get("delta").and_then(Value::as_str) {
                job.event("message", d);
            }
        }
        "item/completed" => {
            let item = p.get("item").cloned().unwrap_or(Value::Null);
            match item.get("type").and_then(Value::as_str) {
                Some("commandExecution") => {
                    let cmd = item.get("command").and_then(Value::as_str).unwrap_or("");
                    let code = item
                        .get("exitCode")
                        .and_then(Value::as_i64)
                        .map(|c| c.to_string())
                        .unwrap_or_else(|| "?".into());
                    job.event("command", format!("$ {cmd} → {code}"));
                }
                Some("fileChange") => {
                    let files: Vec<&str> = item
                        .get("changes")
                        .and_then(Value::as_array)
                        .map(|a| {
                            a.iter()
                                .filter_map(|c| c.get("path").and_then(Value::as_str))
                                .collect()
                        })
                        .unwrap_or_default();
                    job.event("file_change", files.join(", "));
                }
                Some("agentMessage") => {
                    if let Some(t) = item.get("text").and_then(Value::as_str) {
                        job.state.lock().expect("job").message = Some(t.to_string());
                    }
                }
                _ => {}
            }
        }
        "turn/diff/updated" => {
            if let Some(d) = p.get("diff").and_then(Value::as_str) {
                job.state.lock().expect("job").diff = Some(d.to_string());
            }
        }
        "thread/tokenUsage/updated" => {
            let total = p.pointer("/tokenUsage/total");
            let mut s = job.state.lock().expect("job");
            s.input_tokens = total
                .and_then(|t| t.get("inputTokens"))
                .and_then(Value::as_u64);
            s.output_tokens = total
                .and_then(|t| t.get("outputTokens"))
                .and_then(Value::as_u64);
        }
        "error" => {
            if p.get("willRetry").and_then(Value::as_bool) != Some(true) {
                let m = p
                    .pointer("/error/message")
                    .and_then(Value::as_str)
                    .unwrap_or("Codex error");
                job.event("error", m);
            }
        }
        "turn/completed" => {
            let status = p
                .pointer("/turn/status")
                .and_then(Value::as_str)
                .unwrap_or("failed")
                .to_string();
            let error = p
                .pointer("/turn/error/message")
                .and_then(Value::as_str)
                .map(String::from);
            return Some((status, error));
        }
        _ => {}
    }
    None
}

/// Answer a request from Codex: approvals wait for the user, token refreshes are answered from
/// the sign-in, anything else is refused (Codex goes on without it).
async fn server_request(
    rpc: &Rpc,
    job: &Job,
    auth: Option<&dyn CodexAuth>,
    method: &str,
    id: Value,
    p: Value,
) {
    match method {
        "item/commandExecution/requestApproval" | "item/fileChange/requestApproval" => {
            let kind = if method.contains("commandExecution") {
                "command"
            } else {
                "file_change"
            };
            let aid = p
                .get("approvalId")
                .and_then(Value::as_str)
                .or_else(|| p.get("itemId").and_then(Value::as_str))
                .map(String::from)
                .unwrap_or_else(|| id.to_string());
            let a = CodeApproval {
                id: aid.clone(),
                kind: kind.into(),
                command: p.get("command").and_then(Value::as_str).map(String::from),
                cwd: p.get("cwd").and_then(Value::as_str).map(String::from),
                reason: p.get("reason").and_then(Value::as_str).map(String::from),
            };
            let (tx, rx) = oneshot::channel();
            job.decisions
                .lock()
                .expect("decisions")
                .insert(aid.clone(), tx);
            {
                job.state.lock().expect("job").approvals.push(a.clone());
            }
            job.event(
                "approval",
                format!(
                    "{aid}: {}",
                    a.command
                        .clone()
                        .or(a.reason.clone())
                        .unwrap_or_else(|| kind.to_string())
                ),
            );
            job.set_status("waiting_approval");
            let decision = rx.await.unwrap_or_else(|_| "cancel".into());
            {
                let mut s = job.state.lock().expect("job");
                s.approvals.retain(|x| x.id != aid);
            }
            if job.state.lock().expect("job").approvals.is_empty() {
                job.set_status("running");
            }
            rpc.respond(&id, json!({"decision": decision}));
        }
        "account/chatgptAuthTokens/refresh" => match auth {
            Some(a) => match a.tokens().await {
                Ok(CodexTokens {
                    account_id: None, ..
                }) => rpc.respond_error(&id, -32000, NO_ACCOUNT_ID),
                Ok(t) => rpc.respond(
                    &id,
                    json!({
                        "accessToken": t.access_token,
                        "chatgptAccountId": t.account_id,
                        "chatgptPlanType": t.plan,
                    }),
                ),
                Err(e) => rpc.respond_error(&id, -32000, &e),
            },
            None => rpc.respond_error(&id, -32000, "no ChatGPT sign-in"),
        },
        _ => rpc.respond_error(&id, -32601, "not supported by Little Helper"),
    }
}
