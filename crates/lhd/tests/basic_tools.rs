//! add-basic-tools scenarios that need the daemon, the real OS sandbox or an HTTP server:
//! file-tools approvals, shell-tool, web-fetch, and the threads "Only known types" scenario.
//! Pure path/file behavior is unit-tested in `lhd::tools::{fs_policy, fs}`.
//!
//! Everything runs in a fake home under a temp dir; sandboxed commands get that home as `$HOME`.
//! Shell tests print `SKIPPED` and pass when this machine has no usable sandbox (e.g. a Linux CI
//! runner that blocks user namespaces).

mod common;

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use common::is_end;
use lh_platform::paths::{Os, Paths};
use lh_platform::sandbox;
use lh_proto::EventKind;
use lhd::tools::web::{WebFetch, is_public};
use lhd::tools::{Registry, ToolCtx, ToolEnv};
use serde_json::{Value, json};

const M: &str = "fake/model";

/// A fake home: `Projects/app` is the only root, `.ssh/id_ed25519` a secret.
struct Home {
    dir: tempfile::TempDir,
    home: PathBuf,
}

impl Home {
    fn new() -> Home {
        let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
        let home = std::fs::canonicalize(dir.path()).unwrap();
        std::fs::create_dir_all(home.join("Projects/app")).unwrap();
        std::fs::create_dir_all(home.join(".ssh")).unwrap();
        std::fs::write(home.join(".ssh/id_ed25519"), "PRIVATE KEY MATERIAL").unwrap();
        std::fs::create_dir_all(home.join("config")).unwrap();
        std::fs::write(
            home.join("config/settings.yaml"),
            format!(
                "tools:\n  fs:\n    roots: [\"{}\"]\n",
                home.join("Projects").display()
            ),
        )
        .unwrap();
        Home { dir, home }
    }

    fn app(&self) -> PathBuf {
        self.home.join("Projects/app")
    }

    fn env_with(&self, sandbox: Result<sandbox::Mechanism, sandbox::Unavailable>) -> Arc<ToolEnv> {
        let paths = Paths {
            data: self.home.join("data"),
            config: self.home.join("config"),
            cache: self.home.join("cache"),
            logs: self.home.join("logs"),
        };
        Arc::new(ToolEnv {
            home: self.home.clone(),
            settings: lhd::settings::Settings::load(&paths.config),
            paths,
            sandbox,
            env: vec![
                ("PATH".into(), std::env::var_os("PATH").unwrap_or_default()),
                ("HOME".into(), self.home.clone().into()),
                ("OPENROUTER_API_KEY".into(), "sk-or-should-not-leak".into()),
            ],
        })
    }

    fn env(&self) -> Arc<ToolEnv> {
        self.env_with(sandbox::probe())
    }
}

async fn run(reg: &Registry, tool: &str, args: Value) -> (String, bool) {
    let o = reg.execute(tool, args, &ToolCtx::default()).await;
    (o.content, o.is_error)
}

// --- file-tools: approvals --------------------------------------------------------------------

#[tokio::test]
async fn approval_shows_diff() {
    let home = Home::new();
    let notes = home.app().join("notes.md");
    std::fs::write(&notes, "# Notes\nold line\nend\n").unwrap();
    let env = home.env();
    let h = common::start_with(tempfile::tempdir().unwrap(), |_| Registry::standard(env)).await;
    let t = h.create().await;
    h.say(&t.id, "fix the note", Some(M)).await;
    h.calls.next().await.call_tools(&[(
        "e1",
        "fs_edit",
        json!({"path": "app/notes.md", "old_text": "old line", "new_text": "new line"}),
    )]);
    let evs = h
        .wait_event(&t.id, |k| k.type_name() == "approval_requested")
        .await;
    let details = evs
        .iter()
        .find_map(|e| match &e.kind {
            EventKind::ApprovalRequested { details, .. } => details.clone(),
            _ => None,
        })
        .expect("approval_requested carries details");
    assert!(
        details.contains(&format!("--- {}", notes.display())),
        "{details}"
    );
    assert!(details.contains("@@"), "{details}");
    assert!(details.contains("-old line\n+new line"), "{details}");
    assert_eq!(
        std::fs::read_to_string(&notes).unwrap(),
        "# Notes\nold line\nend\n",
        "nothing written before approval"
    );
    assert_eq!(h.approve(&t.id, "e1", "allow").await, 200);
    let c2 = h.calls.next().await;
    let (content, is_error) = c2.result("e1");
    assert!(!is_error, "{content}");
    assert!(content.contains("previous version kept"), "{content}");
    c2.answer(&["done"]);
    h.wait_until(&t.id, is_end).await;
    assert_eq!(
        std::fs::read_to_string(&notes).unwrap(),
        "# Notes\nnew line\nend\n"
    );
    drop(home.dir);
}

#[tokio::test]
async fn impossible_write_fails_without_asking() {
    let home = Home::new();
    let env = home.env();
    let h = common::start_with(tempfile::tempdir().unwrap(), |_| Registry::standard(env)).await;
    let t = h.create().await;
    h.say(&t.id, "write my ssh config", Some(M)).await;
    h.calls.next().await.call_tools(&[(
        "w1",
        "fs_write",
        json!({"path": home.home.join(".ssh/config").to_str().unwrap(), "content": "x"}),
    )]);
    let c2 = h.calls.next().await;
    let (content, is_error) = c2.result("w1");
    assert!(is_error);
    assert!(content.contains("protected file"), "{content}");
    c2.answer(&["cannot"]);
    let evs = h.wait_until(&t.id, is_end).await;
    assert!(
        !evs.iter()
            .any(|e| e.kind.type_name() == "approval_requested"),
        "no approval for a call that cannot run"
    );
}

// --- threads: Only known types ---------------------------------------------------------------

#[tokio::test]
async fn only_known_types() {
    const KNOWN: [&str; 13] = [
        "user_message",
        "turn_started",
        "assistant_message",
        "tool_call",
        "tool_result",
        "approval_requested",
        "approval_resolved",
        "steer_applied",
        "memory_context",
        "temporal_fix",
        "turn_finished",
        "turn_failed",
        "turn_stopped",
    ];
    let h = common::start().await;
    let t = h.create().await;
    h.say(&t.id, "what time is it, then save a note", Some(M))
        .await;
    h.calls.next().await.call_tools(&[
        ("t1", "time_now", json!({})),
        ("w1", "note_write", json!({"text": "hi"})),
    ]);
    h.wait_event(&t.id, |k| k.type_name() == "approval_requested")
        .await;
    assert_eq!(h.approve(&t.id, "w1", "allow").await, 200);
    h.calls.next().await.answer(&["saved"]);
    h.wait_until(&t.id, is_end).await;
    let raw: Value = h
        .get(&format!("/v1/threads/{}/events", t.id))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let types: Vec<&str> = raw["events"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["type"].as_str().unwrap())
        .collect();
    for want in [
        "tool_call",
        "tool_result",
        "approval_requested",
        "approval_resolved",
    ] {
        assert!(types.contains(&want), "{types:?}");
    }
    for ty in &types {
        assert!(KNOWN.contains(ty), "unknown event type {ty} in {types:?}");
    }
}

// --- shell-tool --------------------------------------------------------------------------------

/// The registry with a working sandbox, or `None` (test skipped) when there is none.
fn shell(home: &Home) -> Option<Registry> {
    match sandbox::probe() {
        Ok(_) => Some(Registry::standard(home.env())),
        Err(e) => {
            eprintln!("SKIPPED: no usable sandbox on this machine: {e}");
            None
        }
    }
}

#[tokio::test]
async fn shell_approval_shows_command_workdir_and_network() {
    let home = Home::new();
    let Some(reg) = shell(&home) else { return };
    let d = reg
        .prepare(
            "shell_run",
            &json!({"command": "cargo --version", "workdir": "app"}),
        )
        .unwrap()
        .unwrap();
    assert!(d.contains("command: cargo --version"), "{d}");
    assert!(
        d.contains(&format!("workdir: {}", home.app().display())),
        "{d}"
    );
    assert!(d.contains("network: denied"), "{d}");
    let e = reg
        .prepare("shell_run", &json!({"command": "ls", "workdir": "/etc"}))
        .unwrap_err();
    assert!(e.contains("outside the allowed roots"), "{e}");
}

#[tokio::test]
async fn write_outside_the_working_folder() {
    let home = Home::new();
    let Some(reg) = shell(&home) else { return };
    let (out, is_error) = run(
        &reg,
        "shell_run",
        json!({"command": "touch ~/outside.txt", "workdir": home.app().to_str().unwrap()}),
    )
    .await;
    assert!(!is_error, "{out}");
    assert!(!out.starts_with("exit code: 0"), "{out}");
    let low = out.to_lowercase();
    assert!(
        low.contains("operation not permitted")
            || low.contains("read-only file system")
            || low.contains("permission denied"),
        "{out}"
    );
    assert!(!home.home.join("outside.txt").exists());
    // writing inside the working folder works
    let (out, _) = run(
        &reg,
        "shell_run",
        json!({"command": "touch inside.txt && echo $OPENROUTER_API_KEY", "workdir": "app"}),
    )
    .await;
    assert!(out.starts_with("exit code: 0"), "{out}");
    assert!(!out.contains("sk-or-should-not-leak"), "{out}");
    assert!(home.app().join("inside.txt").exists());
}

#[tokio::test]
async fn network_denied_by_default() {
    let home = Home::new();
    let Some(reg) = shell(&home) else { return };
    // A local listener stands in for example.com: the test stays offline, and a connection
    // that got through would be visible.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let port = listener.local_addr().unwrap().port();
    let (out, _) = run(
        &reg,
        "shell_run",
        json!({"command": format!("curl -sS --max-time 5 http://127.0.0.1:{port}/ && echo CONNECTED"), "workdir": "app"}),
    )
    .await;
    assert!(!out.starts_with("exit code: 0"), "{out}");
    assert!(!out.contains("CONNECTED"), "{out}");
    assert!(listener.accept().is_err(), "a connection reached the host");
}

#[tokio::test]
async fn secret_not_readable() {
    let home = Home::new();
    let Some(reg) = shell(&home) else { return };
    let (out, _) = run(
        &reg,
        "shell_run",
        json!({"command": "cat ~/.ssh/id_ed25519", "workdir": "app"}),
    )
    .await;
    assert!(!out.starts_with("exit code: 0"), "{out}");
    assert!(!out.contains("PRIVATE KEY"), "{out}");
}

#[tokio::test]
async fn timeout() {
    let home = Home::new();
    let Some(reg) = shell(&home) else { return };
    let start = Instant::now();
    let (out, is_error) = run(
        &reg,
        "shell_run",
        json!({"command": "sleep 1000 & echo $! > bg.pid; sleep 1000", "workdir": "app", "timeout_s": 1}),
    )
    .await;
    assert!(!is_error, "{out}");
    assert!(out.contains("timed out: true"), "{out}");
    assert!(start.elapsed() < Duration::from_secs(10));
    if cfg!(target_os = "macos") {
        let pid = std::fs::read_to_string(home.app().join("bg.pid")).unwrap();
        let alive = std::process::Command::new("kill")
            .args(["-0", pid.trim()])
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap()
            .success();
        assert!(!alive, "background process {pid} survived");
    }
}

#[tokio::test]
async fn linux_without_bubblewrap() {
    let home = Home::new();
    let missing = sandbox::probe_with(Os::Linux, &|_| None, &|_| Ok(()));
    let reg = Registry::standard(home.env_with(missing));
    let args = json!({"command": "touch ran.txt", "workdir": "app"});
    let e = reg.prepare("shell_run", &args).unwrap_err();
    assert!(e.contains("bubblewrap"), "{e}");
    let (out, is_error) = run(&reg, "shell_run", args).await;
    assert!(is_error);
    assert!(out.contains("bubblewrap"), "{out}");
    assert!(!home.app().join("ran.txt").exists(), "no command executed");
}

// --- web-fetch --------------------------------------------------------------------------------

/// A local web server: `/page` (HTML), `/doc.pdf`, `/to-private` (302 to 192.168.1.1).
async fn web_server() -> SocketAddr {
    use axum::http::header;
    use axum::routing::get;
    let app = axum::Router::new()
        .route(
            "/page",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/html; charset=utf-8")],
                    "<html><body><h1>Release notes</h1><p>See <a href=\"https://example.com/changelog\">the changelog</a>.</p></body></html>",
                )
            }),
        )
        .route(
            "/doc.pdf",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "application/pdf")],
                    b"%PDF-1.7\n\x00\x01binary".to_vec(),
                )
            }),
        )
        .route(
            "/to-private",
            get(|| async {
                (
                    axum::http::StatusCode::FOUND,
                    [(header::LOCATION, "http://192.168.1.1/")],
                )
            }),
        );
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(l, app).await });
    addr
}

/// Loopback stands in for "public" so the test server is reachable; private ranges stay refused.
fn test_fetch() -> WebFetch {
    WebFetch::with_address_check(Arc::new(|ip| ip.is_loopback() || is_public(ip)))
}

#[tokio::test]
async fn html_page() {
    let addr = web_server().await;
    let url = format!("http://{addr}/page");
    let out = test_fetch().fetch(&url).await.unwrap();
    assert!(
        out.starts_with(&format!("URL: {url}\nStatus: 200\n")),
        "{out}"
    );
    assert!(out.contains("Release notes"), "{out}");
    assert!(out.contains("https://example.com/changelog"), "{out}");
    assert!(!out.contains("<h1>"), "{out}");
}

#[tokio::test]
async fn binary_content() {
    let addr = web_server().await;
    let out = test_fetch()
        .fetch(&format!("http://{addr}/doc.pdf"))
        .await
        .unwrap();
    assert!(out.contains("application/pdf"), "{out}");
    assert!(out.contains("17 bytes"), "{out}");
    assert!(!out.contains("%PDF"), "{out}");
}

#[tokio::test]
async fn daemon_not_reachable() {
    let reg = Registry::empty().with(Arc::new(WebFetch::new()));
    let (out, is_error) = run(
        &reg,
        "web_fetch",
        json!({"url": "http://127.0.0.1:38470/v1/threads"}),
    )
    .await;
    assert!(is_error);
    assert!(out.contains("address not allowed"), "{out}");
    // No request is sent: a listener on loopback sees no connection.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let port = listener.local_addr().unwrap().port();
    let e = WebFetch::new()
        .fetch(&format!("http://localhost:{port}/"))
        .await
        .unwrap_err();
    assert!(e.contains("address not allowed"), "{e}");
    assert!(listener.accept().is_err(), "a request reached the listener");
}

#[tokio::test]
async fn redirect_to_private_network() {
    let addr = web_server().await;
    let start = Instant::now();
    let e = test_fetch()
        .fetch(&format!("http://{addr}/to-private"))
        .await
        .unwrap_err();
    assert!(e.contains("not followed"), "{e}");
    assert!(e.contains("192.168.1.1"), "{e}");
    assert!(
        start.elapsed() < Duration::from_secs(5),
        "no connection attempt"
    );
}
