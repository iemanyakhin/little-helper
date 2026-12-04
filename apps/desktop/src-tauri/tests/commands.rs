//! desktop-app scenarios on the Rust side: the app commands ([`lh_desktop::core::Core`])
//! against an in-process `lhd` with a scripted offline model and temp dirs (design §9).

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use lh_client::StreamItem;
use lh_client::service::Ctx;
use lh_desktop::core::{Core, FactUpdate, ServiceFactory};
use lh_platform::autostart::{ServiceManager, State};
use lh_platform::paths::{self, Os, Paths};
use lh_proto::{AcceptRequest, Decision, EventKind, ThreadEvent};
use lhd::testing::TestDaemon;

fn lh_paths(home: &Path) -> Paths {
    let (data, config) = lhd::testing::dirs(home);
    Paths {
        data,
        config,
        cache: home.join("cache"),
        logs: home.join("logs"),
    }
}

/// Every binary looks dev-signed (the fake `lhd` here is a shell script).
fn dev_signed(_: Os, p: &Path) -> lh_platform::signing::BinaryInfo {
    lh_platform::signing::BinaryInfo {
        version: Some("lhd test".into()),
        signature: Some(Ok(lh_platform::signing::Signature::Certificate {
            identifier: "dev.littlehelper.lhd".into(),
        })),
        code_hash: lh_platform::signing::content_hash(p).ok(),
    }
}

/// A service manager whose "service" is an in-process daemon on `addr` over `home`.
struct FakeService {
    home: PathBuf,
    addr: SocketAddr,
    rt: tokio::runtime::Handle,
    running: Arc<Mutex<Option<TestDaemon>>>,
    loaded: Arc<Mutex<Vec<PathBuf>>>,
}

impl ServiceManager for FakeService {
    fn os(&self) -> Os {
        Os::current()
    }
    fn load(&self, path: &Path) -> lh_core::Result<()> {
        self.loaded.lock().unwrap().push(path.to_path_buf());
        let d = self
            .rt
            .block_on(lhd::testing::spawn(&self.home, self.addr))
            .expect("daemon starts");
        *self.running.lock().unwrap() = Some(d);
        Ok(())
    }
    fn unload(&self) -> lh_core::Result<()> {
        self.running.lock().unwrap().take();
        Ok(())
    }
    fn restart(&self) -> lh_core::Result<()> {
        Ok(())
    }
    fn state(&self) -> lh_core::Result<State> {
        Ok(if self.running.lock().unwrap().is_some() {
            State::Running { pid: None }
        } else {
            State::NotLoaded
        })
    }
}

struct Env {
    home: tempfile::TempDir,
    addr: SocketAddr,
    running: Arc<Mutex<Option<TestDaemon>>>,
    loaded: Arc<Mutex<Vec<PathBuf>>>,
    core: Core,
}

impl Env {
    /// No daemon yet; "installing the service" starts one on a free port.
    async fn new() -> Env {
        let home = tempfile::tempdir().unwrap();
        let addr = {
            let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            l.local_addr().unwrap()
        };
        let running: Arc<Mutex<Option<TestDaemon>>> = Default::default();
        let loaded: Arc<Mutex<Vec<PathBuf>>> = Default::default();
        let bin = home.path().join("app");
        std::fs::create_dir_all(&bin).unwrap();
        let lhd = bin.join("lhd");
        std::fs::write(&lhd, "#!/bin/sh\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&lhd, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let factory: ServiceFactory = {
            let (h, running, loaded) = (home.path().to_path_buf(), running.clone(), loaded.clone());
            let rt = tokio::runtime::Handle::current();
            Arc::new(move || {
                let penv = paths::Env {
                    home: h.join("home"),
                    ..Default::default()
                };
                Ctx {
                    dir: paths::service_dir(Os::current(), &penv),
                    paths: lh_paths(&h),
                    home: h.join("home"),
                    lh_home: Some(h.clone()),
                    manager: Box::new(FakeService {
                        home: h.clone(),
                        addr,
                        rt: rt.clone(),
                        running: running.clone(),
                        loaded: loaded.clone(),
                    }),
                    probe: dev_signed,
                }
            })
        };
        let core = Core::new(
            &format!("http://{addr}"),
            &lh_paths(home.path()),
            None,
            factory,
            vec![home.path().join("missing/lhd"), lhd],
        );
        Env {
            home,
            addr,
            running,
            loaded,
            core,
        }
    }

    /// A daemon already running before the app starts.
    async fn running() -> Env {
        let e = Env::new().await;
        let d = lhd::testing::spawn(e.home.path(), e.addr).await.unwrap();
        *e.running.lock().unwrap() = Some(d);
        e
    }

    fn token(&self) -> String {
        self.running.lock().unwrap().as_ref().unwrap().token.clone()
    }

    fn notes(&self) -> Vec<String> {
        self.running
            .lock()
            .unwrap()
            .as_ref()
            .unwrap()
            .notes
            .lock()
            .unwrap()
            .clone()
    }
}

/// Collects what `follow` hands to the webview channel, as the JSON the channel would carry.
#[derive(Clone, Default)]
struct Sink(Arc<Mutex<Vec<String>>>);

impl Sink {
    async fn attach(&self, core: &Core, key: &str, thread: &str, after: u64) {
        let s = self.0.clone();
        core.follow(key, thread, after, move |item: StreamItem| {
            s.lock()
                .unwrap()
                .push(serde_json::to_string(&item).unwrap());
            true
        })
        .await
        .unwrap();
    }

    fn items(&self) -> Vec<StreamItem> {
        self.0
            .lock()
            .unwrap()
            .iter()
            .map(|j| serde_json::from_str(j).unwrap())
            .collect()
    }

    fn events(&self) -> Vec<ThreadEvent> {
        self.items()
            .into_iter()
            .filter_map(|i| match i {
                StreamItem::Event(e) => Some(e),
                _ => None,
            })
            .collect()
    }

    async fn wait(&self, pred: impl Fn(&EventKind) -> bool) -> Vec<ThreadEvent> {
        for _ in 0..250 {
            let evs = self.events();
            if evs.iter().any(|e| pred(&e.kind)) {
                return evs;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("no matching event; got {:#?}", self.items());
    }
}

fn is_end(k: &EventKind) -> bool {
    matches!(
        k,
        EventKind::TurnFinished { .. }
            | EventKind::TurnFailed { .. }
            | EventKind::TurnStopped { .. }
    )
}

/// desktop-app "Token not exposed": every command result, error and stream item is free of
/// the API token.
#[tokio::test(flavor = "multi_thread")]
async fn token_not_exposed() {
    let e = Env::running().await;
    let token = e.token();
    assert!(token.len() >= 16);
    let c = &e.core;
    let mut out: Vec<String> = Vec::new();
    let mut push = |v: String| out.push(v);
    push(serde_json::to_string(&c.health().await).unwrap());
    let sent = c
        .send_message(None, "write:secret plan", None)
        .await
        .unwrap();
    push(serde_json::to_string(&sent).unwrap());
    let id = sent.thread.id.clone();
    let sink = Sink::default();
    sink.attach(c, "main", &id, 0).await;
    sink.wait(|k| matches!(k, EventKind::ApprovalRequested { .. }))
        .await;
    push(
        serde_json::to_string(
            &c.resolve_approval(&id, "call-1", Decision::Allow)
                .await
                .unwrap(),
        )
        .unwrap(),
    );
    sink.wait(is_end).await;
    push(serde_json::to_string(&c.list_threads().await.unwrap()).unwrap());
    push(serde_json::to_string(&c.get_events(&id, 0).await.unwrap()).unwrap());
    push(serde_json::to_string(&c.stop(&id).await.unwrap()).unwrap());
    push(serde_json::to_string(&c.list_models().await.unwrap()).unwrap());
    push(serde_json::to_string(&c.get_settings().await.unwrap()).unwrap());
    push(serde_json::to_string(&c.set_default_model("fake/echo").await.unwrap()).unwrap());
    push(serde_json::to_string(&c.memory_list().await.unwrap()).unwrap());
    push(serde_json::to_string(&c.memory_candidates().await.unwrap()).unwrap());
    // errors too
    push(serde_json::to_string(&c.memory_get("nope").await.unwrap_err()).unwrap());
    push(serde_json::to_string(&c.get_events("nope", 0).await.unwrap_err()).unwrap());
    push(serde_json::to_string(&c.set_default_model("nope/x").await.unwrap_err()).unwrap());
    push(
        serde_json::to_string(
            &c.resolve_approval(&id, "x", Decision::Deny)
                .await
                .unwrap_err(),
        )
        .unwrap(),
    );
    out.extend(sink.0.lock().unwrap().iter().cloned());
    assert!(out.len() > 20, "{out:#?}");
    for o in &out {
        assert!(!o.contains(&token), "token leaked in {o}");
    }
    c.unfollow("main");
}

/// desktop-app "Daemon down then installed": the service is installed with the `lhd` next to
/// the app, the health check succeeds, and the main window's data loads.
#[tokio::test(flavor = "multi_thread")]
async fn daemon_down_then_installed() {
    let e = Env::new().await;
    let s = e.core.health().await;
    assert!(!s.running, "{s:?}");
    assert!(s.error.is_some());
    assert_eq!(e.core.list_threads().await.unwrap_err().code, "not_running");
    let s = e.core.install_service().await.unwrap();
    assert!(s.running);
    let loaded = e.loaded.lock().unwrap().clone();
    assert_eq!(loaded.len(), 1);
    let def = std::fs::read_to_string(&loaded[0]).unwrap();
    // service-autostart "Install pins a copy": the definition runs the copy in the data dir.
    let pinned = paths::service_binary(&lh_paths(e.home.path()));
    assert!(def.contains(&pinned.display().to_string()), "{def}");
    let lhd = e.home.path().join("app/lhd");
    assert_eq!(
        std::fs::read(&pinned).unwrap(),
        std::fs::read(&lhd).unwrap()
    );
    assert!(e.core.health().await.running);
    // the token appeared when the service first started; the main window works now
    assert_eq!(e.core.list_threads().await.unwrap(), vec![]);
}

/// The service screen reports a missing `lhd` instead of installing anything.
#[tokio::test(flavor = "multi_thread")]
async fn install_without_lhd_names_the_search() {
    let mut e = Env::new().await;
    let only_missing = e.home.path().join("missing/lhd");
    e.core = Core::new(
        &format!("http://{}", e.addr),
        &lh_paths(e.home.path()),
        None,
        Arc::new(|| panic!("no service context without lhd")),
        vec![only_missing.clone()],
    );
    let err = e.core.install_service().await.unwrap_err();
    assert_eq!(err.code, "lhd_not_found");
    assert!(err.message.contains(&only_missing.display().to_string()));
}

/// desktop-app "Daemon already running": the health check succeeds at once, nothing installed.
#[tokio::test(flavor = "multi_thread")]
async fn daemon_already_running() {
    let e = Env::running().await;
    let s = e.core.health().await;
    assert!(s.running, "{s:?}");
    assert_eq!(s.version.as_deref(), Some(env!("CARGO_PKG_VERSION")));
    assert!(e.loaded.lock().unwrap().is_empty());
    // same build: nothing missing
    assert!(!s.outdated && s.missing.is_empty(), "{s:?}");
    assert_eq!(s.api, Some(lh_proto::API_VERSION));
}

/// A daemon of an older build: `/v1/health` without `features` (api 1), the fallback 404 for
/// everything else, as lhd answered before add-api-compat-check.
async fn old_daemon() -> SocketAddr {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    tokio::spawn(async move {
        loop {
            let Ok((mut s, _)) = l.accept().await else {
                return;
            };
            tokio::spawn(async move {
                let mut buf = vec![0u8; 8192];
                let n = s.read(&mut buf).await.unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                let (status, body) = if req.starts_with("GET /v1/health ") {
                    (
                        "200 OK",
                        r#"{"status":"ok","version":"0.1.0","api":1,"os":"macos","uptime_s":5}"#,
                    )
                } else {
                    (
                        "404 Not Found",
                        r#"{"error":{"code":"not_found","message":"unknown route"}}"#,
                    )
                };
                let res = format!(
                    "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = s.write_all(res.as_bytes()).await;
            });
        }
    });
    addr
}

/// desktop-app "Outdated service": the health check names the missing features, and a call
/// the old daemon does not know fails with `service_outdated` instead of the raw 404.
#[tokio::test(flavor = "multi_thread")]
async fn outdated_service() {
    let home = tempfile::tempdir().unwrap();
    let addr = old_daemon().await;
    let core = Core::new(
        &format!("http://{addr}"),
        &lh_paths(home.path()),
        Some("t".into()),
        Arc::new(|| panic!("no service context")),
        vec![],
    );
    let s = core.health().await;
    assert!(s.running && s.outdated, "{s:?}");
    assert_eq!(s.api, Some(1));
    assert!(
        s.missing.iter().any(|f| f == lh_proto::compat::WORKSPACES),
        "{s:?}"
    );
    let err = core.workspaces_list().await.unwrap_err();
    assert_eq!(err.code, lh_proto::compat::OUTDATED_CODE, "{err:?}");
    assert!(err.message.contains("lh service update"), "{err:?}");
}

/// desktop-app "Streamed answer": deltas reach the window before the committed answer, and the
/// new thread is at the top of the list.
#[tokio::test(flavor = "multi_thread")]
async fn streamed_answer() {
    let e = Env::running().await;
    let old = e.core.send_message(None, "старое", None).await.unwrap();
    let sink0 = Sink::default();
    sink0.attach(&e.core, "main", &old.thread.id, 0).await;
    sink0.wait(is_end).await;
    tokio::time::sleep(Duration::from_millis(5)).await;
    let sent = e.core.send_message(None, "Привет", None).await.unwrap();
    assert_eq!(sent.thread.title.as_deref(), Some("Привет"));
    let sink = Sink::default();
    sink.attach(&e.core, "main", &sent.thread.id, sent.seq - 1)
        .await;
    sink.wait(is_end).await;
    let items = sink.items();
    let first_delta = items
        .iter()
        .position(|i| matches!(i, StreamItem::Delta(_)))
        .expect("no deltas");
    let answer = items
        .iter()
        .position(|i| matches!(i, StreamItem::Event(ev) if matches!(&ev.kind, EventKind::AssistantMessage { text, .. } if text == "echo: Привет")))
        .expect("no answer");
    assert!(first_delta < answer, "{items:#?}");
    let threads = e.core.list_threads().await.unwrap();
    assert_eq!(threads[0].id, sent.thread.id);
    e.core.unfollow("main");
}

/// desktop-app "Stop": the turn ends, the partial answer stays and is marked.
#[tokio::test(flavor = "multi_thread")]
async fn stop() {
    let e = Env::running().await;
    let sent = e
        .core
        .send_message(None, "slow please", None)
        .await
        .unwrap();
    let sink = Sink::default();
    sink.attach(&e.core, "main", &sent.thread.id, 0).await;
    for _ in 0..250 {
        if sink
            .items()
            .iter()
            .any(|i| matches!(i, StreamItem::Delta(_)))
        {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(e.core.stop(&sent.thread.id).await.unwrap());
    let evs = sink.wait(is_end).await;
    assert!(matches!(
        evs.last().unwrap().kind,
        EventKind::TurnStopped { .. }
    ));
    assert!(evs.iter().any(|ev| matches!(&ev.kind,
        EventKind::AssistantMessage { text, partial: true, .. } if text == "partial")));
}

/// desktop-app "Approve a write": "Allow" runs the tool, the card's resolution arrives, the chat
/// continues; a pending approval is also in the journal when the thread is reopened.
#[tokio::test(flavor = "multi_thread")]
async fn approve_a_write() {
    let e = Env::running().await;
    let sent = e
        .core
        .send_message(None, "write:hello", None)
        .await
        .unwrap();
    let id = sent.thread.id;
    let sink = Sink::default();
    sink.attach(&e.core, "main", &id, 0).await;
    sink.wait(|k| matches!(k, EventKind::ApprovalRequested { .. }))
        .await;
    // reopening shows the pending card
    let journal = e.core.get_events(&id, 0).await.unwrap();
    assert!(journal.iter().any(|ev| matches!(&ev.kind,
        EventKind::ApprovalRequested { details: Some(d), .. } if d.contains("hello"))));
    assert!(e.notes().is_empty(), "nothing runs before approval");
    let d = e
        .core
        .resolve_approval(&id, "call-1", Decision::Allow)
        .await
        .unwrap();
    assert_eq!(d, Decision::Allow);
    let evs = sink.wait(is_end).await;
    assert!(evs.iter().any(|ev| matches!(
        &ev.kind,
        EventKind::ApprovalResolved {
            decision: Decision::Allow,
            ..
        }
    )));
    assert!(evs.iter().any(|ev| matches!(&ev.kind,
        EventKind::AssistantMessage { text, .. } if text == "written")));
    assert_eq!(e.notes(), ["hello"]);
}

/// desktop-app "Quick question": a new thread with the default model; it is in the main list.
/// The window creates the thread, follows it, then sends (add-memory-ui 1.6), so the first
/// answer streams from its first delta even when the model is fast.
#[tokio::test(flavor = "multi_thread")]
async fn quick_question() {
    let e = Env::running().await;
    let thread = e.core.create_thread("Сколько будет 2+2?").await.unwrap();
    assert_eq!(thread.title.as_deref(), Some("Сколько будет 2+2?"));
    let sink = Sink::default();
    sink.attach(&e.core, "quick", &thread.id, 0).await;
    let sent = e
        .core
        .send_message(Some(thread.id.clone()), "Сколько будет 2+2?", None)
        .await
        .unwrap();
    assert_eq!(sent.thread.id, thread.id);
    let evs = sink.wait(is_end).await;
    assert!(evs.iter().any(|ev| matches!(&ev.kind,
        EventKind::TurnStarted { model, .. } if model == lhd::testing::MODEL)));
    let items = sink.items();
    let first_delta = items
        .iter()
        .position(|i| matches!(i, StreamItem::Delta(_)))
        .expect("the first answer streams");
    let answer = items
        .iter()
        .position(|i| matches!(i, StreamItem::Event(ev) if matches!(&ev.kind, EventKind::AssistantMessage { .. })))
        .expect("no answer");
    assert!(first_delta < answer, "{items:#?}");
    let threads = e.core.list_threads().await.unwrap();
    assert!(threads.iter().any(|t| t.id == thread.id));
    e.core.unfollow("quick");
}

/// A follow returns only once the daemon has subscribed it: create → follow → send never misses
/// a delta (add-memory-ui 1.6; was a CI flake on Linux), checked over many fresh threads.
#[tokio::test(flavor = "multi_thread")]
async fn new_thread_streams_from_the_first_delta() {
    let e = Env::running().await;
    for i in 0..20 {
        let text = format!("вопрос {i}");
        let thread = e.core.create_thread(&text).await.unwrap();
        let sink = Sink::default();
        sink.attach(&e.core, "main", &thread.id, 0).await;
        e.core
            .send_message(Some(thread.id.clone()), &text, None)
            .await
            .unwrap();
        sink.wait(is_end).await;
        let streamed: String = sink
            .items()
            .into_iter()
            .filter_map(|i| match i {
                StreamItem::Delta(d) => Some(d.text),
                _ => None,
            })
            .collect();
        assert_eq!(streamed, format!("echo: {text}"), "round {i}");
    }
    e.core.unfollow("main");
}

/// Following an unknown thread fails at once instead of retrying in the background.
#[tokio::test(flavor = "multi_thread")]
async fn follow_unknown_thread_fails() {
    let e = Env::running().await;
    let err = e
        .core
        .follow("main", "nope", 0, |_| true)
        .await
        .unwrap_err();
    assert_eq!(err.code, "not_found");
}

async fn wait_candidates(core: &Core, n: usize) -> Vec<lh_proto::MemoryCandidate> {
    for _ in 0..250 {
        let c = core.memory_candidates().await.unwrap();
        if c.len() >= n {
            return c;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("no {n} candidates");
}

async fn chat(e: &Env, text: &str) -> Vec<ThreadEvent> {
    let thread = e.core.create_thread(text).await.unwrap();
    let sink = Sink::default();
    sink.attach(&e.core, "main", &thread.id, 0).await;
    e.core
        .send_message(Some(thread.id.clone()), text, None)
        .await
        .unwrap();
    let evs = sink.wait(is_end).await;
    e.core.unfollow("main");
    evs
}

/// memory-ui "Edit from the screen" (command side): `memory_update` with a new text makes a
/// new current version; the list shows it and `memory_get` has the old one in the history.
/// Pin, private, forget and erase go through the same commands.
#[tokio::test(flavor = "multi_thread")]
async fn edit_from_the_screen_commands() {
    let e = Env::running().await;
    let d = lh_client::Daemon::new(&format!("http://{}", e.addr), Some(e.token()));
    let f: lh_proto::MemoryFact = d
        .post(
            "/v1/memory/facts",
            &lh_proto::NewFactRequest {
                text: "Живёт в Москве".into(),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    let c = &e.core;
    let new = c
        .memory_update(
            &f.id,
            FactUpdate {
                text: Some("Живёт в Казани".into()),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_ne!(new.id, f.id);
    let list = c.memory_list().await.unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].text, "Живёт в Казани");
    let detail = c.memory_get(&new.id).await.unwrap();
    let texts: Vec<_> = detail.history.iter().map(|v| v.text.as_str()).collect();
    assert_eq!(texts, ["Живёт в Москве", "Живёт в Казани"]);
    assert!(detail.history[0].valid_to.is_some());
    // flags change in place
    let flagged = c
        .memory_update(
            &new.id,
            FactUpdate {
                pinned: Some(true),
                private: Some(true),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(flagged.id, new.id);
    assert!(flagged.pinned && flagged.private);
    assert_eq!(
        c.memory_update(&new.id, FactUpdate::default())
            .await
            .unwrap_err()
            .code,
        "invalid_request"
    );
    assert_eq!(
        c.memory_get("../x").await.unwrap_err().code,
        "invalid_request"
    );
    c.memory_forget(&new.id).await.unwrap();
    assert!(c.memory_list().await.unwrap().is_empty());
    c.memory_erase(&new.id).await.unwrap();
    assert_eq!(c.memory_get(&new.id).await.unwrap_err().code, "not_found");
}

/// memory-ui "Accept a replacement" (command side): a candidate extracted from a conversation
/// proposes replacing "Живёт в Москве"; accepting it (with edited text) makes the new fact
/// current with the Moscow fact in its history, and its source is the thread.
#[tokio::test(flavor = "multi_thread")]
async fn accept_a_replacement_commands() {
    let e = Env::running().await;
    let d = lh_client::Daemon::new(&format!("http://{}", e.addr), Some(e.token()));
    let moscow: lh_proto::MemoryFact = d
        .post(
            "/v1/memory/facts",
            &lh_proto::NewFactRequest {
                text: "Живёт в Москве".into(),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    chat(&e, "remember:Живёт в Казани").await;
    let cands = wait_candidates(&e.core, 1).await;
    assert_eq!(cands[0].replaces.as_deref(), Some(moscow.id.as_str()));
    assert_eq!(cands[0].replaces_text.as_deref(), Some("Живёт в Москве"));
    let lh_proto::FactSource::Thread { thread_id, .. } = &cands[0].source else {
        panic!("extracted from a thread: {:?}", cands[0].source)
    };
    let threads = e.core.list_threads().await.unwrap();
    assert!(threads.iter().any(|t| &t.id == thread_id));
    let f = e
        .core
        .memory_accept(&cands[0].id, Some("Живёт в Казани с 2026 года".into()))
        .await
        .unwrap();
    assert_eq!(f.text, "Живёт в Казани с 2026 года");
    let list = e.core.memory_list().await.unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].id, f.id);
    let h = e.core.memory_get(&f.id).await.unwrap().history;
    assert!(
        h.iter().any(|v| v.id == moscow.id && v.valid_to.is_some()),
        "{h:#?}"
    );
    assert!(e.core.memory_candidates().await.unwrap().is_empty());
    // reject
    chat(&e, "remember:Любит чай").await;
    let cands = wait_candidates(&e.core, 1).await;
    e.core.memory_reject(&cands[0].id).await.unwrap();
    assert!(e.core.memory_candidates().await.unwrap().is_empty());
}

/// memory-ui "Facts shown under an answer" (command side): a turn that used two facts has a
/// `memory_context` event with both ids, and `memory_get` resolves their texts.
#[tokio::test(flavor = "multi_thread")]
async fn facts_shown_under_an_answer_commands() {
    let e = Env::running().await;
    let d = lh_client::Daemon::new(&format!("http://{}", e.addr), Some(e.token()));
    for text in ["Собаку зовут Шарик", "Шарик любит морковку"] {
        let _: lh_proto::MemoryFact = d
            .post(
                "/v1/memory/facts",
                &lh_proto::NewFactRequest {
                    text: text.into(),
                    ..Default::default()
                },
            )
            .await
            .unwrap();
    }
    let evs = chat(&e, "Что любит Шарик?").await;
    let ids = evs
        .iter()
        .find_map(|ev| match &ev.kind {
            EventKind::MemoryContext { fact_ids, .. } => Some(fact_ids.clone()),
            _ => None,
        })
        .expect("memory_context");
    assert_eq!(ids.len(), 2, "{evs:#?}");
    let mut texts = Vec::new();
    for id in &ids {
        texts.push(e.core.memory_get(id).await.unwrap().fact.text);
    }
    texts.sort();
    assert_eq!(texts, ["Собаку зовут Шарик", "Шарик любит морковку"]);
}

/// The quick ask shortcut is configurable and defaults to ⌥⇧Space.
#[tokio::test(flavor = "multi_thread")]
async fn shortcut_setting() {
    let e = Env::new().await;
    assert_eq!(e.core.shortcut(), "Alt+Shift+Space");
    let mut s = e.core.desktop_settings();
    s.quick_shortcut = Some("CmdOrCtrl+Shift+K".into());
    e.core.save_desktop_settings(&s).unwrap();
    assert_eq!(e.core.shortcut(), "CmdOrCtrl+Shift+K");
}

/// redesign-desktop-shell "Toggle the productivity module": the Settings page turns a module
/// and one of its parts on and off through `set_module`; other keys are out of its reach.
#[tokio::test(flavor = "multi_thread")]
async fn toggle_the_productivity_module() {
    let e = Env::running().await;
    let m = e.core.list_modules().await.unwrap();
    let p = m.modules.iter().find(|m| m.id == "productivity").unwrap();
    assert!(!p.enabled);
    let v = e.core.set_module("productivity", None, true).await.unwrap();
    assert_eq!(v.values["modules"]["productivity"]["enabled"], true);
    let m = e.core.list_modules().await.unwrap();
    assert!(
        m.modules
            .iter()
            .find(|m| m.id == "productivity")
            .unwrap()
            .enabled
    );
    let part = p.parts[0].id.clone();
    let v = e
        .core
        .set_module("productivity", Some(part.clone()), false)
        .await
        .unwrap();
    assert_eq!(v.values["modules"]["productivity"][&part], false);
    // names are checked: no path tricks, unknown parts rejected by the daemon
    let err = e
        .core
        .set_module("productivity", Some("../tools".into()), true)
        .await
        .unwrap_err();
    assert_eq!(err.code, "invalid_request");
    let err = e
        .core
        .set_module("productivity", Some("enabeld".into()), true)
        .await
        .unwrap_err();
    assert_eq!(err.code, "invalid_request", "{err:?}");
}

/// ui-modes "Switching writes the setting" (command side): `set_ui_mode` patches only
/// `ui.mode` and rejects other values.
#[tokio::test(flavor = "multi_thread")]
async fn switching_writes_the_setting() {
    let e = Env::running().await;
    let v = e.core.set_ui_mode("extended").await.unwrap();
    assert_eq!(v.values["ui"]["mode"], "extended");
    assert_eq!(
        e.core.get_settings().await.unwrap().values["ui"]["mode"],
        "extended"
    );
    let err = e.core.set_ui_mode("expert").await.unwrap_err();
    assert_eq!(err.code, "invalid_request");
}

/// ui-modes "Revoke allow-for-thread" and the Extended screens' commands against lhd:
/// activity, usage, permissions, revoke, MCP log, memory search and reindex, Inbox, tasks.
#[tokio::test(flavor = "multi_thread")]
async fn extended_screen_commands() {
    let e = Env::running().await;
    let sent = e.core.send_message(None, "write:one", None).await.unwrap();
    let id = sent.thread.id;
    let sink = Sink::default();
    sink.attach(&e.core, "main", &id, 0).await;
    sink.wait(|k| matches!(k, EventKind::ApprovalRequested { .. }))
        .await;
    e.core
        .resolve_approval(&id, "call-1", Decision::AllowThread)
        .await
        .unwrap();
    sink.wait(is_end).await;
    e.core.unfollow("main");

    let a = e.core.activity(10).await.unwrap();
    assert_eq!(a.turns.len(), 1);
    assert_eq!(a.turns[0].thread_id, id);
    assert_eq!(a.turns[0].approvals, 1);
    let u = e.core.usage(7).await.unwrap();
    assert_eq!(u.total.turns, 1);
    let p = e.core.permissions().await.unwrap();
    assert_eq!(p.grants.len(), 1);
    assert_eq!(p.grants[0].tool, "note_write");
    e.core.revoke_grant(&id, "note_write").await.unwrap();
    assert!(e.core.permissions().await.unwrap().grants.is_empty());
    let err = e.core.revoke_grant(&id, "../x").await.unwrap_err();
    assert_eq!(err.code, "invalid_request");

    assert!(e.core.mcp_log(50).await.unwrap().is_empty());
    let d = lh_client::Daemon::new(&format!("http://{}", e.addr), Some(e.token()));
    let _: lh_proto::MemoryFact = d
        .post(
            "/v1/memory/facts",
            &serde_json::json!({"text": "Собаку зовут Шарик", "kind": "person"}),
        )
        .await
        .unwrap();
    let hits = e
        .core
        .memory_search("Шарик собака", 10, false)
        .await
        .unwrap();
    assert_eq!(hits.len(), 1, "{hits:?}");
    assert!(hits[0].score > 0.0);
    assert_eq!(e.core.memory_reindex().await.unwrap().facts, 1);
    // the search from the app is not an MCP request
    assert!(e.core.mcp_log(50).await.unwrap().is_empty());

    let _: lh_proto::InboxItem = d
        .post(
            "/v1/inbox",
            &serde_json::json!({"text": "Позвонить в банк"}),
        )
        .await
        .unwrap();
    assert_eq!(e.core.inbox_list("inbox").await.unwrap().len(), 1);
    assert!(e.core.inbox_suggestions().await.unwrap().is_empty());
    // accept and part reject go to the daemon (no card yet: not found, nothing changed)
    let inbox_id = e.core.inbox_list("inbox").await.unwrap()[0].id.clone();
    let req = AcceptRequest {
        parts: vec![lh_proto::PartEdit {
            part: 2,
            ..Default::default()
        }],
        ..Default::default()
    };
    assert!(e.core.inbox_accept(&inbox_id, &req).await.is_err());
    assert!(e.core.inbox_reject(&inbox_id, Some(2)).await.is_err());
    assert_eq!(e.core.inbox_list("inbox").await.unwrap().len(), 1);
    assert!(e.core.inbox_reject("../x", Some(1)).await.is_err());
    // task_complete reaches the daemon (the productivity module is off by default)
    assert_eq!(
        e.core.task_complete("no-such-task").await.unwrap_err().code,
        "module_disabled"
    );
    assert!(e.core.tasks_list("next").await.unwrap().is_empty());
    let now = e.core.tasks_now(Some(3), None).await.unwrap();
    assert!(now.actions.is_empty());
    assert_eq!(now.filters.limit, 3);
    assert_eq!(
        e.core.tasks_list("bogus").await.unwrap_err().code,
        "invalid_request"
    );
}

/// Goals screens (desktop-goals): create, list with progress, check-in, reflection without a
/// model summary; refused while the module is off.
#[tokio::test(flavor = "multi_thread")]
async fn goal_commands() {
    let e = Env::running().await;
    let off = e
        .core
        .goal_create(&lh_proto::goals::NewGoal {
            title: "Бег".into(),
            ..Default::default()
        })
        .await
        .unwrap_err();
    assert_eq!(off.code, "module_disabled");
    e.core.set_module("productivity", None, true).await.unwrap();
    let g = e
        .core
        .goal_create(&lh_proto::goals::NewGoal {
            title: "Пробежать полумарафон".into(),
            framework: Some("woop".into()),
            key_results: vec![lh_proto::goals::NewKeyResult {
                title: "Длинная пробежка".into(),
                target: Some(20.0),
                ..Default::default()
            }],
            ..Default::default()
        })
        .await
        .unwrap();
    let id = g.goal.id.clone();
    let o = e
        .core
        .goal_checkin(
            &id,
            &lh_proto::goals::NewCheckIn {
                value: Some(5.0),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(o.detail.progress.percent, Some(25));
    let l = e.core.goals_list("active").await.unwrap();
    assert_eq!(l.goals.len(), 1);
    assert_eq!(l.goals[0].framework_title, "WOOP®");
    let r = e
        .core
        .goal_reflect(
            &id,
            &lh_proto::goals::NewReflection {
                answers: vec![lh_proto::goals::QuestionAnswer {
                    question: "Что сделано?".into(),
                    answer: "Две пробежки".into(),
                }],
                summarize: Some(false),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(r.detail.reflections.len(), 1);
    assert!(e.core.goal_get("../x").await.is_err());
}

/// Today screen's calendar and brief commands (read-only): nothing connected is reported as
/// such (not as an empty day), no brief yet is `None`, and a built brief comes back.
#[tokio::test(flavor = "multi_thread")]
async fn today_calendar_and_brief_commands() {
    let e = Env::running().await;
    let c = e.core.calendar_today().await.unwrap();
    assert!(!c.connected);
    assert!(c.events.is_none());
    assert!(e.core.brief_today().await.unwrap().is_none());
    // «Обновить» with nothing connected: no sync, the same honest state
    let c = e.core.calendar_sync().await.unwrap();
    assert!(!c.connected && c.events.is_none());

    e.core.set_module("productivity", None, true).await.unwrap();
    let d = lh_client::Daemon::new(&format!("http://{}", e.addr), Some(e.token()));
    let made: lh_proto::brief::Brief = d.post("/v1/briefs", &serde_json::json!({})).await.unwrap();
    let b = e.core.brief_today().await.unwrap().expect("today's brief");
    assert_eq!(b.id, made.id);
    assert!(!b.text.trim().is_empty());
    assert!(!b.data.calendar.connected);
}

/// composer-context from the app: commands list, project link, capture, a memory proposal,
/// the `@` picker, and a message with a context reference resolved by the daemon.
#[tokio::test(flavor = "multi_thread")]
async fn composer_commands_reach_the_daemon() {
    let e = Env::running().await;
    e.core.set_module("productivity", None, true).await.unwrap();
    let c = e.core.composer_commands().await.unwrap();
    assert!(c.commands.iter().any(|c| c.name == "project"));
    let item = e.core.inbox_capture("купить молоко").await.unwrap();
    assert_eq!(item.text, "купить молоко");
    assert!(e.core.inbox_capture("  ").await.is_err());
    let th = e.core.create_thread("план").await.unwrap();
    assert!(e.core.projects_list().await.unwrap().is_empty());
    assert_eq!(
        e.core
            .set_thread_project(&th.id, Some("nope".into()))
            .await
            .unwrap_err()
            .code,
        "invalid_request"
    );
    let t = e.core.set_thread_project(&th.id, None).await.unwrap();
    assert_eq!(t.project_id, None);
    let cand = e
        .core
        .memory_propose(&th.id, "Я пью кофе без сахара")
        .await
        .unwrap();
    assert_eq!(cand.text, "Я пью кофе без сахара");
    let found = e
        .core
        .composer_context("", None, Some(th.id.clone()))
        .await
        .unwrap();
    assert!(
        found
            .groups
            .iter()
            .all(|g| g.id != "threads" || g.items.iter().all(|i| i.id != th.id))
    );
    // a missing reference fails the send (the app never sends content)
    let err = e
        .core
        .send_message_with(
            Some(th.id.clone()),
            "x",
            Some("fake/m".into()),
            None,
            vec![lh_proto::ContextRef::new("task", "nope")],
        )
        .await
        .unwrap_err();
    assert_eq!(err.code, "invalid_request");
}

/// add-tasks-weekly-review 4.1 and add-reminders 5.1–5.4 (command side): the review, reminder,
/// goal-nudge and settings commands reach the daemon; the settings write accepts only the keys
/// of the Settings screen; the reminder stream is subscribed.
#[tokio::test(flavor = "multi_thread")]
async fn review_reminder_and_settings_commands() {
    let e = Env::running().await;
    // explicit reminders work with the module off; the review does not
    let r = e
        .core
        .reminder_add("позвонить Олегу", Some("завтра в 10".into()))
        .await
        .unwrap();
    assert_eq!(
        (r.kind.as_str(), r.status.as_str()),
        ("explicit", "scheduled")
    );
    let up = e
        .core
        .reminders_list(Some("scheduled,held,folded".into()), 50)
        .await
        .unwrap();
    assert_eq!(up.len(), 1);
    let c = e.core.reminder_cancel(&r.id).await.unwrap();
    assert_eq!(c.status, "cancelled");
    assert!(e.core.reminder_add("  ", None).await.is_err());
    assert_eq!(
        e.core.review_start(false).await.unwrap_err().code,
        "module_disabled"
    );

    // settings: only the screen's keys
    let err = e
        .core
        .set_setting("tools.fs.roots", serde_json::json!(["/"]))
        .await
        .unwrap_err();
    assert_eq!(err.code, "invalid_request");
    let v = e
        .core
        .set_setting("nudges.daily_limit", serde_json::json!(5))
        .await
        .unwrap();
    assert_eq!(v.values["nudges"]["daily_limit"], 5);
    let v = e
        .core
        .set_setting("nudges.quiet_hours.from", serde_json::json!("22:00"))
        .await
        .unwrap();
    assert_eq!(v.values["nudges"]["quiet_hours"]["from"], "22:00");
    assert_eq!(v.values["nudges"]["quiet_hours"]["to"], "09:00");
    let v = e
        .core
        .set_setting("modules.productivity.review_day", serde_json::json!("fri"))
        .await
        .unwrap();
    assert_eq!(v.values["modules"]["productivity"]["review_day"], "fri");
    assert!(
        e.core
            .set_setting("nudges.tone", serde_json::json!("rude"))
            .await
            .is_err()
    );

    // the weekly review
    e.core.set_module("productivity", None, true).await.unwrap();
    assert!(e.core.review_current().await.unwrap().is_none());
    let rv = e.core.review_start(false).await.unwrap();
    assert_eq!(rv.status, "open");
    assert_eq!(rv.steps[0].id, "inbox");
    let again = e.core.review_current().await.unwrap().unwrap();
    assert_eq!(again.id, rv.id);
    let rv = e.core.review_step_done(&rv.id, "inbox").await.unwrap();
    assert!(rv.steps[0].done);
    let rv = e.core.review_complete(&rv.id).await.unwrap();
    assert_eq!(rv.status, "done");
    assert_eq!(e.core.reviews_list().await.unwrap().reviews.len(), 1);
    assert!(e.core.review_step_done("../x", "inbox").await.is_err());

    // a goal's own reminder settings
    let g = e
        .core
        .goal_create(&lh_proto::goals::NewGoal {
            title: "Пробежать полумарафон".into(),
            ..Default::default()
        })
        .await
        .unwrap();
    let n = lh_proto::reminders::GoalNudges {
        tone: Some("supportive".into()),
        frequency: Some("weekly".into()),
        channels: None,
    };
    assert_eq!(e.core.set_goal_nudges(&g.goal.id, &n).await.unwrap(), n);
    assert_eq!(e.core.goal_nudges(&g.goal.id).await.unwrap(), n);

    // the reminder stream accepts the app's subscription
    let (tx, rx) = tokio::sync::oneshot::channel::<()>();
    let core = Arc::new(e.core);
    let c2 = core.clone();
    let task = tokio::spawn(async move {
        let mut tx = Some(tx);
        let _ = c2
            .read_events(
                "/v1/reminders/events",
                &mut || {
                    if let Some(t) = tx.take() {
                        let _ = t.send(());
                    }
                },
                &mut |_| {},
            )
            .await;
    });
    tokio::time::timeout(Duration::from_secs(5), rx)
        .await
        .expect("subscribed")
        .unwrap();
    task.abort();
}

/// desktop-projects and workspace-links on the app side: templates, create into an explicit
/// location (post-create left pending), adopt as plan then confirm, rename, open with the path
/// taken from the daemon, outcome link, thread project, remove (files stay).
#[tokio::test(flavor = "multi_thread")]
async fn workspace_commands() {
    let e = Env::running().await;
    let root = e.home.path().join("projects");
    std::fs::create_dir_all(&root).unwrap();

    let t = e.core.templates_list().await.unwrap();
    assert!(t.templates.iter().any(|x| x.name == "documents"));
    assert!(!t.projects_root.is_empty());
    assert_eq!(
        e.core.template_get("general").await.unwrap().name,
        "general"
    );

    let created = e
        .core
        .workspace_create(&lh_proto::workspaces::NewWorkspace {
            name: "Отчёт".into(),
            template: Some("documents".into()),
            location: Some(root.to_string_lossy().into_owned()),
            ..Default::default()
        })
        .await
        .unwrap();
    let ws = created.workspace.clone();
    assert!(
        std::path::Path::new(&ws.path)
            .join(".lh/project.yaml")
            .exists()
    );
    assert!(e.core.workspace_create(&Default::default()).await.is_err());
    let list = e.core.workspaces_list().await.unwrap();
    assert_eq!(list.len(), 1);

    // adopt: the plan writes nothing, confirm registers
    let folder = root.join("site");
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.to_string_lossy().into_owned();
    let plan = e
        .core
        .workspace_adopt(&lh_proto::workspaces::AdoptRequest {
            path: path.clone(),
            ..Default::default()
        })
        .await
        .unwrap();
    assert!(plan.writes.iter().any(|w| w == ".lh/project.yaml"));
    assert!(plan.workspace.is_none());
    assert!(!folder.join(".lh").exists());
    let done = e
        .core
        .workspace_adopt(&lh_proto::workspaces::AdoptRequest {
            path,
            confirm: true,
            ..Default::default()
        })
        .await
        .unwrap();
    let site = done.workspace.expect("adopted");
    assert!(folder.join(".lh/project.yaml").exists());

    let renamed = e.core.workspace_rename(&ws.id, "Отчёт 2026").await.unwrap();
    assert_eq!(renamed.name, "Отчёт 2026");
    assert!(e.core.workspace_rename(&ws.id, "  ").await.is_err());

    // open: the runner gets the registry's path; an unknown target never reaches it
    let seen: Arc<Mutex<Vec<(lh_platform::open::OpenTarget, PathBuf)>>> = Default::default();
    let rec = seen.clone();
    let opened = e
        .core
        .workspace_open(&ws.id, "terminal", move |t, p| {
            rec.lock().unwrap().push((t, p.to_path_buf()));
            Ok(())
        })
        .await
        .unwrap();
    assert!(opened.last_opened_at.is_some());
    assert_eq!(
        *seen.lock().unwrap(),
        vec![(
            lh_platform::open::OpenTarget::Terminal,
            PathBuf::from(&ws.path)
        )]
    );
    let bad = e
        .core
        .workspace_open(&ws.id, "sh", |_, _| panic!("must not run"))
        .await
        .unwrap_err();
    assert_eq!(bad.code, "invalid_request");
    assert!(e.core.workspace_get("../etc").await.is_err());

    // outcome link and thread project
    e.core.set_module("productivity", None, true).await.unwrap();
    let d = lh_client::Daemon::new(&format!("http://{}", e.addr), Some(e.token()));
    let outcome = d
        .create_project(&lh_proto::NewProject {
            outcome: "Сводка Q4".into(),
            ..Default::default()
        })
        .await
        .unwrap()
        .project;
    e.core
        .workspace_link_outcome(&ws.id, &outcome.id)
        .await
        .unwrap();
    let detail = e.core.workspace_get(&ws.id).await.unwrap();
    assert_eq!(detail.outcomes.len(), 1);
    assert_eq!(detail.outcomes[0].project.outcome, "Сводка Q4");
    let th = e.core.create_thread("про отчёт").await.unwrap();
    let t = e
        .core
        .set_thread_workspace(&th.id, Some(ws.id.clone()))
        .await
        .unwrap();
    assert_eq!(t.workspace_id.as_deref(), Some(ws.id.as_str()));
    let t = e.core.set_thread_workspace(&th.id, None).await.unwrap();
    assert_eq!(t.workspace_id, None);
    e.core
        .workspace_unlink_outcome(&ws.id, &outcome.id)
        .await
        .unwrap();
    assert!(
        e.core
            .workspace_get(&ws.id)
            .await
            .unwrap()
            .outcomes
            .is_empty()
    );

    // post-create: nothing pending for documents; dropping is fine
    e.core.workspace_post_create(&ws.id, false).await.unwrap();

    // remove: the files stay
    e.core.workspace_remove(&site.id, false).await.unwrap();
    assert!(folder.join(".lh/project.yaml").exists());
    assert_eq!(e.core.workspaces_list().await.unwrap().len(), 1);
}

// ---- add-in-app-service-update, add-settings-secrets-telegram, add-onboarding-wizard ----

/// in-app-service-update "Update from the banner": a newer `lhd` next to the app replaces the
/// pinned copy; the app sees the steps copy → restart → check and the daemon answering again.
/// A second update with the same build changes nothing.
#[tokio::test(flavor = "multi_thread")]
async fn update_from_the_banner() {
    let e = Env::new().await;
    e.core.install_service().await.unwrap();
    let lhd = e.home.path().join("app/lhd");
    std::fs::write(&lhd, "#!/bin/sh\n# a newer build\n").unwrap();
    let steps: Arc<Mutex<Vec<String>>> = Default::default();
    let rec = steps.clone();
    let u = e
        .core
        .update_service(move |s| rec.lock().unwrap().push(s.to_string()))
        .await
        .unwrap();
    assert!(u.changed, "{u:?}");
    assert!(u.status.running);
    assert_eq!(u.from.as_deref(), Some(env!("CARGO_PKG_VERSION")));
    assert_eq!(*steps.lock().unwrap(), ["copy", "restart", "check"]);
    let pinned = paths::service_binary(&lh_paths(e.home.path()));
    assert_eq!(
        std::fs::read(&pinned).unwrap(),
        std::fs::read(&lhd).unwrap()
    );
    let again = e.core.update_service(|_| {}).await.unwrap();
    assert!(!again.changed, "{again:?}");
    // Settings → «Служба и обновления»
    let info = e.core.service_info().await.unwrap();
    assert!(info.installed && info.pinned, "{info:?}");
    assert_eq!(info.state, "running");
    assert_eq!(info.app_version, env!("CARGO_PKG_VERSION"));
}

/// in-app-service-update "Update without an installed service": nothing is copied, the app
/// gets `not_installed` (it offers the install instead).
#[tokio::test(flavor = "multi_thread")]
async fn update_without_installed_service() {
    let e = Env::running().await;
    let err = e.core.update_service(|_| {}).await.unwrap_err();
    assert_eq!(err.code, "not_installed", "{err:?}");
    assert!(
        !paths::service_binary(&lh_paths(e.home.path())).exists(),
        "nothing pinned"
    );
}

/// settings-secrets "Key set, replaced and removed from Settings": values go to the daemon,
/// only presence comes back; the ChatGPT token records are not writable from the app.
#[tokio::test(flavor = "multi_thread")]
async fn keys_from_settings() {
    let e = Env::running().await;
    let accounts = vec!["openrouter".to_string(), "telegram".to_string()];
    let p = e.core.secrets_presence(accounts.clone()).await.unwrap();
    assert!(p.secrets.iter().all(|s| !s.present), "{p:?}");
    e.core
        .secret_set("openrouter", "sk-or-test-value")
        .await
        .unwrap();
    e.core
        .secret_set("openrouter", "sk-or-other")
        .await
        .unwrap();
    let p = e.core.secrets_presence(accounts.clone()).await.unwrap();
    let json = serde_json::to_string(&p).unwrap();
    assert!(!json.contains("sk-or"), "{json}");
    assert!(
        p.secrets
            .iter()
            .any(|s| s.account == "openrouter" && s.present)
    );
    assert!(e.core.secret_delete("openrouter").await.unwrap().changed);
    let p = e.core.secrets_presence(accounts).await.unwrap();
    assert!(p.secrets.iter().all(|s| !s.present), "{p:?}");
    let err = e
        .core
        .secret_set("chatgpt:oaiapp_1", "x")
        .await
        .unwrap_err();
    assert_eq!(err.code, "invalid_account");
    let err = e.core.secret_set("openrouter", "  ").await.unwrap_err();
    assert_eq!(err.code, "invalid_request");
}

/// telegram-pairing-link: a pairing code without a known bot has no link; unpairing an unpaired
/// bot reports false. A daemon without ChatGPT sign-in says so with its own code.
#[tokio::test(flavor = "multi_thread")]
async fn telegram_link_unpair_and_signin_source() {
    let e = Env::running().await;
    let l = e.core.telegram_link().await.unwrap();
    assert!(!l.code.is_empty());
    assert!(l.link.is_none() && l.qr_svg.is_none(), "{l:?}");
    assert!(!e.core.telegram_unpair().await.unwrap());
    let err = e.core.chatgpt_status().await.unwrap_err();
    assert_eq!(err.code, "chatgpt_unavailable");
}

/// desktop-speech (change add-tts) on the Rust side: voices, a reading with its source, pause,
/// resume and stop through the app commands; the test daemon's fake engine makes no sound.
#[tokio::test(flavor = "multi_thread")]
async fn speech_commands_reach_the_daemon() {
    let e = Env::running().await;
    let v = e.core.speech_voices().await.unwrap();
    assert_eq!(v.engine.as_deref(), Some("fake"));
    assert!(v.voices.iter().any(|x| x.lang == "ru"));
    let s = e
        .core
        .speech_speak(
            "Первый.\n\nВторой.".into(),
            Some("msg-1".into()),
            None,
            None,
        )
        .await
        .unwrap();
    assert_eq!((s.paragraphs, s.source.as_deref()), (2, Some("msg-1")));
    e.core.speech_control("pause").await.unwrap();
    e.core.speech_control("resume").await.unwrap();
    let s = e.core.speech_control("stop").await.unwrap();
    assert_eq!(s.state, lh_proto::speech::SpeechState::Idle);
    assert_eq!(e.core.speech_status().await.unwrap().state, s.state);
    assert_eq!(
        e.core.speech_control("louder").await.unwrap_err().code,
        "invalid_request"
    );
    let set = e
        .core
        .set_setting("speech.rate", serde_json::json!(220))
        .await
        .unwrap();
    assert_eq!(set.values["speech"]["rate"], 220);
    assert!(
        e.core
            .set_setting("speech.rate", serde_json::json!(10))
            .await
            .is_err()
    );
}

/// voice-input "Recording before the model is downloaded", through the app commands: the
/// status says `missing` and a recording gets `stt_model_missing` (the UI offers the download).
#[tokio::test(flavor = "multi_thread")]
async fn voice_input_before_the_model_is_downloaded() {
    let e = Env::running().await;
    let s = e.core.stt_model_status().await.unwrap();
    assert_eq!(s.state, "missing");
    assert_eq!(s.model, "small");
    let wav = lh_desktop_test_wav();
    let err = e
        .core
        .stt_transcribe(wav, "audio/wav", None, None)
        .await
        .unwrap_err();
    assert_eq!(err.code, "stt_model_missing");
    let err = e
        .core
        .stt_transcribe(vec![], "audio/wav", None, None)
        .await
        .unwrap_err();
    assert_eq!(err.code, "bad_audio");
}

/// A 0.1 s 16 kHz mono WAV of silence.
fn lh_desktop_test_wav() -> Vec<u8> {
    let n: u32 = 1600;
    let mut v = Vec::new();
    v.extend_from_slice(b"RIFF");
    v.extend_from_slice(&(36 + n * 2).to_le_bytes());
    v.extend_from_slice(b"WAVEfmt ");
    v.extend_from_slice(&16u32.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes());
    v.extend_from_slice(&16_000u32.to_le_bytes());
    v.extend_from_slice(&32_000u32.to_le_bytes());
    v.extend_from_slice(&2u16.to_le_bytes());
    v.extend_from_slice(&16u16.to_le_bytes());
    v.extend_from_slice(b"data");
    v.extend_from_slice(&(n * 2).to_le_bytes());
    v.extend(std::iter::repeat_n(0u8, (n * 2) as usize));
    v
}

/// plan-gantt and reflection-flows through the app commands: a goal's plan (its span and the
/// key result on the goal's target), the flows of an empty week and its plain observation.
#[tokio::test(flavor = "multi_thread")]
async fn plan_and_flow_commands() {
    let e = Env::running().await;
    e.core.set_module("productivity", None, true).await.unwrap();
    let g = e
        .core
        .goal_create(&lh_proto::goals::NewGoal {
            title: "Кухня".into(),
            target: Some("2030-05-01".into()),
            key_results: vec![lh_proto::goals::NewKeyResult {
                title: "Плитка".into(),
                kind: Some("milestone".into()),
                ..Default::default()
            }],
            ..Default::default()
        })
        .await
        .unwrap();
    let v = e.core.plan_get("goal", &g.goal.id).await.unwrap();
    assert_eq!(v.bars[0].kind, "goal");
    let kr = v
        .milestones
        .iter()
        .find(|m| m.kind == "key_result")
        .unwrap();
    assert_eq!(kr.date, "2030-05-01");
    let ch = e.core.plan_kr_date(&kr.id, "2030-04-01").await.unwrap();
    assert!(ch.undo_id.is_some());
    assert_eq!(
        e.core.plan_get("planet", "x").await.unwrap_err().code,
        "invalid_request"
    );
    assert_eq!(
        e.core
            .plan_link("jump", "a", "b", None)
            .await
            .unwrap_err()
            .code,
        "invalid_request"
    );
    let q = lh_desktop::core::plan::FlowQuery {
        period: "week".into(),
        measure: "count".into(),
        compare: true,
        ..Default::default()
    };
    let f = e.core.flows_get(&q).await.unwrap();
    assert_eq!(f.current.total, 0.0);
    assert!(f.previous.is_some());
    let o = e.core.flows_observe(&q).await.unwrap();
    assert_eq!(o.source, "template");
}
