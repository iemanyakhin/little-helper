//! cli-calendar scenarios: `lh calendar` against an in-process daemon with a scripted CalDAV
//! source (no network, no EventKit) over a temp `LH_HOME`.

use std::sync::Arc;

use assert_cmd::Command;
use lh_calendar::fake::{FakeCalDav, FakeSource};
use lh_calendar::{CalendarInfo, Event, Status, When};
use lh_platform::secrets::{MemoryStore, SecretStore};
use predicates::prelude::*;
use predicates::str::contains;

const WORK: &str = "https://dav.example.com/home/work/";

struct Env {
    _rt: tokio::runtime::Runtime,
    _daemon: lhd::Daemon,
    url: String,
    home: tempfile::TempDir,
    secrets: Arc<MemoryStore>,
}

fn dentist() -> Event {
    Event {
        calendar: WORK.into(),
        uid: "dentist@example.com".into(),
        instance: "2026-12-02T07:00:00Z".into(),
        title: "Стоматолог".into(),
        location: Some("Клиника".into()),
        when: When::Timed {
            start: "2026-12-02T07:00:00Z".parse().unwrap(),
            end: "2026-12-02T08:00:00Z".parse().unwrap(),
        },
        tz: Some("Europe/Moscow".into()),
        status: Status::Confirmed,
        transparency: None,
        recurring: false,
        attendees: Vec::new(),
    }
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
        let secrets = Arc::new(MemoryStore::new());
        let source = Arc::new(FakeSource::new(
            vec![CalendarInfo {
                source_id: WORK.into(),
                name: "Work".into(),
                color: None,
            }],
            vec![dentist()],
        ));
        let backends = lhd::calendar::Backends {
            event_store: Arc::new(lh_platform::calendar::Unsupported),
            secrets: secrets.clone(),
            caldav: Arc::new(FakeCalDav::new(source, "secret")),
            timing: lhd::calendar::Timing::default(),
        };
        let (daemon, addr) = rt.block_on(async {
            let d = lhd::Daemon::open(
                lhd::Options::new(home.path().join("data"), config.clone(), Arc::new(models))
                    .with_calendar(backends),
            )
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
            secrets,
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

    fn connect(&self) {
        self.lh()
            .args([
                "calendar",
                "connect",
                "caldav",
                "--url",
                "https://dav.example.com/",
                "--user",
                "me",
                "--password-stdin",
            ])
            .write_stdin("secret\n")
            .assert()
            .success();
    }
}

/// cli-calendar "Connect CalDAV with the password on stdin".
#[test]
fn connect_caldav_with_the_password_on_stdin() {
    let e = Env::start();
    let out = e
        .lh()
        .args([
            "calendar",
            "connect",
            "caldav",
            "--url",
            "https://dav.example.com/",
            "--user",
            "me",
            "--password-stdin",
        ])
        .write_stdin("secret\n")
        .assert()
        .success()
        .stdout(contains("Connected dav.example.com (caldav)"))
        .stdout(contains("Work"));
    let text = String::from_utf8_lossy(&out.get_output().stdout).to_string();
    let id = text
        .lines()
        .next()
        .and_then(|l| l.rsplit(": ").next())
        .unwrap()
        .trim()
        .to_string();
    assert_eq!(
        e.secrets.get(&format!("calendar:{id}")).unwrap().as_deref(),
        Some("secret")
    );
    e.lh()
        .args(["calendar", "list"])
        .assert()
        .success()
        .stdout(contains(id.as_str()))
        .stdout(contains("Work"))
        .stdout(contains("secret").not());
    // a wrong password is refused and nothing is printed as connected
    e.lh()
        .args([
            "calendar",
            "connect",
            "caldav",
            "--url",
            "https://dav.example.com/",
            "--user",
            "me",
            "--password-stdin",
        ])
        .write_stdin("wrong\n")
        .assert()
        .failure()
        .stderr(contains("auth_failed"));
    e.lh()
        .args(["calendar", "disconnect", &id])
        .assert()
        .success();
    assert_eq!(e.secrets.get(&format!("calendar:{id}")).unwrap(), None);
}

/// cli-calendar "Events by day".
#[test]
fn events_by_day() {
    let e = Env::start();
    e.connect();
    e.lh()
        .args(["calendar", "events", "--from", "2026-12-02"])
        .assert()
        .success()
        .stdout(contains("Wed, 2 Dec 2026"))
        .stdout(contains("10:00–11:00  Стоматолог — Клиника  [Work]"));
    e.lh()
        .args([
            "calendar",
            "events",
            "--from",
            "2026-12-01",
            "--days",
            "3",
            "--json",
        ])
        .assert()
        .success()
        .stdout(contains("\"start\": \"2026-12-02T10:00:00+03:00\""));
    e.lh()
        .args(["calendar", "events", "--from", "2026-12-03"])
        .assert()
        .success()
        .stdout(contains("No events."));
}

/// cli-calendar "No calendar connected".
#[test]
fn no_calendar_connected() {
    let e = Env::start();
    e.lh()
        .args(["calendar", "events"])
        .assert()
        .success()
        .stdout(contains("No calendar is connected"))
        .stdout(contains("lh calendar connect"));
}

/// EventKit without EventKit (Linux, tests): a clear error, no dialog.
#[test]
fn eventkit_unsupported() {
    let e = Env::start();
    e.lh()
        .args(["calendar", "connect", "eventkit"])
        .assert()
        .failure()
        .stderr(contains("unsupported"));
}

/// cli-calendar "Watch self-test": without an EventKit account the observer is off; `--test`
/// says how it starts and exits 1 without waiting.
#[test]
fn watch_self_test_without_eventkit() {
    let e = Env::start();
    e.lh()
        .args(["calendar", "watch"])
        .assert()
        .success()
        .stdout(contains("EventKit observer: off"))
        .stdout(contains("change notifications received: 0"));
    e.lh()
        .args(["calendar", "watch", "--test", "--timeout", "1"])
        .assert()
        .code(1)
        .stdout(contains("lh calendar connect eventkit"));
}
