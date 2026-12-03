//! MCP client (spec: mcp-client; change add-mcp-client): a mock stdio server (Python, MCP
//! 2025-06-18 with `initialize`) and a mock streamable HTTP server (rmcp, newest protocol) as the
//! agent's tools, with risk classes, approvals, secrets and project scope.

use crate::common;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use common::{Harness, is_end};
use lh_proto::EventKind;
use lh_proto::mcp::{McpServerInfo, McpServerList, McpToolList};
use lh_proto::workspaces::CreatedWorkspace;
use rmcp::handler::server::ServerHandler;
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, Implementation,
    ListToolsResult, PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool,
    ToolAnnotations,
};
use rmcp::service::RequestContext;
use rmcp::{ErrorData, RoleServer};
use serde_json::{Value, json};

const M: &str = "fake/m";

async fn start() -> Harness {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let home = std::fs::canonicalize(dir.path()).unwrap();
    std::fs::create_dir_all(home.join("config")).unwrap();
    std::fs::write(
        home.join("config/settings.yaml"),
        format!(
            "memory:\n  engine: sqlite\n  extract: false\ndefault_model: fake/m\nprojects:\n  root: \"{}\"\n",
            home.join("Projects").display()
        ),
    )
    .unwrap();
    let (model, calls) = common::fake_model();
    common::start_opts(dir, common::test_tools, model, calls, |o| o).await
}

fn mock_script() -> String {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/mcp_mock/stdio_server.py")
        .display()
        .to_string()
}

fn python() -> &'static str {
    if cfg!(windows) { "python" } else { "python3" }
}

async fn ok<T: serde::de::DeserializeOwned>(r: reqwest::Response) -> T {
    let s = r.status();
    let t = r.text().await.unwrap();
    assert!(s.is_success(), "{s}: {t}");
    serde_json::from_str(&t).unwrap_or_else(|e| panic!("{e}: {t}"))
}

async fn code(r: reqwest::Response) -> (u16, String) {
    let s = r.status().as_u16();
    let t = r.text().await.unwrap();
    let e: lh_proto::ApiError = serde_json::from_str(&t).unwrap_or_else(|e| panic!("{e}: {t}"));
    (s, e.error.code)
}

async fn add(h: &Harness, body: Value) -> reqwest::Response {
    h.post("/v1/mcp/servers").json(&body).send().await.unwrap()
}

async fn put_secret(h: &Harness, account: &str, value: &str) {
    let r = h
        .http
        .put(h.url(&format!("/v1/secrets/{account}")))
        .bearer_auth(&h.token)
        .json(&json!({"value": value}))
        .send()
        .await
        .unwrap();
    assert!(r.status().is_success(), "{}", r.text().await.unwrap());
}

fn stdio_config(notes: &Path) -> Value {
    json!({
        "transport": "stdio",
        "command": python(),
        "args": [mock_script()],
        "env": {"NOTES": notes.display().to_string(), "SECRET_TOKEN": "${secret:mock-token}"},
        "tools": {"fail": "write"}
    })
}

fn approval_for(call: &'static str) -> impl Fn(&EventKind) -> bool {
    move |k| matches!(k, EventKind::ApprovalRequested { call_id, .. } if call_id == call)
}

/// Scenario: Tools of a stdio server reach the model with risk classes.
#[tokio::test]
async fn stdio_server_tools_reach_the_model_with_risk_classes() {
    let h = start().await;
    let notes = h.home.path().join("notes.txt");
    put_secret(&h, "mock-token", "s3cret").await;
    let r = add(&h, json!({"name": "mock", "config": stdio_config(&notes)})).await;
    assert_eq!(r.status().as_u16(), 201);
    let info: McpServerInfo = ok(r).await;
    assert_eq!(info.state, "connected", "{info:?}");
    assert_eq!(info.protocol.as_deref(), Some("2025-06-18"));
    assert_eq!(info.server.as_deref(), Some("mock-stdio 1.0"));
    assert_eq!(info.tools, 5);
    // the file keeps the placeholder, never the value
    let file = std::fs::read_to_string(h.config().join("mcp.yaml")).unwrap();
    assert!(
        file.contains("${secret:mock-token}") && !file.contains("s3cret"),
        "{file}"
    );

    let tl: McpToolList = ok(h.get("/v1/mcp/servers/mock/tools").send().await.unwrap()).await;
    let risk = |n: &str| {
        let t = tl.tools.iter().find(|t| t.name == n).unwrap();
        (format!("{:?}", t.risk).to_lowercase(), t.risk_from.clone())
    };
    assert_eq!(risk("echo"), ("read".into(), "read_only_hint".into()));
    assert_eq!(risk("write_note"), ("external".into(), "default".into()));
    assert_eq!(risk("fail"), ("write".into(), "rule".into()));
    assert_eq!(tl.tools[0].exposed, "mcp__mock__echo");

    let t = h.create().await;
    h.say(&t.id, "проверь mcp", Some(M)).await;
    let c = h.calls.next().await;
    let names: Vec<_> = c.req.tools.iter().map(|t| t.name.as_str()).collect();
    assert!(
        names.contains(&"mcp__mock__echo") && names.contains(&"mcp__mock__write_note"),
        "{names:?}"
    );
    c.call_tools(&[
        ("c1", "mcp__mock__echo", json!({"text": "привет"})),
        ("c2", "mcp__mock__env_check", json!({})),
        ("c3", "mcp__mock__echo", json!({})),
    ]);
    // env_check is external: asks
    h.wait_event(&t.id, approval_for("c2")).await;
    assert_eq!(h.approve(&t.id, "c2", "allow").await, 200);
    let c = h.calls.next().await;
    let (r1, e1) = c.result("c1");
    assert!(
        !e1 && r1.contains("echo: привет") && r1.contains("<<<DATA"),
        "{r1}"
    );
    let (r2, _) = c.result("c2");
    assert!(r2.contains("token=s3cret"), "{r2}");
    if std::env::var_os("CARGO_MANIFEST_DIR").is_some() {
        assert!(r2.contains("leaked=-"), "daemon env leaked: {r2}");
    }
    let (r3, e3) = c.result("c3");
    assert!(e3 && r3.contains("invalid arguments"), "{r3}");
    c.call_tools(&[("w1", "mcp__mock__write_note", json!({"text": "note one"}))]);
    h.wait_event(&t.id, approval_for("w1")).await;
    assert_eq!(h.approve(&t.id, "w1", "allow").await, 200);
    let c = h.calls.next().await;
    let (rw, ew) = c.result("w1");
    assert!(!ew && rw.contains("saved"), "{rw}");
    c.call_tools(&[("f1", "mcp__mock__fail", json!({}))]);
    h.wait_event(&t.id, approval_for("f1")).await;
    assert_eq!(h.approve(&t.id, "f1", "allow").await, 200);
    let c = h.calls.next().await;
    let (rf, ef) = c.result("f1");
    assert!(ef && rf.contains("it broke"), "{rf}");
    c.answer(&["готово"]);
    h.wait_until(&t.id, is_end).await;
    assert_eq!(std::fs::read_to_string(&notes).unwrap(), "note one\n");

    // permissions list the MCP tools
    let p: Value = ok(h.get("/v1/permissions").send().await.unwrap()).await;
    assert!(p.to_string().contains("mcp__mock__write_note"), "{p}");

    // remove: tools disappear
    let r = h
        .http
        .delete(h.url("/v1/mcp/servers/mock"))
        .bearer_auth(&h.token)
        .send()
        .await
        .unwrap();
    assert!(r.status().is_success());
    let l: McpServerList = ok(h.get("/v1/mcp/servers").send().await.unwrap()).await;
    assert!(l.servers.is_empty());
    let t2 = h.create().await;
    h.say(&t2.id, "ещё", Some(M)).await;
    let c = h.calls.next().await;
    assert!(!c.req.tools.iter().any(|t| t.name.starts_with("mcp__")));
    c.answer(&["ok"]);
    h.wait_until(&t2.id, is_end).await;
}

/// Scenario: Server errors are reported, not fatal.
#[tokio::test]
async fn unavailable_servers_and_bad_configs_are_reported() {
    let h = start().await;
    // missing secret: the entry is saved, the state says what is missing
    let notes = h.home.path().join("n.txt");
    let info: McpServerInfo =
        ok(add(&h, json!({"name": "mock", "config": stdio_config(&notes)})).await).await;
    assert_eq!(info.state, "error");
    assert_eq!(info.missing_secrets, vec!["mock-token"]);
    assert!(info.error.unwrap().contains("lh secret set mock-token"));
    // a program that does not exist
    let info: McpServerInfo = ok(add(
        &h,
        json!({"name": "ghost", "config": {"transport": "stdio", "command": "/no/such/mcp-server"}}),
    )
    .await)
    .await;
    assert_eq!(info.state, "error");
    assert!(info.error.unwrap().contains("cannot start"));
    assert_eq!(
        code(h.get("/v1/mcp/servers/ghost/tools").send().await.unwrap()).await,
        (502, "mcp_unavailable".into())
    );
    // a model call still works without the broken servers
    let t = h.create().await;
    h.say(&t.id, "привет", Some(M)).await;
    let c = h.calls.next().await;
    assert!(!c.req.tools.iter().any(|t| t.name.starts_with("mcp__")));
    c.answer(&["ok"]);
    h.wait_until(&t.id, is_end).await;
    // invalid configs and duplicates
    assert_eq!(
        code(
            add(
                &h,
                json!({"name": "Bad Name", "config": {"transport": "stdio", "command": "x"}})
            )
            .await
        )
        .await,
        (400, "invalid_request".into())
    );
    assert_eq!(
        code(add(&h, json!({"name": "web", "config": {"transport": "http", "url": "http://example.com/mcp"}})).await).await,
        (400, "invalid_request".into())
    );
    assert_eq!(
        code(
            add(
                &h,
                json!({"name": "ghost", "config": {"transport": "stdio", "command": "x"}})
            )
            .await
        )
        .await,
        (409, "conflict".into())
    );
    assert_eq!(
        code(
            h.http
                .delete(h.url("/v1/mcp/servers/nope"))
                .bearer_auth(&h.token)
                .send()
                .await
                .unwrap()
        )
        .await,
        (404, "not_found".into())
    );
    // disabled servers are listed but not connected
    let info: McpServerInfo = ok(add(
        &h,
        json!({"name": "ghost", "replace": true, "config": {"transport": "stdio", "command": "/no/such", "enabled": false}}),
    )
    .await)
    .await;
    assert_eq!(info.state, "disabled");
}

/// Scenario: A project server is offered only in its project.
#[tokio::test]
async fn project_server_only_in_its_project() {
    let h = start().await;
    let r = h
        .post("/v1/workspaces")
        .json(&json!({"name": "Код", "template": "general"}))
        .send()
        .await
        .unwrap();
    let w: CreatedWorkspace = ok(r).await;
    let notes = h.home.path().join("p.txt");
    put_secret(&h, "mock-token", "x").await;
    let info: McpServerInfo = ok(add(
        &h,
        json!({"name": "proj", "workspace": w.workspace.id, "config": stdio_config(&notes)}),
    )
    .await)
    .await;
    assert_eq!(
        (info.scope.as_str(), info.state.as_str()),
        ("project", "connected")
    );
    assert!(
        PathBuf::from(&w.workspace.path)
            .join(".lh/mcp.yaml")
            .is_file()
    );
    let l: McpServerList = ok(h.get("/v1/mcp/servers").send().await.unwrap()).await;
    assert!(l.servers.is_empty());
    let l: McpServerList = ok(h
        .get(&format!("/v1/mcp/servers?workspace={}", w.workspace.id))
        .send()
        .await
        .unwrap())
    .await;
    assert_eq!(l.servers.len(), 1);

    // a thread without the project does not see it, and cannot call it
    let t = h.create().await;
    h.say(&t.id, "a", Some(M)).await;
    let c = h.calls.next().await;
    assert!(!c.req.tools.iter().any(|t| t.name.starts_with("mcp__proj")));
    c.call_tools(&[("x1", "mcp__proj__echo", json!({"text": "hi"}))]);
    let c = h.calls.next().await;
    let (rx, ex) = c.result("x1");
    assert!(ex && rx.contains("no MCP server `proj`"), "{rx}");
    c.answer(&["ok"]);
    h.wait_until(&t.id, is_end).await;

    // a linked thread sees and calls it
    let t = h.create().await;
    let _: lh_proto::Thread = ok(h
        .http
        .patch(h.url(&format!("/v1/threads/{}", t.id)))
        .bearer_auth(&h.token)
        .json(&json!({"workspace_id": w.workspace.id}))
        .send()
        .await
        .unwrap())
    .await;
    h.say(&t.id, "b", Some(M)).await;
    let c = h.calls.next().await;
    assert!(c.req.tools.iter().any(|t| t.name == "mcp__proj__echo"));
    c.call_tools(&[("y1", "mcp__proj__echo", json!({"text": "hi"}))]);
    let c = h.calls.next().await;
    assert!(c.result("y1").0.contains("echo: hi"));
    c.answer(&["ok"]);
    h.wait_until(&t.id, is_end).await;
}

// ---- streamable HTTP mock (rmcp server, newest protocol)

#[derive(Clone, Default)]
struct HttpMock {
    auth: Arc<Mutex<Vec<String>>>,
}

impl ServerHandler for HttpMock {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("mock-http", "2.0"))
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        let schema = |v: Value| match v {
            Value::Object(m) => Arc::new(m),
            _ => unreachable!(),
        };
        let mut search = Tool::new(
            "search_issues",
            "Search issues.",
            schema(json!({"type": "object", "properties": {"q": {"type": "string"}}})),
        );
        search.annotations = Some(ToolAnnotations::new().read_only(true));
        let create = Tool::new(
            "create_issue",
            "Create an issue.",
            schema(json!({"type": "object", "properties": {"title": {"type": "string"}}})),
        );
        let drop = Tool::new("delete_repo", "Delete.", schema(json!({"type": "object"})));
        Ok(ListToolsResult::with_all_items(vec![search, create, drop]))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        if let Some(parts) = context.extensions.get::<axum::http::request::Parts>()
            && let Some(a) = parts.headers.get("authorization")
        {
            self.auth
                .lock()
                .unwrap()
                .push(a.to_str().unwrap_or("").to_string());
        }
        let args = request.arguments.unwrap_or_default();
        let text = match request.name.as_ref() {
            "search_issues" => format!(
                "found: {}",
                args.get("q").and_then(Value::as_str).unwrap_or("")
            ),
            "create_issue" => "created #7".into(),
            _ => "deleted".into(),
        };
        Ok(CallToolResult::success(vec![ContentBlock::text(text)]).into())
    }
}

async fn http_mock() -> (String, HttpMock) {
    use rmcp::transport::streamable_http_server::StreamableHttpService;
    use rmcp::transport::streamable_http_server::session::local::LocalSessionManager;
    let mock = HttpMock::default();
    let m = mock.clone();
    let service = StreamableHttpService::new(
        move || Ok(m.clone()),
        Arc::new(LocalSessionManager::default()),
        Default::default(),
    );
    let app = axum::Router::new().nest_service("/mcp", service);
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(l, app).await });
    (format!("http://127.0.0.1:{}/mcp", addr.port()), mock)
}

/// Scenario: Streamable HTTP server with a bearer secret.
#[tokio::test]
async fn http_server_with_a_bearer_secret() {
    let h = start().await;
    let (url, mock) = http_mock().await;
    put_secret(&h, "gh-mcp", "tok-123").await;
    let info: McpServerInfo = ok(add(
        &h,
        json!({"name": "gh", "config": {
            "transport": "http",
            "url": url,
            "headers": {"Authorization": "Bearer ${secret:gh-mcp}"},
            "tools": {"delete_*": "off", "create_issue": "write"}
        }}),
    )
    .await)
    .await;
    assert_eq!(info.state, "connected", "{info:?}");
    assert_eq!(info.server.as_deref(), Some("mock-http 2.0"));
    assert_eq!(info.tools, 2, "delete_repo is hidden");
    assert!(!serde_json::to_string(&info).unwrap().contains("tok-123"));

    let t = h.create().await;
    h.say(&t.id, "найди задачи", Some(M)).await;
    let c = h.calls.next().await;
    let names: Vec<_> = c.req.tools.iter().map(|t| t.name.clone()).collect();
    assert!(names.contains(&"mcp__gh__search_issues".to_string()));
    assert!(
        !names.iter().any(|n| n.contains("delete_repo")),
        "{names:?}"
    );
    c.call_tools(&[
        ("s1", "mcp__gh__search_issues", json!({"q": "bug"})),
        ("d1", "mcp__gh__delete_repo", json!({})),
    ]);
    let c = h.calls.next().await;
    assert!(c.result("s1").0.contains("found: bug"));
    let (rd, ed) = c.result("d1");
    assert!(ed && rd.contains("unknown tool"), "{rd}");
    // create_issue is `write`: asks once, allow_thread covers the next call
    c.call_tools(&[("n1", "mcp__gh__create_issue", json!({"title": "x"}))]);
    h.wait_event(&t.id, approval_for("n1")).await;
    assert_eq!(h.approve(&t.id, "n1", "allow_thread").await, 200);
    let c = h.calls.next().await;
    assert!(c.result("n1").0.contains("created #7"));
    c.answer(&["ok"]);
    h.wait_until(&t.id, is_end).await;
    let seen = mock.auth.lock().unwrap().clone();
    assert!(
        !seen.is_empty() && seen.iter().all(|a| a == "Bearer tok-123"),
        "{seen:?}"
    );
}
