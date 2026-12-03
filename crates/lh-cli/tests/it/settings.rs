//! cli-settings scenarios: `lh settings` and `lh module` against an in-process daemon over a
//! temp `LH_HOME` (no model calls).

use std::sync::Arc;

use assert_cmd::Command;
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
        // the SQLite engine keeps the test light
        std::fs::write(config.join("settings.yaml"), "memory:\n  engine: sqlite\n").unwrap();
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

    fn settings_file(&self) -> String {
        std::fs::read_to_string(self.home.path().join("config/settings.yaml")).unwrap()
    }

    fn stdout(&self, args: &[&str]) -> String {
        let out = self.lh().args(args).assert().success();
        String::from_utf8(out.get_output().stdout.clone()).unwrap()
    }
}

/// cli-settings "Set and get".
#[test]
fn set_and_get() {
    let e = Env::start();
    e.lh()
        .args(["settings", "set", "nudges.tone", "coach"])
        .assert()
        .success()
        .stdout(contains("nudges.tone = coach"));
    assert_eq!(e.stdout(&["settings", "get", "nudges.tone"]), "coach\n");
    // string settings keep their text; numbers and lists are YAML
    e.lh()
        .args(["settings", "set", "nudges.quiet_hours.from", "22:30"])
        .assert()
        .success();
    e.lh()
        .args(["settings", "set", "nudges.channels", "[app, telegram]"])
        .assert()
        .success();
    assert_eq!(
        e.stdout(&["settings", "get", "nudges.quiet_hours.from"]),
        "22:30\n"
    );
    assert_eq!(
        e.stdout(&["settings", "get", "nudges.channels"]),
        "- app\n- telegram\n"
    );
    let all = e.stdout(&["settings", "get"]);
    assert!(all.contains("tone: coach"), "{all}");
    e.lh()
        .args(["settings", "reset", "nudges.tone"])
        .assert()
        .success();
    assert_eq!(e.stdout(&["settings", "get", "nudges.tone"]), "neutral\n");
    assert!(e.settings_file().starts_with("memory:\n  engine: sqlite\n"));
    e.lh()
        .args(["settings", "get", "nope"])
        .assert()
        .code(1)
        .stderr(contains("unknown settings key `nope`"));
}

/// cli-settings "Invalid value reported".
#[test]
fn invalid_value_reported() {
    let e = Env::start();
    let before = e.settings_file();
    e.lh()
        .args(["settings", "set", "nudges.daily_limit", "lots"])
        .assert()
        .code(1)
        .stderr(contains("invalid_request"))
        .stderr(contains("nudges.daily_limit"));
    assert_eq!(e.settings_file(), before);
}

/// cli-settings "Enable from the CLI".
#[test]
fn enable_from_the_cli() {
    let e = Env::start();
    assert!(e.stdout(&["module", "list"]).contains("productivity  выкл"));
    e.lh()
        .args(["module", "enable", "productivity"])
        .assert()
        .success()
        .stdout(contains("Включено: Продуктивность и цели"));
    assert!(e.stdout(&["module", "list"]).contains("productivity  вкл"));
    assert!(
        e.settings_file()
            .contains("modules:\n  productivity:\n    enabled: true\n"),
        "{}",
        e.settings_file()
    );
    e.lh()
        .args(["module", "enable", "nope"])
        .assert()
        .code(1)
        .stderr(contains("unknown module `nope`"));
}

/// cli-settings "Disable a part".
#[test]
fn disable_a_part() {
    let e = Env::start();
    e.lh()
        .args(["module", "enable", "productivity"])
        .assert()
        .success();
    e.lh()
        .args([
            "module",
            "disable",
            "productivity",
            "--part",
            "weekly_review",
        ])
        .assert()
        .success()
        .stdout(contains("Выключена часть `weekly_review`"));
    let list = e.stdout(&["module", "list"]);
    assert!(list.contains("productivity  вкл"), "{list}");
    assert!(list.contains("weekly_review выкл"), "{list}");
    assert!(list.contains("weekly_review (неактивно)"), "{list}");
    e.lh()
        .args(["module", "disable", "productivity", "--part", "nope"])
        .assert()
        .code(1)
        .stderr(contains("no part `nope`"));
}

/// localization "CLI in the UI language": `ui.language` from the daemon's settings switches
/// the human output; `--json` stays the same machine-readable document.
#[test]
fn cli_output_follows_the_language() {
    let e = Env::start();
    let json_ru = e.stdout(&["module", "list", "--json"]);
    e.lh()
        .args(["settings", "set", "ui.language", "en"])
        .assert()
        .success()
        .stdout(contains("ui.language = en"));
    e.lh()
        .args(["module", "enable", "productivity"])
        .assert()
        .success()
        .stdout(contains("Turned on: Productivity and goals"));
    let list = e.stdout(&["module", "list"]);
    assert!(list.contains("productivity  on"), "{list}");
    let json_en = e.stdout(&["module", "list", "--json"]);
    let (ru, en): (serde_json::Value, serde_json::Value) = (
        serde_json::from_str(&json_ru).unwrap(),
        serde_json::from_str(&json_en).unwrap(),
    );
    // same ids and keys; only the human titles differ
    assert_eq!(ru["modules"][0]["id"], en["modules"][0]["id"]);
    assert_eq!(ru["modules"][0]["title"], "Продуктивность и цели");
    assert_eq!(en["modules"][0]["title"], "Productivity and goals");
}
