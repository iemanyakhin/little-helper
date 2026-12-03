//! add-basic-tools scenarios that need the daemon, the real OS sandbox or an HTTP server:
//! file-tools approvals, shell-tool, web-fetch, and the threads "Only known types" scenario.
//! Pure path/file behavior is unit-tested in `lhd::tools::{fs_policy, fs}`.
//!
//! Everything runs in a fake home under a temp dir; sandboxed commands get that home as `$HOME`.
//! Shell tests print `SKIPPED` and pass when this machine has no usable sandbox (e.g. a Linux CI
//! runner that blocks user namespaces).

use crate::common;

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
            // CI sets LH_REQUIRE_SANDBOX=1 so that the sandbox scenarios really run there.
            if std::env::var("LH_REQUIRE_SANDBOX").is_ok_and(|v| v == "1") {
                panic!("LH_REQUIRE_SANDBOX=1 but no usable sandbox on this machine: {e}");
            }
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

// --- shell-tool: shell_read --------------------------------------------------------------------

fn reason_of(evs: &[lh_proto::ThreadEvent], call: &str) -> Option<String> {
    evs.iter().find_map(|e| match &e.kind {
        EventKind::ApprovalRequested {
            call_id, reason, ..
        } if call_id == call => reason.clone(),
        _ => None,
    })
}

fn asked(evs: &[lh_proto::ThreadEvent], call: &str) -> bool {
    evs.iter()
        .any(|e| matches!(&e.kind, EventKind::ApprovalRequested { call_id, .. } if call_id == call))
}

#[tokio::test]
async fn shell_read_is_a_read_tool_with_untrusted_output() {
    let home = Home::new();
    let reg = Registry::standard(home.env());
    let t = reg.get("shell_read").expect("shell_read registered");
    assert_eq!(t.risk(), lh_proto::Risk::Read);
    assert!(t.untrusted_output());
    assert!(
        t.description().contains("shell_run"),
        "steers changes to shell_run"
    );
    assert!(
        reg.get("shell_run")
            .unwrap()
            .description()
            .contains("shell_read"),
        "steers inspection to shell_read"
    );
}

#[tokio::test]
async fn shell_read_denies_writes_network_and_secrets() {
    let home = Home::new();
    let Some(reg) = shell(&home) else { return };
    std::fs::write(home.app().join("budget.csv"), "flight,420\nhotel,380\n").unwrap();
    std::fs::write(home.app().join(".env"), "API_KEY=ENV_SECRET").unwrap();
    std::fs::write(home.home.join("diary.txt"), "OUTSIDE ROOTS").unwrap();
    let (out, is_error) = run(
        &reg,
        "shell_read",
        json!({"command": "cat budget.csv; echo x > \"$TMPDIR/t\" && echo TMP_OK", "workdir": "app"}),
    )
    .await;
    assert!(!is_error, "{out}");
    assert!(out.contains("hotel,380"), "{out}");
    assert!(out.contains("TMP_OK"), "temp dir is writable: {out}");
    for (cmd, leak) in [
        ("cat .env", "ENV_SECRET"),
        ("cat ~/.ssh/id_ed25519", "PRIVATE KEY"),
        ("cat ~/diary.txt", "OUTSIDE ROOTS"),
    ] {
        let (out, _) = run(
            &reg,
            "shell_read",
            json!({"command": cmd, "workdir": "app"}),
        )
        .await;
        assert!(!out.contains(leak), "{cmd}: {out}");
        assert!(!out.starts_with("exit code: 0"), "{cmd}: {out}");
    }
    let (out, _) = run(
        &reg,
        "shell_read",
        json!({"command": "touch inside.txt; touch ~/outside.txt; rm budget.csv", "workdir": "app"}),
    )
    .await;
    assert!(!out.starts_with("exit code: 0"), "{out}");
    assert!(
        !home.app().join("inside.txt").exists(),
        "working folder is read-only"
    );
    assert!(!home.home.join("outside.txt").exists());
    assert!(home.app().join("budget.csv").exists());
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let port = listener.local_addr().unwrap().port();
    let (out, _) = run(
        &reg,
        "shell_read",
        json!({"command": format!("curl -sS --max-time 5 http://127.0.0.1:{port}/ && echo CONNECTED"), "workdir": "app"}),
    )
    .await;
    assert!(!out.contains("CONNECTED"), "{out}");
    assert!(listener.accept().is_err(), "a connection reached the host");
}

/// shell-tool "Skill scripts run from the installed skills folder": a script of an installed
/// skill (inside the denied data folder) runs through shell_read and shell_run by its absolute
/// path; other data files stay unreadable and the skill cannot be changed.
#[tokio::test]
async fn skill_scripts_run_from_installed_skills() {
    let home = Home::new();
    let Some(reg) = shell(&home) else { return };
    let skills = home.home.join("data/skills/hello/scripts");
    std::fs::create_dir_all(&skills).unwrap();
    std::fs::write(home.home.join("data/vault.json"), "VAULT SECRET").unwrap();
    let script = skills.join("hello.sh");
    std::fs::write(&script, "#!/bin/sh\necho HELLO FROM SKILL\n").unwrap();
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    for tool in ["shell_read", "shell_run"] {
        let cmd = format!(
            "'{s}'; sh '{s}'; cat '{d}/vault.json'; echo x >> '{s}'",
            s = script.display(),
            d = home.home.join("data").display()
        );
        let (out, is_error) = run(&reg, tool, json!({"command": cmd, "workdir": "app"})).await;
        assert!(!is_error, "{tool}: {out}");
        assert_eq!(out.matches("HELLO FROM SKILL").count(), 2, "{tool}: {out}");
        assert!(!out.contains("VAULT SECRET"), "{tool}: {out}");
    }
    assert_eq!(
        std::fs::read_to_string(&script).unwrap(),
        "#!/bin/sh\necho HELLO FROM SKILL\n"
    );
}

#[tokio::test]
async fn shell_read_needs_no_approval_after_untrusted_result_but_shell_run_asks() {
    let home = Home::new();
    let Some(_) = shell(&home) else { return };
    std::fs::write(home.app().join("trip.txt"), "total 800\n").unwrap();
    let env = home.env();
    let h = common::start_with(tempfile::tempdir().unwrap(), |_| Registry::standard(env)).await;
    let t = h.create().await;
    h.say(&t.id, "what is the trip budget", Some(M)).await;
    // a granted shell_run first, then untrusted file content, then both shell tools again
    h.calls.next().await.call_tools(&[(
        "r1",
        "shell_run",
        json!({"command": "echo start", "workdir": "app"}),
    )]);
    h.wait_event(&t.id, |k| k.type_name() == "approval_requested")
        .await;
    assert_eq!(h.approve(&t.id, "r1", "allow_thread").await, 200);
    h.calls.next().await.call_tools(&[
        (
            "s1",
            "shell_read",
            json!({"command": "cat trip.txt", "workdir": "app"}),
        ),
        (
            "s2",
            "shell_read",
            json!({"command": "wc -l trip.txt", "workdir": "app"}),
        ),
    ]);
    let c3 = h.calls.next().await;
    let (content, is_error) = c3.result("s1");
    assert!(!is_error && content.contains("total 800"), "{content}");
    assert!(
        content.contains("<<<DATA source=tool:shell_read>>>"),
        "{content}"
    );
    c3.call_tools(&[
        (
            "s3",
            "shell_read",
            json!({"command": "ls", "workdir": "app"}),
        ),
        (
            "r2",
            "shell_run",
            json!({"command": "echo again", "workdir": "app"}),
        ),
    ]);
    let evs = h
        .wait_event(
            &t.id,
            |k| matches!(k, EventKind::ApprovalRequested { call_id, .. } if call_id == "r2"),
        )
        .await;
    for s in ["s1", "s2", "s3"] {
        assert!(!asked(&evs, s), "{s} asked for approval");
    }
    let reason = reason_of(&evs, "r2").expect("the card says why it asks again");
    assert!(
        reason.contains("подсказок в документах") || reason.contains("instructions hidden"),
        "{reason}"
    );
    assert!(reason_of(&evs, "r1").is_none(), "first ask needs no reason");
    assert_eq!(h.approve(&t.id, "r2", "deny").await, 200);
    h.calls.next().await.answer(&["800"]);
    h.wait_until(&t.id, is_end).await;
}

#[tokio::test]
async fn project_policy_shell_read_ask() {
    let home = Home::new();
    let Some(_) = shell(&home) else { return };
    let mut m = lh_projects::manifest::Manifest::new("p1", "Поездка", None, "2026-12-02T10:00:00Z");
    m.policy.shell_read = "ask".into();
    m.write(&home.app()).unwrap();
    std::fs::create_dir_all(home.app().join("docs")).unwrap();
    let env = home.env();
    let h = common::start_with(tempfile::tempdir().unwrap(), |_| Registry::standard(env)).await;
    let t = h.create().await;
    h.say(&t.id, "list the docs", Some(M)).await;
    h.calls.next().await.call_tools(&[(
        "s1",
        "shell_read",
        json!({"command": "ls", "workdir": "app/docs"}),
    )]);
    let evs = h
        .wait_event(&t.id, |k| k.type_name() == "approval_requested")
        .await;
    let reason = reason_of(&evs, "s1").expect("policy reason");
    assert!(reason.contains("policy.shell_read: ask"), "{reason}");
    let details = evs
        .iter()
        .find_map(|e| match &e.kind {
            EventKind::ApprovalRequested { details, .. } => details.clone(),
            _ => None,
        })
        .unwrap();
    assert!(details.contains("command: ls"), "{details}");
    assert!(details.contains("(read-only)"), "{details}");
    assert_eq!(h.approve(&t.id, "s1", "allow").await, 200);
    let c2 = h.calls.next().await;
    assert!(!c2.result("s1").1, "{}", c2.result("s1").0);
    c2.answer(&["ok"]);
    h.wait_until(&t.id, is_end).await;
}

#[tokio::test]
async fn project_policy_turns_shell_run_network_off() {
    let home = Home::new();
    let Some(_) = shell(&home) else { return };
    std::fs::write(
        home.home.join("config/settings.yaml"),
        format!(
            "tools:\n  fs:\n    roots: [\"{}\"]\n  shell:\n    network: true\n",
            home.home.join("Projects").display()
        ),
    )
    .unwrap();
    let reg = Registry::standard(home.env());
    let args = json!({"command": "curl https://example.com", "workdir": "app"});
    let d = reg.prepare("shell_run", &args).unwrap().unwrap();
    assert!(d.contains("network: allowed"), "{d}");
    let mut m = lh_projects::manifest::Manifest::new("p1", "x", None, "2026-12-02T10:00:00Z");
    m.policy.shell_run_network = Some(false);
    m.write(&home.app()).unwrap();
    let d = reg.prepare("shell_run", &args).unwrap().unwrap();
    assert!(d.contains("network: denied"), "{d}");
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

// --- tool-display-names ------------------------------------------------------------------------

/// tool-display-names "Every registered tool has a display name": the production registry
/// (standard tools plus every tool the daemon adds) has a catalog entry for each tool.
#[tokio::test]
async fn every_registered_tool_has_a_display_name() {
    let home = Home::new();
    let env = home.env();
    let h = common::start_with(tempfile::tempdir().unwrap(), |_| Registry::standard(env)).await;
    let view: lh_proto::PermissionsView = h
        .get("/v1/permissions")
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let names: Vec<&str> = view.tools.iter().map(|t| t.name.as_str()).collect();
    for must in [
        "fs_write",
        "shell_run",
        "web_fetch",
        "reminder_add",
        "goal_checkin",
    ] {
        assert!(names.contains(&must), "{must} not registered: {names:?}");
    }
    let missing: Vec<&str> = names
        .iter()
        .copied()
        .filter(|n| lh_core::tool_names::get(n).is_none())
        .collect();
    assert!(
        missing.is_empty(),
        "tools without a display name in lh_core::tool_names::TOOLS: {missing:?}"
    );
    drop(home.dir);
}
