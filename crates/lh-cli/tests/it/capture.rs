//! cli-capture scenarios: `lh capture` and `lh inbox` against an in-process daemon over a
//! temp `LH_HOME` (no model calls).

use std::sync::Arc;

use assert_cmd::Command;
use lh_proto::InboxItem;
use predicates::prelude::*;
use predicates::str::contains;

struct Env {
    _rt: tokio::runtime::Runtime,
    _daemon: lhd::Daemon,
    url: String,
    home: tempfile::TempDir,
}

impl Env {
    fn start() -> Env {
        let home = tempfile::tempdir().unwrap();
        let rt = tokio::runtime::Runtime::new().unwrap();
        let config = home.path().join("config");
        std::fs::create_dir_all(&config).unwrap();
        std::fs::write(
            config.join("settings.yaml"),
            "memory:\n  engine: sqlite\ntime:\n  tz: Europe/Moscow\n",
        )
        .unwrap();
        let registry = lh_models::Registry::load(&config).unwrap();
        let models =
            lh_models::Client::new(registry, Arc::new(lh_platform::secrets::MemoryStore::new()));
        let (daemon, addr) = rt.block_on(async {
            let d = lhd::Daemon::open(lhd::Options::new(
                home.path().join("data"),
                config.clone(),
                Arc::new(models),
            ))
            .unwrap();
            let l = lhd::bind("127.0.0.1:0".parse().unwrap()).await.unwrap();
            let a = l.local_addr().unwrap();
            tokio::spawn(lhd::serve(l, d.router(), std::future::pending()));
            (d, a)
        });
        Env {
            _rt: rt,
            _daemon: daemon,
            url: format!("http://{addr}"),
            home,
        }
    }

    fn lh(&self) -> Command {
        let mut c = Command::cargo_bin("lh").unwrap();
        c.env("LH_HOME", self.home.path())
            .env("LH_SECRET_STORE", "memory")
            .env("LH_DAEMON", &self.url)
            .env_remove(lh_proto::API_TOKEN_ENV)
            .env_remove("XDG_CONFIG_HOME");
        c
    }

    fn items(&self, args: &[&str]) -> Vec<InboxItem> {
        let mut a = vec!["inbox", "list", "--json"];
        a.extend_from_slice(args);
        let out = self.lh().args(&a).assert().success();
        serde_json::from_slice(&out.get_output().stdout).unwrap()
    }
}

/// cli-capture "Capture text".
#[test]
fn capture_text() {
    let e = Env::start();
    e.lh()
        .args(["capture", "купить", "молоко", "завтра"])
        .assert()
        .success()
        .stdout(contains("Сохранено во «Входящие»"))
        .stdout(contains("предполагаемый срок:"))
        .stdout(contains("(\"завтра\")"));
    let items = e.items(&[]);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].text, "купить молоко завтра");
    assert_eq!(items[0].source.channel, "cli");
    assert!(items[0].suggested_due.is_some());
    // ui.language en (here through LH_LANG): the same output in English
    e.lh()
        .env("LH_LANG", "en")
        .args(["capture", "купить", "хлеб", "завтра"])
        .assert()
        .success()
        .stdout(contains("Captured to Inbox"))
        .stdout(contains("suggested date:"));
}

/// cli-capture "Capture from stdin".
#[test]
fn capture_from_stdin() {
    let e = Env::start();
    e.lh()
        .arg("capture")
        .write_stdin("мысль из пайпа\n")
        .assert()
        .success();
    e.lh()
        .args(["capture", "-"])
        .write_stdin("вторая\n")
        .assert()
        .success();
    let items = e.items(&[]);
    assert_eq!(
        items.iter().map(|i| i.text.as_str()).collect::<Vec<_>>(),
        ["мысль из пайпа", "вторая"]
    );
}

/// cli-capture "Capture with a file".
#[test]
fn capture_with_a_file() {
    let e = Env::start();
    let f = e.home.path().join("договор.pdf");
    let bytes = b"%PDF fake contract".to_vec();
    std::fs::write(&f, &bytes).unwrap();
    let out = e
        .lh()
        .args(["capture", "скан договора", "--file"])
        .arg(&f)
        .arg("--json")
        .assert()
        .success();
    let it: InboxItem = serde_json::from_slice(&out.get_output().stdout).unwrap();
    assert_eq!(it.attachments.len(), 1);
    assert_eq!(it.attachments[0].name, "договор.pdf");
    let copy = e.home.path().join("data").join(&it.attachments[0].path);
    assert_eq!(std::fs::read(copy).unwrap(), bytes);
    e.lh()
        .args(["inbox", "show", &it.id])
        .assert()
        .success()
        .stdout(contains("скан договора"))
        .stdout(contains("вложение: договор.pdf"));
    // a missing file fails before anything is sent
    e.lh()
        .args(["capture", "x", "--file", "/nonexistent/file.txt"])
        .assert()
        .code(1);
    assert_eq!(e.items(&[]).len(), 1);
}

/// cli-capture "Nothing to capture".
#[test]
fn nothing_to_capture() {
    let e = Env::start();
    e.lh()
        .arg("capture")
        .write_stdin("  \n")
        .assert()
        .code(1)
        .stderr(contains("nothing to capture"));
    assert!(e.items(&["--all"]).is_empty());
}

/// cli-capture "Module off hint".
#[test]
fn module_off_hint() {
    let e = Env::start();
    e.lh()
        .args(["capture", "заметка"])
        .assert()
        .success()
        .stdout(contains("lh module enable productivity"));
    assert_eq!(e.items(&[]).len(), 1);
    e.lh()
        .args(["module", "enable", "productivity"])
        .assert()
        .success();
    let out = e.lh().args(["capture", "ещё"]).assert().success();
    let s = String::from_utf8_lossy(&out.get_output().stdout).into_owned();
    assert!(!s.contains("module enable"), "{s}");
    assert_eq!(e.items(&[]).len(), 2);
}

/// cli-capture "Times in the user's zone": `lh inbox list` and `lh inbox show` print the capture
/// time in `time.tz` (Europe/Moscow here), not UTC, whatever the process zone is.
#[test]
fn times_in_the_users_zone() {
    let e = Env::start();
    e.lh().args(["capture", "тест времени"]).assert().success();
    let it = e.items(&[]).remove(0);
    let utc: jiff::Timestamp = it.created_at.parse().unwrap();
    let local = utc
        .to_zoned_datetime(jiff::tz::TimeZone::get("Europe/Moscow").unwrap())
        .strftime("%Y-%m-%d %H:%M")
        .to_string();
    let in_utc = utc
        .to_zoned_datetime(jiff::tz::TimeZone::UTC)
        .strftime("%Y-%m-%d %H:%M")
        .to_string();
    assert_ne!(local, in_utc);
    for args in [vec!["inbox", "list"], vec!["inbox", "show", it.id.as_str()]] {
        e.lh()
            .env("TZ", "UTC")
            .args(&args)
            .assert()
            .success()
            .stdout(contains(local.as_str()))
            .stdout(contains(in_utc.as_str()).not());
    }
}

/// cli-capture "List and remove".
#[test]
fn list_and_remove() {
    let e = Env::start();
    e.lh().args(["capture", "первое"]).assert().success();
    e.lh().args(["capture", "второе"]).assert().success();
    let items = e.items(&[]);
    assert_eq!(items.len(), 2);
    e.lh()
        .args(["inbox", "rm", &items[0].id])
        .assert()
        .success();
    e.lh()
        .args(["inbox", "list"])
        .assert()
        .success()
        .stdout(contains("второе"))
        .stdout(contains("первое").not());
    e.lh()
        .args(["inbox", "rm", &items[0].id])
        .assert()
        .code(1)
        .stderr(contains("not_found"));
}
