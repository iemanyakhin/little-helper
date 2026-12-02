//! MCP client (change add-mcp-client; spec: mcp-client): the user's and projects' MCP servers
//! over stdio and streamable HTTP, their tools offered to the model with risk classes and
//! approvals, secrets filled from the daemon's store.
//!
//! - Configuration: `<config>/mcp.yaml` (user) and `<project>/.lh/mcp.yaml` (project), both
//!   `servers: {<name>: McpServerConfig}`. A project server replaces a user server with the same
//!   name in threads of that project. Files are re-read before every model call, so edits by hand
//!   apply without a restart.
//! - Connections are made lazily (before a model call in a thread that can see the server, or by
//!   the API), kept open, and retried at most every [`RETRY_AFTER`] after a failure. The MCP
//!   version is negotiated by `rmcp`: servers of 2026-07-28 get no `initialize`, the client
//!   identity travels in each request's `_meta`; older servers get `initialize`.
//! - Tools are offered as `mcp__<server>__<tool>`. Risk: a rule in `tools:` (exact name, else the
//!   longest matching `*` pattern; `off` hides the tool), else `read` when the server marks the
//!   tool `readOnlyHint` (and `trust_read_only_hint` is on), else `external`. Output is untrusted
//!   (a data block), so `external` calls after it always ask.
//! - stdio servers start without a shell, with a minimal environment (`PATH`, `HOME`, `USER`,
//!   `LANG`, `TMPDIR`…) plus their `env`; `${secret:<account>}` in `env` and `headers` is filled
//!   from the secret store and never logged or returned.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use futures::future::BoxFuture;
use lh_platform::secrets::SecretStore;
use lh_proto::Risk;
use lh_proto::mcp::{
    McpServerConfig, McpServerInfo, McpServerList, McpServerRemoved, McpToolInfo, McpToolList,
    NewMcpServer,
};
use rmcp::RoleClient;
use rmcp::model::{CallToolRequestParams, ClientCapabilities, ClientConfig, Implementation};
use rmcp::service::{RunningService, ServiceExt};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::tools::{Tool, ToolCtx, ToolSource};
use crate::workspaces::Workspaces;

/// User file in the config directory.
pub const USER_FILE: &str = "mcp.yaml";
/// Project file inside a project.
pub const PROJECT_FILE: &str = ".lh/mcp.yaml";
/// How long connecting and listing tools may take.
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
/// Default limit of one tool call.
pub const CALL_TIMEOUT: Duration = Duration::from_secs(60);
/// A failed server is tried again after this long.
pub const RETRY_AFTER: Duration = Duration::from_secs(60);
/// Longest description offered to the model.
const MAX_DESCRIPTION: usize = 1000;
/// Longest tool name providers accept.
const MAX_TOOL_NAME: usize = 64;
/// Lines of a stdio server's stderr kept for error messages.
const STDERR_LINES: usize = 20;
/// Variables a stdio server inherits from the daemon.
const INHERIT_ENV: &[&str] = &[
    "PATH", "HOME", "USER", "LOGNAME", "LANG", "LC_ALL", "LC_CTYPE", "TMPDIR", "SHELL",
];

#[derive(Debug, thiserror::Error)]
pub enum McpError {
    #[error("{0}")]
    Invalid(String),
    #[error("{0}")]
    NotFound(String),
    #[error("{0}")]
    Conflict(String),
    #[error("{0}")]
    Unavailable(String),
    #[error("{0}")]
    Internal(String),
}

impl McpError {
    pub fn code(&self) -> &'static str {
        match self {
            McpError::Invalid(_) => "invalid_request",
            McpError::NotFound(_) => "not_found",
            McpError::Conflict(_) => "conflict",
            McpError::Unavailable(_) => "mcp_unavailable",
            McpError::Internal(_) => "internal",
        }
    }
}

pub type Result<T> = std::result::Result<T, McpError>;

/// Contents of an `mcp.yaml`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct McpFile {
    pub servers: BTreeMap<String, McpServerConfig>,
}

/// Read an `mcp.yaml`; a missing file is empty.
pub fn read_file(path: &Path) -> std::result::Result<McpFile, String> {
    match std::fs::read_to_string(path) {
        Ok(t) if t.trim().is_empty() => Ok(McpFile::default()),
        Ok(t) => serde_norway::from_str(&t).map_err(|e| format!("{}: {e}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(McpFile::default()),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

fn write_file(path: &Path, f: &McpFile) -> Result<()> {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d)
            .map_err(|e| McpError::Internal(format!("{}: {e}", d.display())))?;
    }
    let text = format!(
        "# MCP servers of Little Helper (lh mcp add|rm). Secrets: ${{secret:<account>}}.\n{}",
        serde_norway::to_string(f).map_err(|e| McpError::Internal(e.to_string()))?
    );
    lh_platform::fs::write_private(path, text.as_bytes())
        .map_err(|e| McpError::Internal(format!("{}: {e}", path.display())))
}

/// Server names: 1–24 of `a-z`, `0-9`, `-`, `_`, starting with a letter or digit.
pub fn check_name(name: &str) -> Result<()> {
    let ok = !name.is_empty()
        && name.len() <= 24
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
        && name
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphanumeric());
    if ok {
        Ok(())
    } else {
        Err(McpError::Invalid(format!(
            "invalid MCP server name `{name}`: use 1–24 lowercase letters, digits, - and _"
        )))
    }
}

fn loopback_http(url: &str) -> bool {
    let rest = url.strip_prefix("http://").unwrap_or("");
    let host = rest.split(['/', '?']).next().unwrap_or("");
    let host = match host.rsplit_once(':') {
        Some((h, p)) if p.chars().all(|c| c.is_ascii_digit()) => h,
        _ => host,
    };
    matches!(host, "127.0.0.1" | "localhost" | "[::1]")
}

/// Check a server entry.
pub fn validate(name: &str, c: &McpServerConfig) -> Result<()> {
    check_name(name)?;
    let bad = |m: String| Err(McpError::Invalid(format!("MCP server `{name}`: {m}")));
    match c.transport.as_str() {
        "stdio" => {
            if c.command.as_deref().is_none_or(|s| s.trim().is_empty()) {
                return bad("stdio needs `command`".into());
            }
            if c.url.is_some() || !c.headers.is_empty() {
                return bad("`url` and `headers` are for http servers".into());
            }
        }
        "http" => {
            let Some(u) = c.url.as_deref() else {
                return bad("http needs `url`".into());
            };
            if !(u.starts_with("https://") || loopback_http(u)) {
                return bad("`url` must be https:// (http:// only on 127.0.0.1/localhost)".into());
            }
            if c.command.is_some() || !c.args.is_empty() || !c.env.is_empty() || c.cwd.is_some() {
                return bad("`command`, `args`, `env` and `cwd` are for stdio servers".into());
            }
            for k in c.headers.keys() {
                if reqwest::header::HeaderName::from_bytes(k.as_bytes()).is_err() {
                    return bad(format!("invalid header name `{k}`"));
                }
            }
        }
        t => return bad(format!("unknown transport `{t}`; use stdio or http")),
    }
    for (pat, r) in &c.tools {
        if !matches!(r.as_str(), "read" | "write" | "external" | "off") {
            return bad(format!(
                "tool rule `{pat}: {r}`: use read, write, external or off"
            ));
        }
    }
    if let Some(t) = c.timeout_s
        && !(1..=600).contains(&t)
    {
        return bad("`timeout_s` must be 1–600".into());
    }
    Ok(())
}

/// `${secret:<account>}` names in a value.
pub fn placeholders(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = s;
    while let Some(i) = rest.find("${secret:") {
        let after = &rest[i + 9..];
        match after.find('}') {
            Some(j) => {
                out.push(after[..j].to_string());
                rest = &after[j + 1..];
            }
            None => break,
        }
    }
    out
}

/// Every secret account a server entry needs.
pub fn secret_accounts(c: &McpServerConfig) -> Vec<String> {
    let mut v: Vec<String> = c
        .env
        .values()
        .chain(c.headers.values())
        .flat_map(|s| placeholders(s))
        .collect();
    v.sort();
    v.dedup();
    v
}

/// Replace placeholders with secrets (`get` returns `None` for a missing account).
pub fn fill(s: &str, get: &dyn Fn(&str) -> Option<String>) -> std::result::Result<String, String> {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find("${secret:") {
        out.push_str(&rest[..i]);
        let after = &rest[i + 9..];
        let Some(j) = after.find('}') else {
            return Err("unclosed ${secret:…} placeholder".into());
        };
        let account = &after[..j];
        match get(account) {
            Some(v) => out.push_str(&v),
            None => {
                return Err(format!(
                    "secret `{account}` is not set; store it with `lh secret set {account}`"
                ));
            }
        }
        rest = &after[j + 1..];
    }
    out.push_str(rest);
    Ok(out)
}

fn glob(pat: &str, name: &str) -> bool {
    let parts: Vec<&str> = pat.split('*').collect();
    if parts.len() == 1 {
        return pat == name;
    }
    let mut pos = 0;
    for (i, p) in parts.iter().enumerate() {
        if i == 0 {
            if !name.starts_with(p) {
                return false;
            }
            pos = p.len();
        } else if i == parts.len() - 1 {
            return name.len() >= pos + p.len() && name[pos..].ends_with(p);
        } else {
            match name[pos..].find(p) {
                Some(k) => pos += k + p.len(),
                None => return false,
            }
        }
    }
    true
}

/// The risk of a tool and where it came from; `None` when a rule hides it.
pub fn risk_for(
    c: &McpServerConfig,
    tool: &str,
    read_only_hint: Option<bool>,
) -> (Option<Risk>, &'static str) {
    let rule = c.tools.get(tool).or_else(|| {
        c.tools
            .iter()
            .filter(|(p, _)| p.contains('*') && glob(p, tool))
            .max_by_key(|(p, _)| p.len())
            .map(|(_, r)| r)
    });
    if let Some(r) = rule {
        let risk = match r.as_str() {
            "read" => Some(Risk::Read),
            "write" => Some(Risk::Write),
            "off" => None,
            _ => Some(Risk::External),
        };
        return (risk, "rule");
    }
    if c.trust_read_only_hint && read_only_hint == Some(true) {
        return (Some(Risk::Read), "read_only_hint");
    }
    (Some(Risk::External), "default")
}

/// `mcp__<server>__<tool>` with characters providers reject replaced, at most 64 bytes.
pub fn exposed_name(server: &str, tool: &str) -> String {
    let t: String = tool
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let mut n = format!("mcp__{server}__{t}");
    n.truncate(MAX_TOOL_NAME);
    n
}

fn rank(r: Risk) -> u8 {
    match r {
        Risk::Read => 0,
        Risk::Write => 1,
        Risk::External => 2,
    }
}

/// Which server: user (`workspace: None`) or a project's.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct Key {
    workspace: Option<String>,
    name: String,
}

type Client = RunningService<RoleClient, ClientConfig>;

struct Conn {
    client: Client,
    /// The stdio child (killed when dropped).
    _child: Option<tokio::process::Child>,
}

/// What the daemon knows about one server.
struct State {
    cfg: McpServerConfig,
    conn: Option<Arc<Conn>>,
    tools: Vec<rmcp::model::Tool>,
    error: Option<String>,
    tried: Option<Instant>,
    protocol: Option<String>,
    server: Option<String>,
    stderr: Arc<Mutex<VecDeque<String>>>,
}

impl State {
    fn new(cfg: McpServerConfig) -> State {
        State {
            cfg,
            conn: None,
            tools: Vec::new(),
            error: None,
            tried: None,
            protocol: None,
            server: None,
            stderr: Arc::new(Mutex::new(VecDeque::new())),
        }
    }
}

/// One configured server in a scope.
#[derive(Debug, Clone)]
struct Entry {
    key: Key,
    cfg: McpServerConfig,
    /// Project folder (stdio default cwd).
    dir: Option<PathBuf>,
}

/// The MCP servers of the user and projects.
pub struct McpClients {
    config_dir: PathBuf,
    home: PathBuf,
    secrets: Arc<dyn SecretStore>,
    workspaces: Arc<Workspaces>,
    states: Mutex<HashMap<Key, State>>,
    /// One connect at a time per server key.
    connecting: tokio::sync::Mutex<()>,
    me: std::sync::OnceLock<std::sync::Weak<McpClients>>,
}

impl McpClients {
    pub fn new(
        config_dir: PathBuf,
        home: PathBuf,
        secrets: Arc<dyn SecretStore>,
        workspaces: Arc<Workspaces>,
    ) -> Arc<McpClients> {
        let c = Arc::new(McpClients {
            config_dir,
            home,
            secrets,
            workspaces,
            states: Mutex::new(HashMap::new()),
            connecting: tokio::sync::Mutex::new(()),
            me: std::sync::OnceLock::new(),
        });
        let _ = c.me.set(Arc::downgrade(&c));
        c
    }

    fn arc(&self) -> Arc<McpClients> {
        self.me
            .get()
            .and_then(|w| w.upgrade())
            .expect("McpClients lives in an Arc")
    }

    pub fn user_file(&self) -> PathBuf {
        self.config_dir.join(USER_FILE)
    }

    async fn project_dir(&self, workspace: &str) -> Result<(String, PathBuf)> {
        let row = self
            .workspaces
            .row(workspace)
            .await
            .map_err(|e| McpError::NotFound(e.to_string()))?;
        Ok((row.id, PathBuf::from(row.path)))
    }

    /// Servers visible in a scope: the user's, and with a project its own (which replace user
    /// servers with the same name). Unreadable files are an error.
    async fn entries(&self, workspace: Option<&str>) -> Result<Vec<Entry>> {
        let user = read_file(&self.user_file()).map_err(McpError::Invalid)?;
        let mut out: BTreeMap<String, Entry> = user
            .servers
            .into_iter()
            .map(|(name, cfg)| {
                (
                    name.clone(),
                    Entry {
                        key: Key {
                            workspace: None,
                            name,
                        },
                        cfg,
                        dir: None,
                    },
                )
            })
            .collect();
        if let Some(w) = workspace {
            let (id, dir) = self.project_dir(w).await?;
            let proj = read_file(&dir.join(PROJECT_FILE)).map_err(McpError::Invalid)?;
            for (name, cfg) in proj.servers {
                out.insert(
                    name.clone(),
                    Entry {
                        key: Key {
                            workspace: Some(id.clone()),
                            name,
                        },
                        cfg,
                        dir: Some(dir.clone()),
                    },
                );
            }
        }
        Ok(out.into_values().collect())
    }

    /// Connect the enabled servers of a scope that have no connection (new, changed, or failed
    /// more than [`RETRY_AFTER`] ago), concurrently; drop connections of disabled or removed
    /// user servers. Never fails: problems are kept per server.
    pub async fn prepare(&self, workspace: Option<&str>) {
        let entries = match self.entries(workspace).await {
            Ok(e) => e,
            Err(e) => {
                tracing::warn!("MCP configuration unreadable: {e}");
                return;
            }
        };
        {
            let mut st = self.states.lock().expect("mcp states");
            let user: Vec<String> = entries
                .iter()
                .filter(|e| e.key.workspace.is_none())
                .map(|e| e.key.name.clone())
                .collect();
            st.retain(|k, _| k.workspace.is_some() || user.contains(&k.name));
            if let Some(w) = workspace {
                let proj: Vec<String> = entries
                    .iter()
                    .filter(|e| e.key.workspace.is_some())
                    .map(|e| e.key.name.clone())
                    .collect();
                st.retain(|k, _| k.workspace.as_deref() != Some(w) || proj.contains(&k.name));
            }
        }
        let due: Vec<Entry> = {
            let mut st = self.states.lock().expect("mcp states");
            entries
                .into_iter()
                .filter(|e| {
                    let s = st
                        .entry(e.key.clone())
                        .or_insert_with(|| State::new(e.cfg.clone()));
                    if s.cfg != e.cfg {
                        *s = State::new(e.cfg.clone());
                    }
                    if !e.cfg.enabled {
                        s.conn = None;
                        s.tools.clear();
                        return false;
                    }
                    let alive = s.conn.as_ref().is_some_and(|c| !c.client.is_closed());
                    !alive && s.tried.is_none_or(|t| t.elapsed() >= RETRY_AFTER)
                })
                .collect()
        };
        futures::future::join_all(due.into_iter().map(|e| self.connect(e))).await;
    }

    /// Connect one server and list its tools; the result goes into its state.
    async fn connect(&self, e: Entry) {
        let _g = self.connecting.lock().await;
        let stderr = {
            let mut st = self.states.lock().expect("mcp states");
            let s = st
                .entry(e.key.clone())
                .or_insert_with(|| State::new(e.cfg.clone()));
            s.tried = Some(Instant::now());
            s.stderr.clone()
        };
        let res = tokio::time::timeout(CONNECT_TIMEOUT, self.open(&e, stderr.clone())).await;
        let res = match res {
            Ok(r) => r,
            Err(_) => Err(format!("no answer within {} s", CONNECT_TIMEOUT.as_secs())),
        };
        let mut st = self.states.lock().expect("mcp states");
        let s = st
            .entry(e.key.clone())
            .or_insert_with(|| State::new(e.cfg.clone()));
        match res {
            Ok((conn, tools)) => {
                let info = conn.client.peer_info();
                s.protocol = info.as_ref().map(|i| i.protocol_version.to_string());
                s.server = info
                    .as_ref()
                    .and_then(|i| i.server_info.as_ref())
                    .map(|i| format!("{} {}", i.name, i.version));
                tracing::info!(server = %e.key.name, tools = tools.len(), protocol = ?s.protocol, "MCP server connected");
                s.conn = Some(Arc::new(conn));
                s.tools = tools;
                s.error = None;
            }
            Err(msg) => {
                let tail: Vec<String> = stderr
                    .lock()
                    .expect("stderr")
                    .iter()
                    .rev()
                    .take(3)
                    .rev()
                    .cloned()
                    .collect();
                let msg = if tail.is_empty() {
                    msg
                } else {
                    format!("{msg}; stderr: {}", tail.join(" | "))
                };
                tracing::warn!(server = %e.key.name, "MCP server unavailable: {msg}");
                s.conn = None;
                s.tools.clear();
                s.error = Some(msg);
            }
        }
    }

    fn secret(&self, account: &str) -> Option<String> {
        self.secrets.get(account).ok().flatten()
    }

    /// Start or reach the server, negotiate, list tools.
    async fn open(
        &self,
        e: &Entry,
        stderr: Arc<Mutex<VecDeque<String>>>,
    ) -> std::result::Result<(Conn, Vec<rmcp::model::Tool>), String> {
        let info = ClientConfig::new(
            ClientCapabilities::default(),
            Implementation::new("little-helper", lh_core::VERSION),
        );
        let secrets = {
            let accounts = secret_accounts(&e.cfg);
            let store = self.secrets.clone();
            tokio::task::spawn_blocking(move || {
                accounts
                    .into_iter()
                    .filter_map(|a| store.get(&a).ok().flatten().map(|v| (a, v)))
                    .collect::<HashMap<String, String>>()
            })
            .await
            .map_err(|e| e.to_string())?
        };
        let get = |a: &str| secrets.get(a).cloned();
        let (client, child) = match e.cfg.transport.as_str() {
            "stdio" => {
                let mut cmd = tokio::process::Command::new(e.cfg.command.as_deref().unwrap_or(""));
                cmd.args(&e.cfg.args).env_clear();
                for k in INHERIT_ENV {
                    if let Some(v) = std::env::var_os(k) {
                        cmd.env(k, v);
                    }
                }
                for (k, v) in &e.cfg.env {
                    cmd.env(k, fill(v, &get)?);
                }
                let cwd = match &e.cfg.cwd {
                    Some(c) => crate::tools::fs_policy::expand_home(c, &self.home),
                    None => e.dir.clone().unwrap_or_else(|| self.home.clone()),
                };
                cmd.current_dir(cwd)
                    .stdin(std::process::Stdio::piped())
                    .stdout(std::process::Stdio::piped())
                    .stderr(std::process::Stdio::piped())
                    .kill_on_drop(true);
                let mut child = cmd.spawn().map_err(|err| {
                    format!(
                        "cannot start `{}`: {err}",
                        e.cfg.command.as_deref().unwrap_or("")
                    )
                })?;
                let stdin = child.stdin.take().ok_or("no stdin")?;
                let stdout = child.stdout.take().ok_or("no stdout")?;
                if let Some(err) = child.stderr.take() {
                    tokio::spawn(async move {
                        use tokio::io::AsyncBufReadExt;
                        let mut lines = tokio::io::BufReader::new(err).lines();
                        while let Ok(Some(l)) = lines.next_line().await {
                            let mut q = stderr.lock().expect("stderr");
                            if q.len() >= STDERR_LINES {
                                q.pop_front();
                            }
                            q.push_back(l.chars().take(300).collect());
                        }
                    });
                }
                let client = info
                    .serve((stdout, stdin))
                    .await
                    .map_err(|err| format!("MCP handshake failed: {err}"))?;
                (client, Some(child))
            }
            _ => {
                use rmcp::transport::StreamableHttpClientTransport;
                use rmcp::transport::streamable_http_client::StreamableHttpClientTransportConfig;
                let mut headers = HashMap::new();
                for (k, v) in &e.cfg.headers {
                    let name = reqwest::header::HeaderName::from_bytes(k.as_bytes())
                        .map_err(|err| format!("header `{k}`: {err}"))?;
                    let mut value = reqwest::header::HeaderValue::from_str(&fill(v, &get)?)
                        .map_err(|_| format!("header `{k}` has an invalid value"))?;
                    value.set_sensitive(true);
                    headers.insert(name, value);
                }
                let cfg = StreamableHttpClientTransportConfig::with_uri(
                    e.cfg.url.clone().unwrap_or_default(),
                )
                .custom_headers(headers);
                let transport =
                    StreamableHttpClientTransport::with_client(reqwest::Client::new(), cfg);
                let client = info
                    .serve(transport)
                    .await
                    .map_err(|err| format!("MCP handshake failed: {err}"))?;
                (client, None)
            }
        };
        let tools = client
            .list_all_tools()
            .await
            .map_err(|err| format!("tools/list failed: {err}"))?;
        Ok((
            Conn {
                client,
                _child: child,
            },
            tools,
        ))
    }

    fn info(&self, e: &Entry) -> McpServerInfo {
        let st = self.states.lock().expect("mcp states");
        let s = st.get(&e.key);
        let target = match e.cfg.transport.as_str() {
            "stdio" => std::iter::once(e.cfg.command.clone().unwrap_or_default())
                .chain(e.cfg.args.iter().cloned())
                .collect::<Vec<_>>()
                .join(" "),
            _ => e.cfg.url.clone().unwrap_or_default(),
        };
        let connected = s.is_some_and(|s| s.conn.as_ref().is_some_and(|c| !c.client.is_closed()));
        let state = if !e.cfg.enabled {
            "disabled"
        } else if connected {
            "connected"
        } else if s.is_some_and(|s| s.error.is_some()) {
            "error"
        } else {
            "not_connected"
        };
        let missing: Vec<String> = secret_accounts(&e.cfg)
            .into_iter()
            .filter(|a| self.secret(a).is_none())
            .collect();
        McpServerInfo {
            name: e.key.name.clone(),
            scope: if e.key.workspace.is_some() {
                "project".into()
            } else {
                "user".into()
            },
            workspace: e.key.workspace.clone(),
            transport: e.cfg.transport.clone(),
            target,
            enabled: e.cfg.enabled,
            state: state.into(),
            error: s.and_then(|s| s.error.clone()),
            tools: s
                .map(|s| {
                    s.tools
                        .iter()
                        .filter(|t| {
                            risk_for(
                                &e.cfg,
                                &t.name,
                                t.annotations.as_ref().and_then(|a| a.read_only_hint),
                            )
                            .0
                            .is_some()
                        })
                        .count()
                })
                .unwrap_or(0),
            protocol: s.and_then(|s| s.protocol.clone()),
            server: s.and_then(|s| s.server.clone()),
            missing_secrets: missing,
            config: e.cfg.clone(),
        }
    }

    /// `GET /v1/mcp/servers`: configured servers and their state (no connecting).
    pub async fn list(&self, workspace: Option<&str>) -> Result<McpServerList> {
        let entries = self.entries(workspace).await?;
        Ok(McpServerList {
            servers: entries.iter().map(|e| self.info(e)).collect(),
        })
    }

    async fn entry(&self, name: &str, workspace: Option<&str>) -> Result<Entry> {
        check_name(name)?;
        self.entries(workspace)
            .await?
            .into_iter()
            .find(|e| e.key.name == name)
            .ok_or_else(|| McpError::NotFound(format!("no MCP server `{name}`")))
    }

    /// `GET /v1/mcp/servers/{name}/tools`: connect when needed (now, even after a recent
    /// failure) and list the tools with their risk.
    pub async fn tools(&self, name: &str, workspace: Option<&str>) -> Result<McpToolList> {
        let e = self.entry(name, workspace).await?;
        if !e.cfg.enabled {
            return Err(McpError::Unavailable(format!(
                "MCP server `{name}` is disabled"
            )));
        }
        let alive = {
            let st = self.states.lock().expect("mcp states");
            st.get(&e.key).is_some_and(|s| {
                s.cfg == e.cfg && s.conn.as_ref().is_some_and(|c| !c.client.is_closed())
            })
        };
        if !alive {
            {
                let mut st = self.states.lock().expect("mcp states");
                st.insert(e.key.clone(), State::new(e.cfg.clone()));
            }
            self.connect(e.clone()).await;
        }
        let info = self.info(&e);
        if let Some(err) = &info.error
            && info.state == "error"
        {
            return Err(McpError::Unavailable(format!(
                "MCP server `{name}` is unavailable: {err}"
            )));
        }
        let st = self.states.lock().expect("mcp states");
        let tools = st
            .get(&e.key)
            .map(|s| {
                s.tools
                    .iter()
                    .map(|t| {
                        let (risk, from) = risk_for(
                            &e.cfg,
                            &t.name,
                            t.annotations.as_ref().and_then(|a| a.read_only_hint),
                        );
                        McpToolInfo {
                            name: t.name.to_string(),
                            exposed: exposed_name(name, &t.name),
                            description: t.description.as_deref().unwrap_or("").to_string(),
                            risk: risk.unwrap_or(Risk::External),
                            hidden: risk.is_none(),
                            risk_from: from.into(),
                        }
                    })
                    .collect()
            })
            .unwrap_or_default();
        Ok(McpToolList {
            server: info,
            tools,
        })
    }

    async fn file_for(&self, workspace: Option<&str>) -> Result<PathBuf> {
        Ok(match workspace {
            Some(w) => self.project_dir(w).await?.1.join(PROJECT_FILE),
            None => self.user_file(),
        })
    }

    /// `POST /v1/mcp/servers`: write the entry, then try to connect (the answer shows the state).
    pub async fn add(&self, req: NewMcpServer) -> Result<McpServerInfo> {
        validate(&req.name, &req.config)?;
        let file = self.file_for(req.workspace.as_deref()).await?;
        let mut f = read_file(&file).map_err(McpError::Invalid)?;
        if f.servers.contains_key(&req.name) && !req.replace {
            return Err(McpError::Conflict(format!(
                "MCP server `{}` already exists; remove it first or replace it",
                req.name
            )));
        }
        f.servers.insert(req.name.clone(), req.config.clone());
        write_file(&file, &f)?;
        tracing::info!(server = %req.name, file = %file.display(), "MCP server added");
        let ws = match &req.workspace {
            Some(w) => Some(self.project_dir(w).await?.0),
            None => None,
        };
        let e = self.entry(&req.name, ws.as_deref()).await?;
        {
            let mut st = self.states.lock().expect("mcp states");
            st.insert(e.key.clone(), State::new(e.cfg.clone()));
        }
        if e.cfg.enabled {
            self.connect(e.clone()).await;
        }
        Ok(self.info(&e))
    }

    /// `DELETE /v1/mcp/servers/{name}`: remove the entry and close its connection.
    pub async fn remove(&self, name: &str, workspace: Option<&str>) -> Result<McpServerRemoved> {
        check_name(name)?;
        let file = self.file_for(workspace).await?;
        let mut f = read_file(&file).map_err(McpError::Invalid)?;
        if f.servers.remove(name).is_none() {
            return Err(McpError::NotFound(format!(
                "no MCP server `{name}` in {}",
                file.display()
            )));
        }
        write_file(&file, &f)?;
        let ws = match workspace {
            Some(w) => Some(self.project_dir(w).await?.0),
            None => None,
        };
        self.states.lock().expect("mcp states").remove(&Key {
            workspace: ws,
            name: name.to_string(),
        });
        tracing::info!(server = name, "MCP server removed");
        Ok(McpServerRemoved {
            name: name.to_string(),
            file: file.display().to_string(),
        })
    }

    /// Run a tool: the server is the thread's project server with that name, else the user's.
    async fn call(
        &self,
        server: &str,
        tool: &str,
        args: Value,
        workspace: Option<&str>,
    ) -> std::result::Result<String, String> {
        let e = self
            .entry(server, workspace)
            .await
            .map_err(|e| e.to_string())?;
        let known = {
            let st = self.states.lock().expect("mcp states");
            st.get(&e.key).and_then(|s| {
                s.tools
                    .iter()
                    .find(|t| t.name == tool)
                    .map(|t| t.annotations.as_ref().and_then(|a| a.read_only_hint))
            })
        };
        let Some(hint) = known else {
            return Err(format!(
                "MCP server `{server}` offers no tool `{tool}` in this thread"
            ));
        };
        if risk_for(&e.cfg, tool, hint).0.is_none() {
            return Err(format!("tool `{tool}` of `{server}` is turned off"));
        }
        let conn = {
            let st = self.states.lock().expect("mcp states");
            st.get(&e.key).and_then(|s| s.conn.clone())
        };
        let conn = match conn {
            Some(c) if !c.client.is_closed() => c,
            _ => {
                self.connect(e.clone()).await;
                let st = self.states.lock().expect("mcp states");
                match st.get(&e.key).and_then(|s| s.conn.clone()) {
                    Some(c) => c,
                    None => {
                        return Err(format!(
                            "MCP server `{server}` is unavailable: {}",
                            st.get(&e.key)
                                .and_then(|s| s.error.clone())
                                .unwrap_or_default()
                        ));
                    }
                }
            }
        };
        let args = match args {
            Value::Object(m) => m,
            Value::Null => serde_json::Map::new(),
            _ => return Err("arguments must be an object".into()),
        };
        let limit = e
            .cfg
            .timeout_s
            .map(Duration::from_secs)
            .unwrap_or(CALL_TIMEOUT);
        let req = CallToolRequestParams::new(tool.to_string()).with_arguments(args);
        let r = match tokio::time::timeout(limit, conn.client.call_tool(req)).await {
            Err(_) => {
                return Err(format!(
                    "`{tool}` did not finish within {} s",
                    limit.as_secs()
                ));
            }
            Ok(Err(err)) => {
                if conn.client.is_closed() {
                    let mut st = self.states.lock().expect("mcp states");
                    if let Some(s) = st.get_mut(&e.key) {
                        s.conn = None;
                        s.error = Some(format!("connection lost: {err}"));
                    }
                }
                return Err(format!("MCP call failed: {err}"));
            }
            Ok(Ok(r)) => r,
        };
        let text = result_text(&r);
        if r.is_error == Some(true) {
            Err(if text.is_empty() {
                "the MCP tool reported an error".into()
            } else {
                text
            })
        } else {
            Ok(text)
        }
    }

    /// Tools offered in a scope, from the connected servers.
    fn offered_in(&self, workspace: Option<&str>) -> Vec<Arc<dyn Tool>> {
        let st = self.states.lock().expect("mcp states");
        let mut by_name: BTreeMap<String, Arc<dyn Tool>> = BTreeMap::new();
        // user servers first, then the project's replace them by server name
        let mut keys: Vec<&Key> = st
            .keys()
            .filter(|k| k.workspace.is_none() || k.workspace.as_deref() == workspace)
            .collect();
        keys.sort_by_key(|k| (k.workspace.is_some(), k.name.clone()));
        let project_servers: Vec<String> = keys
            .iter()
            .filter(|k| k.workspace.is_some())
            .map(|k| k.name.clone())
            .collect();
        for k in keys {
            if k.workspace.is_none() && project_servers.contains(&k.name) {
                continue;
            }
            let s = &st[k];
            if !s.cfg.enabled || s.conn.is_none() {
                continue;
            }
            for t in &s.tools {
                if let Some(tool) = self.tool_of(&k.name, &s.cfg, t) {
                    by_name.insert(tool.name().to_string(), tool);
                }
            }
        }
        by_name.into_values().collect()
    }

    fn tool_of(
        &self,
        server: &str,
        cfg: &McpServerConfig,
        t: &rmcp::model::Tool,
    ) -> Option<Arc<dyn Tool>> {
        let (risk, _) = risk_for(
            cfg,
            &t.name,
            t.annotations.as_ref().and_then(|a| a.read_only_hint),
        );
        let risk = risk?;
        let mut description = t
            .description
            .as_deref()
            .or(t.title.as_deref())
            .unwrap_or("")
            .trim()
            .to_string();
        if description.chars().count() > MAX_DESCRIPTION {
            description = description
                .chars()
                .take(MAX_DESCRIPTION - 1)
                .collect::<String>()
                + "…";
        }
        Some(Arc::new(McpTool {
            clients: self.arc(),
            server: server.to_string(),
            tool: t.name.to_string(),
            exposed: exposed_name(server, &t.name),
            description: format!("{description} (MCP server «{server}»)"),
            parameters: Value::Object((*t.input_schema).clone()),
            risk,
        }))
    }
}

/// Text of a tool result: text blocks, else the structured content; other blocks are named.
pub fn result_text(r: &rmcp::model::CallToolResult) -> String {
    let mut parts: Vec<String> = Vec::new();
    for c in &r.content {
        if let Some(t) = c.as_text() {
            parts.push(t.text.clone());
        } else {
            let v = serde_json::to_value(c).unwrap_or(Value::Null);
            let kind = v.get("type").and_then(Value::as_str).unwrap_or("content");
            match kind {
                "resource" => {
                    let res = &v["resource"];
                    match res.get("text").and_then(Value::as_str) {
                        Some(t) => parts.push(t.to_string()),
                        None => parts.push(format!(
                            "[resource {}]",
                            res.get("uri").and_then(Value::as_str).unwrap_or("")
                        )),
                    }
                }
                "resource_link" => parts.push(format!(
                    "[resource link {}]",
                    v.get("uri").and_then(Value::as_str).unwrap_or("")
                )),
                k => parts.push(format!(
                    "[{k} {} omitted]",
                    v.get("mimeType").and_then(Value::as_str).unwrap_or("")
                )),
            }
        }
    }
    if parts.is_empty()
        && let Some(s) = &r.structured_content
    {
        return s.to_string();
    }
    parts.join("\n")
}

impl ToolSource for McpClients {
    fn get(&self, name: &str) -> Option<Arc<dyn Tool>> {
        if !name.starts_with("mcp__") {
            return None;
        }
        // the same exposed name can exist in several scopes: the strictest risk wins
        let st = self.states.lock().expect("mcp states");
        let mut best: Option<Arc<dyn Tool>> = None;
        for (k, s) in st.iter() {
            if !s.cfg.enabled {
                continue;
            }
            for t in &s.tools {
                if exposed_name(&k.name, &t.name) != name {
                    continue;
                }
                if let Some(tool) = self.tool_of(&k.name, &s.cfg, t)
                    && best
                        .as_ref()
                        .is_none_or(|b| rank(tool.risk()) > rank(b.risk()))
                {
                    best = Some(tool);
                }
            }
        }
        best
    }

    fn offered(&self, workspace: Option<&str>) -> Vec<Arc<dyn Tool>> {
        self.offered_in(workspace)
    }

    fn all(&self) -> Vec<Arc<dyn Tool>> {
        let st = self.states.lock().expect("mcp states");
        let mut by_name: BTreeMap<String, Arc<dyn Tool>> = BTreeMap::new();
        for (k, s) in st.iter() {
            for t in &s.tools {
                if let Some(tool) = self.tool_of(&k.name, &s.cfg, t) {
                    by_name.entry(tool.name().to_string()).or_insert(tool);
                }
            }
        }
        by_name.into_values().collect()
    }

    fn prepare<'a>(&'a self, workspace: Option<&'a str>) -> BoxFuture<'a, ()> {
        Box::pin(McpClients::prepare(self, workspace))
    }
}

/// One MCP tool as the model sees it.
struct McpTool {
    clients: Arc<McpClients>,
    server: String,
    tool: String,
    exposed: String,
    description: String,
    parameters: Value,
    risk: Risk,
}

impl Tool for McpTool {
    fn name(&self) -> &str {
        &self.exposed
    }

    fn description(&self) -> &str {
        &self.description
    }

    fn parameters(&self) -> Value {
        self.parameters.clone()
    }

    fn risk(&self) -> Risk {
        self.risk
    }

    fn untrusted_output(&self) -> bool {
        true
    }

    fn prepare(&self, args: &Value) -> std::result::Result<Option<String>, String> {
        let a = serde_json::to_string_pretty(args).unwrap_or_default();
        Ok(Some(format!(
            "MCP «{}» → {}\n{}",
            self.server,
            self.tool,
            a.chars().take(2000).collect::<String>()
        )))
    }

    fn call<'a>(
        &'a self,
        args: Value,
        ctx: &'a ToolCtx,
    ) -> BoxFuture<'a, std::result::Result<String, String>> {
        Box::pin(async move {
            self.clients
                .call(&self.server, &self.tool, args, ctx.workspace_id.as_deref())
                .await
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg(tools: &[(&str, &str)]) -> McpServerConfig {
        let mut c = McpServerConfig::new("stdio");
        c.command = Some("x".into());
        c.tools = tools
            .iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect();
        c
    }

    #[test]
    fn risk_rules_hints_and_defaults() {
        let c = cfg(&[
            ("search_*", "read"),
            ("search_secret*", "external"),
            ("delete_repo", "off"),
            ("create_issue", "write"),
        ]);
        let cases = [
            ("search_code", None, Some(Risk::Read), "rule"),
            ("search_secrets", None, Some(Risk::External), "rule"),
            ("delete_repo", Some(true), None, "rule"),
            ("create_issue", Some(true), Some(Risk::Write), "rule"),
            ("get_me", Some(true), Some(Risk::Read), "read_only_hint"),
            ("get_me", Some(false), Some(Risk::External), "default"),
            ("push", None, Some(Risk::External), "default"),
        ];
        for (tool, hint, risk, from) in cases {
            assert_eq!(risk_for(&c, tool, hint), (risk, from), "{tool}");
        }
        let mut c = cfg(&[]);
        c.trust_read_only_hint = false;
        assert_eq!(risk_for(&c, "get_me", Some(true)).0, Some(Risk::External));
    }

    #[test]
    fn globs() {
        assert!(glob("*", "a"));
        assert!(glob("a*c", "abc"));
        assert!(glob("*_issue", "create_issue"));
        assert!(!glob("a*c", "ab"));
        assert!(glob("a*b*c", "aXbYc"));
        assert!(!glob("a*b*c", "acb"));
    }

    #[test]
    fn names_and_validation() {
        assert_eq!(exposed_name("gh", "get.me/now"), "mcp__gh__get_me_now");
        assert_eq!(exposed_name("gh", &"x".repeat(100)).len(), 64);
        for bad in ["", "Gh", "-a", "a b", &"a".repeat(25)] {
            assert!(check_name(bad).is_err(), "{bad}");
        }
        let ok = cfg(&[]);
        validate("fs", &ok).unwrap();
        let mut h = McpServerConfig::new("http");
        h.url = Some("http://example.com/mcp".into());
        assert!(validate("gh", &h).is_err());
        h.url = Some("http://127.0.0.1:9/mcp".into());
        validate("gh", &h).unwrap();
        h.url = Some("https://api.example.com/mcp".into());
        h.headers
            .insert("Authorization".into(), "Bearer ${secret:gh}".into());
        validate("gh", &h).unwrap();
        h.command = Some("x".into());
        assert!(validate("gh", &h).is_err());
        let mut s = cfg(&[("x", "maybe")]);
        assert!(validate("fs", &s).is_err());
        s.tools.clear();
        s.timeout_s = Some(0);
        assert!(validate("fs", &s).is_err());
        let mut t = McpServerConfig::new("ftp");
        t.command = Some("x".into());
        assert!(validate("fs", &t).is_err());
    }

    #[test]
    fn secret_placeholders_are_filled_and_reported() {
        let get = |a: &str| (a == "gh").then(|| "tok".to_string());
        assert_eq!(fill("Bearer ${secret:gh}", &get).unwrap(), "Bearer tok");
        assert_eq!(fill("plain", &get).unwrap(), "plain");
        let e = fill("${secret:nope}", &get).unwrap_err();
        assert!(
            e.contains("lh secret set nope") && !e.contains("tok"),
            "{e}"
        );
        assert!(fill("${secret:gh", &get).is_err());
        let mut c = McpServerConfig::new("http");
        c.headers
            .insert("A".into(), "${secret:b} ${secret:a}".into());
        assert_eq!(secret_accounts(&c), vec!["a", "b"]);
    }

    #[test]
    fn config_file_round_trip_keeps_defaults() {
        let t = tempfile::tempdir().unwrap();
        let p = t.path().join("mcp.yaml");
        assert_eq!(read_file(&p).unwrap(), McpFile::default());
        std::fs::write(
            &p,
            "servers:\n  fs:\n    transport: stdio\n    command: srv\n",
        )
        .unwrap();
        let f = read_file(&p).unwrap();
        let c = &f.servers["fs"];
        assert!(c.enabled && c.trust_read_only_hint);
        write_file(&p, &f).unwrap();
        assert_eq!(read_file(&p).unwrap(), f);
        std::fs::write(&p, "servers:\n  fs:\n    transport: stdio\n    bogus: 1\n").unwrap();
        assert!(read_file(&p).is_err());
    }
}
