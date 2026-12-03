//! memory-mcp-server scenarios: an in-process MCP client (rmcp) talks to `lh mcp serve` over
//! stdio pipes; the server talks to an in-process daemon. Everything lives under a temp
//! `LH_HOME`; `lh mcp install` runs with `HOME` set to a temp dir.

use std::path::Path;
use std::process::Stdio;
use std::sync::Arc;

use assert_cmd::Command;
use lh_proto::{CandidateList, FactList, FactSource, MemoryFact, NewFactRequest};
use predicates::str::contains;
use rmcp::ServiceExt;
use rmcp::model::{
    CallToolRequestParams, CallToolResult, ClientCapabilities, ClientConfig, Implementation,
};
use rmcp::service::RunningService;
use serde_json::{Value, json};

struct Env {
    rt: tokio::runtime::Runtime,
    url: String,
    home: tempfile::TempDir,
}

impl Env {
    fn start(settings: &str) -> Env {
        let home = tempfile::tempdir().unwrap();
        let rt = tokio::runtime::Runtime::new().unwrap();
        let config = home.path().join("config");
        std::fs::create_dir_all(&config).unwrap();
        std::fs::write(config.join("settings.yaml"), settings).unwrap();
        let registry = lh_models::Registry::load(&config).unwrap();
        let models =
            lh_models::Client::new(registry, Arc::new(lh_platform::secrets::MemoryStore::new()));
        let addr = rt.block_on(async {
            let d = lhd::Daemon::open(lhd::Options::new(
                home.path().join("data"),
                config.clone(),
                Arc::new(models),
            ))
            .unwrap();
            let l = lhd::bind("127.0.0.1:0".parse().unwrap()).await.unwrap();
            let a = l.local_addr().unwrap();
            tokio::spawn(lhd::serve(l, d.router(), std::future::pending()));
            a
        });
        Env {
            rt,
            url: format!("http://{addr}"),
            home,
        }
    }

    fn lh(&self) -> Command {
        lh_in(self.home.path(), &self.url)
    }

    fn daemon(&self) -> lh_client::Daemon {
        let token = lh_client::token_from(None, &self.home.path().join("data"));
        lh_client::Daemon::new(&self.url, token)
    }

    fn add(&self, text: &str, private: bool) -> MemoryFact {
        let d = self.daemon();
        self.rt.block_on(async {
            d.post(
                "/v1/memory/facts",
                &NewFactRequest {
                    text: text.into(),
                    kind: Some("rule".into()),
                    private,
                    ..NewFactRequest::default()
                },
            )
            .await
            .unwrap()
        })
    }

    /// Start `lh mcp serve` and connect an MCP client named `client` to it.
    fn connect(
        &self,
        client: &str,
    ) -> Result<RunningService<rmcp::RoleClient, ClientConfig>, String> {
        connect(&self.rt, self.home.path(), &self.url, client)
    }

    fn call(
        &self,
        c: &RunningService<rmcp::RoleClient, ClientConfig>,
        tool: &str,
        args: Value,
    ) -> CallToolResult {
        let Value::Object(args) = args else { panic!() };
        self.rt
            .block_on(
                c.call_tool(CallToolRequestParams::new(tool.to_string()).with_arguments(args)),
            )
            .unwrap()
    }

    fn tools(&self, c: &RunningService<rmcp::RoleClient, ClientConfig>) -> Vec<String> {
        self.rt
            .block_on(c.list_all_tools())
            .unwrap()
            .into_iter()
            .map(|t| t.name.to_string())
            .collect()
    }
}

fn lh_in(home: &Path, daemon: &str) -> Command {
    let mut c = Command::cargo_bin("lh").unwrap();
    c.env("LH_HOME", home)
        .env("LH_SECRET_STORE", "memory")
        .env("LH_DAEMON", daemon)
        .env_remove(lh_proto::API_TOKEN_ENV)
        .env_remove("XDG_CONFIG_HOME");
    c
}

fn connect(
    rt: &tokio::runtime::Runtime,
    home: &Path,
    url: &str,
    client: &str,
) -> Result<RunningService<rmcp::RoleClient, ClientConfig>, String> {
    rt.block_on(async {
        let mut child = tokio::process::Command::new(assert_cmd::cargo::cargo_bin("lh"))
            .args(["mcp", "serve"])
            .env("LH_HOME", home)
            .env("LH_SECRET_STORE", "memory")
            .env("LH_DAEMON", url)
            .env_remove(lh_proto::API_TOKEN_ENV)
            .env_remove("XDG_CONFIG_HOME")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        let stdin = child.stdin.take().unwrap();
        let stdout = child.stdout.take().unwrap();
        // the child lives as long as the test process; kill_on_drop ends it with the runtime
        tokio::spawn(async move {
            let _ = child.wait().await;
        });
        ClientConfig::new(
            ClientCapabilities::default(),
            Implementation::new(client, "1.0.0"),
        )
        .serve((stdout, stdin))
        .await
        .map_err(|e| e.to_string())
    })
}

fn text(r: &CallToolResult) -> String {
    r.content
        .iter()
        .filter_map(|c| c.as_text().map(|t| t.text.clone()))
        .collect::<Vec<_>>()
        .join("\n")
}

fn json_of(r: &CallToolResult) -> Value {
    assert_ne!(r.is_error, Some(true), "tool error: {}", text(r));
    serde_json::from_str(&text(r)).unwrap()
}

#[test]
fn search_from_another_agent() {
    let env = Env::start("");
    let gost = env.add("Пишу отчёты по ГОСТ", false);
    env.add("Отчёты для банка — пароль в сейфе", true);
    env.add("Люблю горы", false);
    let c = env.connect("claude-code").unwrap();
    let tools = env.tools(&c);
    assert_eq!(tools, ["memory_search", "memory_get"]);
    let r = json_of(&env.call(&c, "memory_search", json!({"query": "отчёты"})));
    let facts = r["facts"].as_array().unwrap();
    assert_eq!(facts.len(), 1, "only the non-private match: {r}");
    let f = &facts[0];
    assert_eq!(f["id"], gost.id.as_str());
    assert_eq!(f["text"], "Пишу отчёты по ГОСТ");
    assert_eq!(f["kind"], "rule");
    assert_eq!(f["current"], true);
    assert_eq!(f["source"], "manual");
    assert!(f["valid_from"].is_string() && f["valid_to"].is_null());
    // memory_get returns the same fact
    let g = json_of(&env.call(&c, "memory_get", json!({"id": gost.id})));
    assert_eq!(g["text"], "Пишу отчёты по ГОСТ");
    assert_eq!(g["source"], "manual");
}

#[test]
fn private_fact_by_id() {
    let env = Env::start("");
    let secret = env.add("Диагноз: аллергия на пенициллин", true);
    let c = env.connect("codex").unwrap();
    let r = env.call(&c, "memory_get", json!({"id": secret.id}));
    assert_eq!(r.is_error, Some(true));
    assert!(text(&r).starts_with("not found"), "{}", text(&r));
    // the same answer as for an id that never existed (no existence oracle)
    let r2 = env.call(&c, "memory_get", json!({"id": "f-nope"}));
    assert_eq!(r2.is_error, Some(true));
    assert!(text(&r2).starts_with("not found"));
    // and search never returns it, with or without history
    for history in [false, true] {
        let s = json_of(&env.call(
            &c,
            "memory_search",
            json!({"query": "аллергия пенициллин", "include_history": history}),
        ));
        assert_eq!(s["facts"], json!([]), "{s}");
    }
    // the daemon filters too, not only the MCP layer
    let d = env.daemon();
    let e = env
        .rt
        .block_on(d.get::<MemoryFact>(&format!("/v1/memory/facts/{}?external=true", secret.id)))
        .unwrap_err();
    assert!(matches!(e, lh_client::Error::Api(ref a) if a.error.code == "not_found"));
}

#[test]
fn proposal_lands_in_review() {
    let env = Env::start("mcp:\n  allow_propose: true\n");
    let c = env.connect("claude-code").unwrap();
    assert!(env.tools(&c).contains(&"memory_propose".to_string()));
    let r = json_of(&env.call(
        &c,
        "memory_propose",
        json!({"text": "Предпочитает TypeScript", "kind": "preference", "entities": ["TypeScript"]}),
    ));
    assert!(r["proposed"].is_string());
    let d = env.daemon();
    let q: CandidateList = env.rt.block_on(d.get("/v1/memory/candidates")).unwrap();
    assert_eq!(q.candidates.len(), 1);
    let cand = &q.candidates[0];
    assert_eq!(cand.text, "Предпочитает TypeScript");
    assert_eq!(cand.kind, "preference");
    assert_eq!(
        cand.source,
        FactSource::Mcp {
            client: "claude-code".into()
        }
    );
    let facts: FactList = env
        .rt
        .block_on(d.get("/v1/memory/facts?history=true"))
        .unwrap();
    assert!(facts.facts.is_empty(), "no fact is created");
    // the review queue shows where it came from; only the user's accept creates the fact
    env.lh()
        .args(["memory", "review"])
        .write_stdin("a\n")
        .assert()
        .success()
        .stdout(contains("from mcp:claude-code"));
    let facts: FactList = env.rt.block_on(d.get("/v1/memory/facts")).unwrap();
    assert_eq!(facts.facts.len(), 1);
    assert_eq!(facts.facts[0].text, "Предпочитает TypeScript");
    assert_eq!(facts.facts[0].source, FactSource::Manual);
}

#[test]
fn proposal_tool_hidden_when_off() {
    let env = Env::start("");
    let c = env.connect("cursor").unwrap();
    assert!(!env.tools(&c).contains(&"memory_propose".to_string()));
    let r = env.rt.block_on(
        c.call_tool(
            CallToolRequestParams::new("memory_propose")
                .with_arguments(json!({"text": "x"}).as_object().unwrap().clone()),
        ),
    );
    assert!(r.is_err(), "unlisted tool is refused: {r:?}");
    // the daemon refuses too
    let d = env.daemon();
    let e = env
        .rt
        .block_on(d.post::<Value>(
            "/v1/memory/candidates",
            &json!({"text": "x", "source": {"type": "mcp", "client": "cursor"}}),
        ))
        .unwrap_err();
    assert!(matches!(e, lh_client::Error::Api(ref a) if a.error.code == "forbidden"));
    let q: CandidateList = env.rt.block_on(d.get("/v1/memory/candidates")).unwrap();
    assert!(q.candidates.is_empty());
}

#[test]
fn log_entry() {
    let env = Env::start("");
    env.add("Пишу отчёты по ГОСТ", false);
    env.lh()
        .args(["mcp", "log"])
        .assert()
        .success()
        .stdout(contains("No MCP access"));
    let c = env.connect("claude-code").unwrap();
    env.call(&c, "memory_search", json!({"query": "отчёты"}));
    let out = env.lh().args(["mcp", "log"]).assert().success();
    let stdout = String::from_utf8(out.get_output().stdout.clone()).unwrap();
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.len(), 1, "{stdout}");
    assert!(lines[0].contains("claude-code"), "{stdout}");
    assert!(lines[0].contains("memory_search"), "{stdout}");
    assert!(lines[0].contains("отчёты"), "{stdout}");
    assert!(lines[0].contains("(1 result)"), "{stdout}");
    let out = env.lh().args(["mcp", "log", "--json"]).assert().success();
    let log: lh_proto::McpLog = serde_json::from_slice(&out.get_output().stdout).unwrap();
    assert_eq!(log.entries.len(), 1);
    assert_eq!(log.entries[0].client, "claude-code");
    assert_eq!(log.entries[0].query, "отчёты");
}

#[test]
fn daemon_not_running_fails_initialization() {
    let home = tempfile::tempdir().unwrap();
    let rt = tokio::runtime::Runtime::new().unwrap();
    // a port nobody listens on
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let url = format!("http://127.0.0.1:{port}");
    let Err(e) = connect(&rt, home.path(), &url, "codex") else {
        panic!("initialization must fail");
    };
    assert!(e.contains("not running") && e.contains("lhd"), "{e}");
}

fn install(home: &Path, args: &[&str]) -> assert_cmd::assert::Assert {
    let mut c = Command::cargo_bin("lh").unwrap();
    c.env("HOME", home)
        .env_remove("LH_HOME")
        .env_remove("LH_DAEMON")
        .args(["mcp", "install"])
        .args(args);
    c.assert()
}

fn files(dir: &Path) -> Vec<String> {
    let mut v = Vec::new();
    for e in walk(dir) {
        v.push(e.strip_prefix(dir).unwrap().display().to_string());
    }
    v.sort();
    v
}

fn walk(dir: &Path) -> Vec<std::path::PathBuf> {
    let mut v = Vec::new();
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            v.extend(walk(&p));
        }
        v.push(p);
    }
    v
}

#[test]
fn dry_run() {
    let home = tempfile::tempdir().unwrap();
    std::fs::write(home.path().join(".claude.json"), "{\"x\": 1}").unwrap();
    let before = files(home.path());
    install(home.path(), &["claude-code"])
        .success()
        .stdout(contains(
            "claude mcp add little-helper --transport stdio --scope user -- ",
        ))
        .stdout(contains(" mcp serve"))
        .stdout(contains("Nothing was changed"));
    install(home.path(), &["codex"])
        .success()
        .stdout(contains("[mcp_servers.little-helper]"))
        .stdout(contains("args = [\"mcp\", \"serve\"]"));
    install(home.path(), &["cursor"])
        .success()
        .stdout(contains("\"mcpServers\""))
        .stdout(contains("\"type\": \"stdio\""));
    assert_eq!(files(home.path()), before, "no file is created or changed");
    assert_eq!(
        std::fs::read_to_string(home.path().join(".claude.json")).unwrap(),
        "{\"x\": 1}"
    );
}

#[test]
fn write_codex_appends_with_backup() {
    let home = tempfile::tempdir().unwrap();
    let cfg = home.path().join(".codex/config.toml");
    std::fs::create_dir_all(cfg.parent().unwrap()).unwrap();
    let old = "model = \"gpt-6\"\n\n[mcp_servers.context7]\ncommand = \"npx\"\n";
    std::fs::write(&cfg, old).unwrap();
    install(home.path(), &["codex", "--write"])
        .success()
        .stdout(contains("Backup of the previous file"));
    let new = std::fs::read_to_string(&cfg).unwrap();
    assert!(new.starts_with(old), "the old file is kept as is");
    assert!(new.contains("[mcp_servers.little-helper]\ncommand = \""));
    let backups: Vec<_> = files(&home.path().join(".codex"))
        .into_iter()
        .filter(|f| f.starts_with("config.toml.lh-backup-"))
        .collect();
    assert_eq!(backups.len(), 1);
    assert_eq!(
        std::fs::read_to_string(home.path().join(".codex").join(&backups[0])).unwrap(),
        old
    );
    // a second run changes nothing
    install(home.path(), &["codex", "--write"])
        .success()
        .stdout(contains("Already configured"));
    assert_eq!(std::fs::read_to_string(&cfg).unwrap(), new);
}

#[test]
fn write_cursor_merges_with_backup() {
    let home = tempfile::tempdir().unwrap();
    let cfg = home.path().join(".cursor/mcp.json");
    std::fs::create_dir_all(cfg.parent().unwrap()).unwrap();
    let old = r#"{"mcpServers": {"other": {"command": "npx", "args": ["-y", "x"]}}, "keep": true}"#;
    std::fs::write(&cfg, old).unwrap();
    install(home.path(), &["cursor", "--write"]).success();
    let new: Value = serde_json::from_str(&std::fs::read_to_string(&cfg).unwrap()).unwrap();
    assert_eq!(new["keep"], true);
    assert_eq!(new["mcpServers"]["other"]["command"], "npx");
    let lh = &new["mcpServers"]["little-helper"];
    assert_eq!(lh["type"], "stdio");
    assert_eq!(lh["args"], json!(["mcp", "serve"]));
    assert!(lh["command"].as_str().unwrap().ends_with("lh"));
    let backups: Vec<_> = files(&home.path().join(".cursor"))
        .into_iter()
        .filter(|f| f.starts_with("mcp.json.lh-backup-"))
        .collect();
    assert_eq!(backups.len(), 1);
    // invalid JSON is never overwritten
    std::fs::write(&cfg, "{oops").unwrap();
    install(home.path(), &["cursor", "--write"])
        .failure()
        .stderr(contains("not valid JSON"));
    assert_eq!(std::fs::read_to_string(&cfg).unwrap(), "{oops");
}

#[cfg(unix)]
#[test]
fn write_claude_code_runs_claude_mcp_add() {
    use std::os::unix::fs::PermissionsExt;
    let home = tempfile::tempdir().unwrap();
    let bin = home.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    // a stand-in `claude` that records its arguments
    let fake = bin.join("claude");
    std::fs::write(
        &fake,
        format!(
            "#!/bin/sh\nprintf '%s\\n' \"$@\" > '{}'\n",
            home.path().join("args").display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::write(home.path().join(".claude.json"), "{}").unwrap();
    let mut c = Command::cargo_bin("lh").unwrap();
    c.env("HOME", home.path())
        .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
        .env_remove("LH_HOME")
        .env_remove("LH_DAEMON")
        .args(["mcp", "install", "claude-code", "--write"])
        .assert()
        .success()
        .stdout(contains("Backup of the previous file"));
    let args = std::fs::read_to_string(home.path().join("args")).unwrap();
    let args: Vec<&str> = args.lines().collect();
    assert_eq!(
        &args[..8],
        [
            "mcp",
            "add",
            "little-helper",
            "--transport",
            "stdio",
            "--scope",
            "user",
            "--"
        ]
    );
    assert_eq!(&args[9..], ["mcp", "serve"]);
}

/// MCP 2026-07-28 clients (e.g. Codex app-server 0.171) skip `initialize` and name themselves
/// in each request's `_meta`; the access log must still show the client (found live with Codex).
#[test]
fn stateless_client_named_in_request_meta() {
    use std::io::{BufRead, BufReader, Write};
    let env = Env::start("");
    env.add("Не пьёт кофе, пьёт чай", false);
    let mut child = std::process::Command::new(assert_cmd::cargo::cargo_bin("lh"))
        .args(["mcp", "serve"])
        .env("LH_HOME", env.home.path())
        .env("LH_SECRET_STORE", "memory")
        .env("LH_DAEMON", &env.url)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let request = json!({
        "jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": {
            "name": "memory_search",
            "arguments": {"query": "чай"},
            "_meta": {
                "io.modelcontextprotocol/protocolVersion": "2026-07-28",
                "io.modelcontextprotocol/clientInfo": {"name": "codex-mcp-client", "title": "Codex", "version": "0.171.0"},
                "io.modelcontextprotocol/clientCapabilities": {}
            }
        }
    });
    let mut stdin = child.stdin.take().unwrap();
    writeln!(stdin, "{request}").unwrap();
    let mut line = String::new();
    BufReader::new(child.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    assert!(line.contains("пьёт чай"), "{line}");
    drop(stdin);
    let _ = child.wait();
    let out = env.lh().args(["mcp", "log"]).assert().success();
    let stdout = String::from_utf8(out.get_output().stdout.clone()).unwrap();
    assert!(stdout.contains("codex-mcp-client"), "{stdout}");
    assert!(!stdout.contains("unknown"), "{stdout}");
}

/// Broad questions ("what do you know about me?") have no keywords in common with facts;
/// an empty query lists stored facts instead (found live with Codex: 0 results before).
#[test]
fn empty_query_lists_stored_facts_without_private() {
    let env = Env::start("");
    env.add("Пишу отчёты по ГОСТ", false);
    env.add("Отчёты для банка — пароль в сейфе", true);
    env.add("Люблю горы", false);
    let c = env.connect("codex-mcp-client").unwrap();
    for args in [json!({}), json!({"query": "  "})] {
        let r = json_of(&env.call(&c, "memory_search", args));
        let texts: Vec<&str> = r["facts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| f["text"].as_str().unwrap())
            .collect();
        assert_eq!(texts.len(), 2, "{r}");
        assert!(texts.contains(&"Пишу отчёты по ГОСТ") && texts.contains(&"Люблю горы"));
        assert!(!texts.iter().any(|t| t.contains("пароль")), "{r}");
    }
}
