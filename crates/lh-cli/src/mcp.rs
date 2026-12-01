//! `lh mcp serve|log|install` (spec: memory-mcp-server): the user's memory for other agents
//! (Claude Code, Codex, Cursor) over MCP on stdio, through the running daemon.
//!
//! The server is read-mostly: `memory_search` and `memory_get`, plus `memory_propose` (a review
//! candidate, never an active fact) when `mcp.allow_propose` is on. Private facts are filtered
//! by the daemon (`external=true`), which also records every call in the access log.

use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use lh_client::{Daemon, Error as Failure};
use lh_proto::{
    FactHits, FactSource, McpLog, McpStatus, MemoryCandidate, MemoryFact, ProposeCandidate,
};
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, Implementation,
    InitializeRequestParams, InitializeResult, JsonObject, ListToolsResult, PaginatedRequestParams,
    ServerCapabilities, ServerConfig, Tool, ToolAnnotations,
};
use rmcp::service::RequestContext;
use rmcp::{ErrorData as McpError, RoleServer, ServerHandler, ServiceExt};
use serde_json::{Value, json};

use crate::chat::report;

/// Name of the server in client configurations.
pub const SERVER_NAME: &str = "little-helper";

const SEARCH: &str = "memory_search";
const GET: &str = "memory_get";
const PROPOSE: &str = "memory_propose";

/// The MCP server: a thin adapter from tool calls to daemon requests.
pub struct MemoryServer {
    daemon: Daemon,
    /// `mcp.allow_propose` as last read from the daemon.
    allow_propose: AtomicBool,
    /// Client name from `initialize` (`clientInfo.name`, else `title`), kept here as well
    /// because some clients' later requests arrive without the peer info attached.
    client: std::sync::Mutex<Option<String>>,
}

impl MemoryServer {
    pub fn new(daemon: Daemon) -> MemoryServer {
        MemoryServer {
            daemon,
            allow_propose: AtomicBool::new(false),
            client: std::sync::Mutex::new(None),
        }
    }

    /// Ask the daemon what the server may offer; remembers `allow_propose`.
    async fn status(&self) -> Result<McpStatus, Failure> {
        let s: McpStatus = self.daemon.get("/v1/mcp").await?;
        self.allow_propose.store(s.allow_propose, Ordering::SeqCst);
        Ok(s)
    }

    fn tools(&self) -> Vec<Tool> {
        let mut v = vec![search_tool(), get_tool()];
        if self.allow_propose.load(Ordering::SeqCst) {
            v.push(propose_tool());
        }
        v
    }

    async fn call(&self, name: &str, args: &JsonObject, client: &str) -> CallToolResult {
        let r = match name {
            SEARCH => self.search(args, client).await,
            GET => self.get(args, client).await,
            PROPOSE => self.propose(args, client).await,
            _ => Err(format!("unknown tool `{name}`")),
        };
        match r {
            Ok(v) => CallToolResult::success(vec![ContentBlock::text(v.to_string())]),
            Err(m) => CallToolResult::error(vec![ContentBlock::text(m)]),
        }
    }

    async fn search(&self, args: &JsonObject, client: &str) -> Result<Value, String> {
        // empty or missing query = overview of what is stored
        let query = args
            .get("query")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or_default()
            .to_string();
        let mut url = query_url("/v1/memory/search", client);
        url.query_pairs_mut().append_pair("q", &query);
        if let Some(n) = args.get("limit").and_then(Value::as_u64) {
            url.query_pairs_mut().append_pair("limit", &n.to_string());
        }
        if args.get("include_history").and_then(Value::as_bool) == Some(true) {
            url.query_pairs_mut().append_pair("history", "true");
        }
        let hits: FactHits = self.daemon.get(&path_of(&url)).await.map_err(failure)?;
        let facts: Vec<Value> = hits
            .facts
            .into_iter()
            .map(|h| {
                let mut v = fact_json(&h.fact, h.current);
                v["score"] = json!(h.score);
                v
            })
            .collect();
        Ok(json!({ "facts": facts }))
    }

    async fn get(&self, args: &JsonObject, client: &str) -> Result<Value, String> {
        let id = str_arg(args, "id")?;
        let mut url = query_url("/v1/memory/facts/", client);
        url.path_segments_mut()
            .map_err(|()| "bad url".to_string())?
            .pop_if_empty()
            .push(&id);
        match self.daemon.get::<MemoryFact>(&path_of(&url)).await {
            Ok(f) => {
                let current = f.valid_to.is_none();
                let mut v = fact_json(&f, current);
                v["entities"] = json!(f.entities);
                Ok(v)
            }
            Err(Failure::Api(e)) if e.error.code == "not_found" => {
                Err(format!("not found: no fact with id {id}"))
            }
            Err(f) => Err(failure(f)),
        }
    }

    async fn propose(&self, args: &JsonObject, client: &str) -> Result<Value, String> {
        let text = str_arg(args, "text")?;
        let entities = match args.get("entities") {
            None | Some(Value::Null) => vec![],
            Some(Value::Array(a)) => a
                .iter()
                .filter_map(|e| e.as_str().map(str::to_string))
                .collect(),
            Some(_) => return Err("`entities` must be an array of strings".into()),
        };
        let body = ProposeCandidate {
            text,
            kind: args.get("kind").and_then(Value::as_str).map(str::to_string),
            entities,
            source: FactSource::Mcp {
                client: client.to_string(),
            },
        };
        let url = query_url("/v1/memory/candidates", client);
        let c: MemoryCandidate = self
            .daemon
            .post(&path_of(&url), &body)
            .await
            .map_err(failure)?;
        Ok(json!({
            "proposed": c.id,
            "status": "waiting for the user's review; it is not remembered until the user accepts it",
        }))
    }
}

/// Wire fact for MCP clients: text, kind, validity and source.
fn fact_json(f: &MemoryFact, current: bool) -> Value {
    json!({
        "id": f.id,
        "text": f.text,
        "kind": f.kind,
        "current": current,
        "valid_from": f.valid_from,
        "valid_to": f.valid_to,
        "source": f.source.label(),
    })
}

fn str_arg(args: &JsonObject, name: &str) -> Result<String, String> {
    args.get(name)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .ok_or_else(|| format!("`{name}` is required and must be a non-empty string"))
}

/// `path` on a placeholder base, marked as an external call from `client`.
fn query_url(path: &str, client: &str) -> reqwest::Url {
    let mut url = reqwest::Url::parse("http://daemon").expect("static url");
    url.set_path(path);
    url.query_pairs_mut()
        .append_pair("external", "true")
        .append_pair("client", client);
    url
}

fn path_of(url: &reqwest::Url) -> String {
    match url.query() {
        Some(q) => format!("{}?{q}", url.path()),
        None => url.path().to_string(),
    }
}

fn not_running(base: &str) -> String {
    format!(
        "Little Helper daemon is not running at {base}. Start it with `lhd`, or run it at login with `lh service install`."
    )
}

fn failure(f: Failure) -> String {
    match f {
        Failure::NotRunning => not_running("its address"),
        Failure::Api(e) => format!("[{}] {}", e.error.code, e.error.message),
        Failure::Other(m) => m,
    }
}

fn schema(v: Value) -> Arc<JsonObject> {
    match v {
        Value::Object(o) => Arc::new(o),
        _ => unreachable!("tool schemas are objects"),
    }
}

fn read_only() -> ToolAnnotations {
    ToolAnnotations::from_raw(None, Some(true), Some(false), Some(true), Some(false))
}

fn search_tool() -> Tool {
    let mut t = Tool::new(
        SEARCH,
        "Search what Little Helper remembers about the user: preferences, facts, people, rules. Use short keywords (e.g. \"отчёты\", \"кофе\"); leave `query` empty to list everything stored (pinned first, newest next) — do that for broad questions like \"what do you know about me\". Returns {facts: [{id, text, kind, current, valid_from, valid_to, source, score}]}, best first. Set include_history for facts that are no longer true (with their validity periods).",
        schema(json!({
            "type": "object",
            "properties": {
                "query": {"type": "string", "description": "Keywords to look for (any language). Empty or omitted: list all stored facts."},
                "limit": {"type": "integer", "minimum": 1, "maximum": 50, "description": "At most this many facts (default 10)."},
                "include_history": {"type": "boolean", "description": "Also return replaced or forgotten facts. Default: false."}
            },
            "additionalProperties": false
        })),
    );
    t.annotations = Some(read_only());
    t
}

fn get_tool() -> Tool {
    let mut t = Tool::new(
        GET,
        "Get one remembered fact by id: {id, text, kind, entities, current, valid_from, valid_to, source}.",
        schema(json!({
            "type": "object",
            "properties": {"id": {"type": "string", "description": "Fact id from memory_search."}},
            "required": ["id"],
            "additionalProperties": false
        })),
    );
    t.annotations = Some(read_only());
    t
}

fn propose_tool() -> Tool {
    let mut t = Tool::new(
        PROPOSE,
        "Propose a durable fact about the user (a preference, rule, person, fact) for Little Helper's memory. It goes to the user's review queue and is not remembered until the user accepts it.",
        schema(json!({
            "type": "object",
            "properties": {
                "text": {"type": "string", "description": "The fact as one short sentence, e.g. \"Prefers TypeScript\"."},
                "kind": {"type": "string", "enum": ["preference", "fact", "person", "rule", "other"], "description": "Default: fact."},
                "entities": {"type": "array", "items": {"type": "string"}, "description": "What the fact is about."}
            },
            "required": ["text"],
            "additionalProperties": false
        })),
    );
    t.annotations = Some(ToolAnnotations::from_raw(
        None,
        Some(false),
        Some(false),
        Some(false),
        Some(false),
    ));
    t
}

impl ServerHandler for MemoryServer {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(
                Implementation::new(SERVER_NAME, env!("CARGO_PKG_VERSION"))
                    .with_title("Little Helper memory"),
            )
            .with_instructions(
                "The user's long-term memory kept by Little Helper. Use memory_search before asking the user about their preferences, rules or background.",
            )
    }

    /// Fails the handshake when the daemon cannot be reached, with how to start it (spec:
    /// "MCP server over stdio").
    async fn initialize(
        &self,
        request: InitializeRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<InitializeResult, McpError> {
        match self.status().await {
            Ok(_) => {}
            Err(Failure::NotRunning) => {
                return Err(McpError::internal_error(
                    not_running(self.daemon.base()),
                    None,
                ));
            }
            Err(f) => {
                return Err(McpError::internal_error(
                    format!("cannot use the Little Helper daemon: {}", failure(f)),
                    None,
                ));
            }
        }
        trace_initialize(&request);
        if let Some(name) = client_name(&request.client_info) {
            *self.client.lock().expect("client lock") = Some(name);
        }
        context.peer.set_peer_info(request.clone());
        self.negotiate_initialize(&request)
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, McpError> {
        // settings may have changed since `initialize`; on failure the last value stands
        let _ = self.status().await;
        Ok(ListToolsResult::with_all_items(self.tools()))
    }

    fn get_tool(&self, name: &str) -> Option<Tool> {
        self.tools().into_iter().find(|t| t.name == name)
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, McpError> {
        // MCP 2026-07-28 has no `initialize`: the client sends its identity in each request's
        // `_meta` (`io.modelcontextprotocol/clientInfo`, SEP-2575). `client_info()` checks the
        // request meta first and falls back to the handshake's peer info.
        let client = context
            .client_info()
            .and_then(|i| client_name(&i))
            .or_else(|| self.client.lock().expect("client lock").clone())
            .unwrap_or_else(|| "unknown".into());
        let known = matches!(request.name.as_ref(), SEARCH | GET)
            || (request.name == PROPOSE && self.allow_propose.load(Ordering::SeqCst));
        if !known {
            return Err(McpError::invalid_params(
                Cow::Owned(format!("unknown tool `{}`", request.name)),
                None,
            ));
        }
        let args = request.arguments.unwrap_or_default();
        Ok(self.call(&request.name, &args, &client).await.into())
    }
}

/// `lh mcp serve`: run until the client closes stdin.
pub async fn serve(base: &str) -> ExitCode {
    let server = MemoryServer::new(Daemon::from_env(base));
    let running = match server.serve(rmcp::transport::stdio()).await {
        Ok(r) => r,
        Err(e) => {
            eprintln!("lh mcp serve: {e}");
            return ExitCode::from(1);
        }
    };
    match running.waiting().await {
        Ok(_) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("lh mcp serve: {e}");
            ExitCode::from(1)
        }
    }
}

/// `lh mcp log`: the access log, newest first.
pub async fn log(base: &str, limit: usize, as_json: bool) -> ExitCode {
    let d = Daemon::from_env(base);
    let log: McpLog = match d.get(&format!("/v1/mcp/log?limit={limit}")).await {
        Ok(l) => l,
        Err(f) => return report(f, d.base()),
    };
    if as_json {
        println!("{}", serde_json::to_string_pretty(&log).expect("json"));
        return ExitCode::SUCCESS;
    }
    if log.entries.is_empty() {
        println!("No MCP access in the last 90 days.");
    }
    for e in &log.entries {
        println!(
            "{}  {}  {}  {}  ({} result{})",
            local_time(&e.time),
            e.client,
            e.tool,
            e.query,
            e.results,
            if e.results == 1 { "" } else { "s" }
        );
    }
    ExitCode::SUCCESS
}

fn local_time(ts: &str) -> String {
    match ts.parse::<jiff::Timestamp>() {
        Ok(t) => t
            .to_zoned_datetime(jiff::tz::TimeZone::system())
            .strftime("%Y-%m-%d %H:%M:%S")
            .to_string(),
        Err(_) => ts.to_string(),
    }
}

/// An MCP client `lh mcp install` knows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum Client {
    ClaudeCode,
    Codex,
    Cursor,
}

/// How a client starts the server: absolute `lh` path, arguments, environment.
#[derive(Debug, Clone, PartialEq)]
pub struct Launch {
    pub command: String,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
}

impl Launch {
    /// This `lh` binary with `mcp serve`; `LH_HOME` and a non-default `LH_DAEMON` are passed
    /// on so the server reaches the same daemon and token.
    pub fn current(base: &str) -> Launch {
        let exe = std::env::current_exe()
            .and_then(|p| p.canonicalize())
            .unwrap_or_else(|_| PathBuf::from("lh"));
        let mut env = Vec::new();
        if let Some(h) = std::env::var("LH_HOME").ok().filter(|h| !h.is_empty()) {
            env.push(("LH_HOME".to_string(), h));
        }
        let default = format!("http://{}", lh_proto::DEFAULT_LISTEN);
        if base.trim_end_matches('/') != default {
            env.push(("LH_DAEMON".to_string(), base.to_string()));
        }
        Launch {
            command: exe.to_string_lossy().into_owned(),
            args: vec!["mcp".into(), "serve".into()],
            env,
        }
    }
}

/// Arguments of `claude mcp add` for a user-scoped stdio server (Claude Code docs, "Option 3:
/// local stdio server" and "MCP installation scopes").
pub fn claude_args(l: &Launch) -> Vec<String> {
    let mut v: Vec<String> = ["mcp", "add", SERVER_NAME, "--transport", "stdio"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    v.extend(["--scope".into(), "user".into()]);
    for (k, val) in &l.env {
        v.extend(["--env".into(), format!("{k}={val}")]);
    }
    v.push("--".into());
    v.push(l.command.clone());
    v.extend(l.args.iter().cloned());
    v
}

fn shell_quote(s: &str) -> String {
    if !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_./=:@+,".contains(c))
    {
        s.to_string()
    } else {
        format!("'{}'", s.replace('\'', r"'\''"))
    }
}

fn toml_str(s: &str) -> String {
    serde_json::to_string(s).expect("json string") // a JSON string is a valid TOML basic string
}

/// The `[mcp_servers.little-helper]` table for `~/.codex/config.toml` (Codex docs, "Configure
/// with config.toml").
pub fn codex_table(l: &Launch) -> String {
    let args: Vec<String> = l.args.iter().map(|a| toml_str(a)).collect();
    let mut s = format!(
        "[mcp_servers.{SERVER_NAME}]\ncommand = {}\nargs = [{}]\n",
        toml_str(&l.command),
        args.join(", ")
    );
    if !l.env.is_empty() {
        s.push_str(&format!("\n[mcp_servers.{SERVER_NAME}.env]\n"));
        for (k, v) in &l.env {
            s.push_str(&format!("{k} = {}\n", toml_str(v)));
        }
    }
    s
}

/// The `mcpServers` entry for `~/.cursor/mcp.json` (Cursor docs, "STDIO server
/// configuration").
pub fn cursor_entry(l: &Launch) -> Value {
    let mut v = json!({"type": "stdio", "command": l.command, "args": l.args});
    if !l.env.is_empty() {
        let env: serde_json::Map<String, Value> = l
            .env
            .iter()
            .map(|(k, v)| (k.clone(), Value::String(v.clone())))
            .collect();
        v["env"] = Value::Object(env);
    }
    v
}

/// `lh mcp install <client> [--write]`.
pub fn install(base: &str, client: Client, write: bool) -> ExitCode {
    let home = lh_platform::paths::home();
    let l = Launch::current(base);
    let r = match client {
        Client::ClaudeCode => install_claude(&home, &l, write),
        Client::Codex => install_codex(&home, &l, write),
        Client::Cursor => install_cursor(&home, &l, write),
    };
    match r {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::from(1)
        }
    }
}

const DRY_RUN: &str =
    "Nothing was changed. Run again with --write to apply it (a backup of the file is kept).";

/// Copy `file` to `<file>.lh-backup-<time>`; the backup path, or `None` when there was no file.
fn backup(file: &Path) -> Result<Option<PathBuf>, String> {
    if !file.exists() {
        return Ok(None);
    }
    let stamp = jiff::ZonedDateTime::now()
        .strftime("%Y%m%d-%H%M%S")
        .to_string();
    let name = format!(
        "{}.lh-backup-{stamp}",
        file.file_name().unwrap_or_default().to_string_lossy()
    );
    let to = file.with_file_name(name);
    std::fs::copy(file, &to).map_err(|e| format!("cannot back up {}: {e}", file.display()))?;
    Ok(Some(to))
}

fn backed_up(b: Option<PathBuf>) {
    if let Some(b) = b {
        println!("Backup of the previous file: {}", b.display());
    }
}

fn install_claude(home: &Path, l: &Launch, write: bool) -> Result<(), String> {
    let args = claude_args(l);
    let line = std::iter::once("claude".to_string())
        .chain(args.iter().map(|a| shell_quote(a)))
        .collect::<Vec<_>>()
        .join(" ");
    println!("Claude Code: add Little Helper memory for all your projects (user scope):\n");
    println!("  {line}\n");
    let file = lh_platform::paths::mcp_clients::claude_code(home);
    if !write {
        println!("{DRY_RUN}");
        return Ok(());
    }
    println!("Running it (Claude Code writes {})…", file.display());
    let b = backup(&file)?;
    let status = std::process::Command::new("claude")
        .args(&args)
        .status()
        .map_err(|e| {
            format!(
                "cannot run `claude` ({e}); install Claude Code or run the command above yourself"
            )
        })?;
    backed_up(b);
    if !status.success() {
        return Err(format!("`claude mcp add` failed ({status})"));
    }
    println!("Done. Check it with: claude mcp list");
    Ok(())
}

fn install_codex(home: &Path, l: &Launch, write: bool) -> Result<(), String> {
    let file = lh_platform::paths::mcp_clients::codex(home);
    let table = codex_table(l);
    println!("Codex: add this to {}:\n", file.display());
    println!("{table}");
    if !write {
        println!("{DRY_RUN}");
        return Ok(());
    }
    let old = match std::fs::read_to_string(&file) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(format!("cannot read {}: {e}", file.display())),
    };
    if old.contains(&table) {
        println!("Already configured in {}; nothing changed.", file.display());
        return Ok(());
    }
    let header = |line: &str| {
        let t: String = line.chars().filter(|c| !c.is_whitespace()).collect();
        t == format!("[mcp_servers.{SERVER_NAME}]")
            || t == format!("[mcp_servers.\"{SERVER_NAME}\"]")
    };
    if old.lines().any(header) {
        return Err(format!(
            "{} already has a [mcp_servers.{SERVER_NAME}] table with other settings; edit or remove it by hand, then run again",
            file.display()
        ));
    }
    let mut new = old.clone();
    if !new.is_empty() {
        if !new.ends_with('\n') {
            new.push('\n');
        }
        new.push('\n');
    }
    new.push_str(&table);
    let b = backup(&file)?;
    write_file(&file, &new)?;
    backed_up(b);
    println!("Added to {}. Restart Codex to load it.", file.display());
    Ok(())
}

fn install_cursor(home: &Path, l: &Launch, write: bool) -> Result<(), String> {
    let file = lh_platform::paths::mcp_clients::cursor(home);
    let entry = cursor_entry(l);
    let snippet = json!({"mcpServers": {SERVER_NAME: entry.clone()}});
    println!("Cursor: add this to {}:\n", file.display());
    println!(
        "{}\n",
        serde_json::to_string_pretty(&snippet).expect("json")
    );
    if !write {
        println!("{DRY_RUN}");
        return Ok(());
    }
    let mut doc: Value = match std::fs::read_to_string(&file) {
        Ok(s) if s.trim().is_empty() => json!({}),
        Ok(s) => serde_json::from_str(&s).map_err(|e| {
            format!(
                "{} is not valid JSON ({e}); nothing changed",
                file.display()
            )
        })?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => json!({}),
        Err(e) => return Err(format!("cannot read {}: {e}", file.display())),
    };
    let Some(root) = doc.as_object_mut() else {
        return Err(format!(
            "{} is not a JSON object; nothing changed",
            file.display()
        ));
    };
    let servers = root
        .entry("mcpServers")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .ok_or_else(|| format!("`mcpServers` in {} is not an object", file.display()))?;
    if servers.get(SERVER_NAME) == Some(&entry) {
        println!("Already configured in {}; nothing changed.", file.display());
        return Ok(());
    }
    servers.insert(SERVER_NAME.to_string(), entry);
    let b = backup(&file)?;
    write_file(
        &file,
        &format!("{}\n", serde_json::to_string_pretty(&doc).expect("json")),
    )?;
    backed_up(b);
    println!("Added to {}. Restart Cursor to load it.", file.display());
    Ok(())
}

fn write_file(file: &Path, text: &str) -> Result<(), String> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    }
    std::fs::write(file, text).map_err(|e| format!("cannot write {}: {e}", file.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn launch(env: bool) -> Launch {
        Launch {
            command: "/Applications/Little Helper/lh".into(),
            args: vec!["mcp".into(), "serve".into()],
            env: if env {
                vec![("LH_HOME".into(), "/tmp/h \"x\"".into())]
            } else {
                vec![]
            },
        }
    }

    #[test]
    fn claude_command_is_user_scoped_stdio() {
        let a = claude_args(&launch(true));
        assert_eq!(
            a,
            [
                "mcp",
                "add",
                "little-helper",
                "--transport",
                "stdio",
                "--scope",
                "user",
                "--env",
                "LH_HOME=/tmp/h \"x\"",
                "--",
                "/Applications/Little Helper/lh",
                "mcp",
                "serve"
            ]
        );
        assert_eq!(shell_quote("/a b/lh"), "'/a b/lh'");
        assert_eq!(shell_quote("it's"), r"'it'\''s'");
        assert_eq!(shell_quote("--scope"), "--scope");
    }

    #[test]
    fn codex_table_escapes_strings() {
        let t = codex_table(&launch(true));
        assert_eq!(
            t,
            "[mcp_servers.little-helper]\ncommand = \"/Applications/Little Helper/lh\"\nargs = [\"mcp\", \"serve\"]\n\n[mcp_servers.little-helper.env]\nLH_HOME = \"/tmp/h \\\"x\\\"\"\n"
        );
        assert!(!codex_table(&launch(false)).contains(".env]"));
    }

    #[test]
    fn cursor_entry_is_stdio() {
        let e = cursor_entry(&launch(false));
        assert_eq!(
            e,
            json!({"type": "stdio", "command": "/Applications/Little Helper/lh", "args": ["mcp", "serve"]})
        );
        assert_eq!(
            cursor_entry(&launch(true))["env"]["LH_HOME"],
            "/tmp/h \"x\""
        );
    }
}

/// A readable client name: `clientInfo.name`, or its `title` when the name is empty.
fn client_name(info: &rmcp::model::Implementation) -> Option<String> {
    [Some(info.name.as_str()), info.title.as_deref()]
        .into_iter()
        .flatten()
        .map(str::trim)
        .find(|n| !n.is_empty())
        .map(str::to_string)
}

#[cfg(test)]
mod client_name_tests {
    use super::client_name;
    use rmcp::model::Implementation;

    fn imp(name: &str, title: Option<&str>) -> Implementation {
        let mut i = Implementation::from_build_env();
        i.name = name.into();
        i.title = title.map(str::to_string);
        i
    }

    #[test]
    fn name_preferred_then_title_then_none() {
        assert_eq!(
            client_name(&imp("codex-mcp-client", Some("Codex"))).as_deref(),
            Some("codex-mcp-client")
        );
        assert_eq!(
            client_name(&imp("  ", Some("Codex"))).as_deref(),
            Some("Codex")
        );
        assert_eq!(client_name(&imp("", None)), None);
    }
}

/// Append the client's `initialize` identity (name, title, version, protocol) to
/// `<logs>/mcp-clients.log`, so a client that shows up as "unknown" can be diagnosed.
fn trace_initialize(request: &InitializeRequestParams) {
    use std::io::Write;
    let dir = lh_platform::paths::current().logs;
    if lh_platform::paths::ensure_dir(&dir).is_err() {
        return;
    }
    let line = serde_json::json!({
        "at": jiff::Timestamp::now().to_string(),
        "name": request.client_info.name,
        "title": request.client_info.title,
        "version": request.client_info.version,
        "protocol": request.protocol_version.to_string(),
    });
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("mcp-clients.log"))
    {
        let _ = writeln!(f, "{line}");
    }
}
