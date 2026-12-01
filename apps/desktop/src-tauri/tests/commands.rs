//! desktop-app scenarios on the Rust side: the app commands ([`lh_desktop::core::Core`])
//! against an in-process `lhd` with a scripted offline model and temp dirs (design §9).

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use lh_client::StreamItem;
use lh_client::service::Ctx;
use lh_desktop::core::{Core, ServiceFactory};
use lh_platform::autostart::{ServiceManager, State};
use lh_platform::paths::{self, Os, Paths};
use lh_proto::{Decision, EventKind, ThreadEvent};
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
    fn attach(&self, core: &Core, key: &str, thread: &str, after: u64) {
        let s = self.0.clone();
        core.follow(key, thread, after, move |item: StreamItem| {
            s.lock()
                .unwrap()
                .push(serde_json::to_string(&item).unwrap());
            true
        });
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
    sink.attach(c, "main", &id, 0);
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
    // errors too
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
    let lhd = e.home.path().join("app/lhd").canonicalize().unwrap();
    assert!(def.contains(&lhd.display().to_string()), "{def}");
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
}

/// desktop-app "Streamed answer": deltas reach the window before the committed answer, and the
/// new thread is at the top of the list.
#[tokio::test(flavor = "multi_thread")]
async fn streamed_answer() {
    let e = Env::running().await;
    let old = e.core.send_message(None, "старое", None).await.unwrap();
    let sink0 = Sink::default();
    sink0.attach(&e.core, "main", &old.thread.id, 0);
    sink0.wait(is_end).await;
    tokio::time::sleep(Duration::from_millis(5)).await;
    let sent = e.core.send_message(None, "Привет", None).await.unwrap();
    assert_eq!(sent.thread.title.as_deref(), Some("Привет"));
    let sink = Sink::default();
    sink.attach(&e.core, "main", &sent.thread.id, sent.seq - 1);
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
    sink.attach(&e.core, "main", &sent.thread.id, 0);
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
    sink.attach(&e.core, "main", &id, 0);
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
#[tokio::test(flavor = "multi_thread")]
async fn quick_question() {
    let e = Env::running().await;
    let sent = e
        .core
        .send_message(None, "Сколько будет 2+2?", None)
        .await
        .unwrap();
    let sink = Sink::default();
    sink.attach(&e.core, "quick", &sent.thread.id, 0);
    let evs = sink.wait(is_end).await;
    assert!(evs.iter().any(|ev| matches!(&ev.kind,
        EventKind::TurnStarted { model, .. } if model == lhd::testing::MODEL)));
    // The fake model may finish before the follower attaches (deltas are ephemeral and not
    // replayed), so require the answer itself; live streaming for brand-new threads is tracked
    // in add-memory-ui task "create → follow → send".
    assert!(
        sink.items()
            .iter()
            .any(|i| matches!(i, StreamItem::Delta(_)))
            || evs
                .iter()
                .any(|ev| matches!(&ev.kind, EventKind::AssistantMessage { .. }))
    );
    let threads = e.core.list_threads().await.unwrap();
    assert!(threads.iter().any(|t| t.id == sent.thread.id));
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
