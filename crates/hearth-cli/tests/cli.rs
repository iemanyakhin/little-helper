use assert_cmd::Command;
use predicates::str::contains;

/// An address where nothing listens (bound then dropped).
fn dead_url() -> String {
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let a = l.local_addr().unwrap();
    drop(l);
    format!("http://{a}")
}

fn hearth(home: &tempfile::TempDir) -> Command {
    let mut c = Command::cargo_bin("hearth").unwrap();
    c.env("HEARTH_HOME", home.path())
        .env("HEARTH_OLLAMA_URL", dead_url())
        .env("HEARTH_DAEMON", dead_url());
    c
}

#[test]
fn version() {
    let out = Command::cargo_bin("hearth")
        .unwrap()
        .arg("--version")
        .assert()
        .success();
    let s = String::from_utf8(out.get_output().stdout.clone()).unwrap();
    assert_eq!(s.trim(), format!("hearth {}", env!("CARGO_PKG_VERSION")));
}

#[test]
fn doctor_json_has_all_checks_and_warns_without_model_server() {
    let home = tempfile::tempdir().unwrap();
    let out = hearth(&home).args(["doctor", "--json"]).assert();
    let v: serde_json::Value = serde_json::from_slice(&out.get_output().stdout).unwrap();
    let ids: Vec<&str> = v["checks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["id"].as_str().unwrap())
        .collect();
    assert_eq!(
        ids,
        ["os", "data_dir", "git", "local_model", "office", "daemon"]
    );
    let model = v["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "local_model")
        .unwrap();
    assert_eq!(model["status"], "warn");
    assert!(
        home.path().join("data").is_dir(),
        "data dir created on demand"
    );
    // git is present on dev machines and CI, so the only possible fail is absent here
    assert_eq!(v["ok"], true);
    out.success();
}

#[test]
fn doctor_fails_without_git() {
    let home = tempfile::tempdir().unwrap();
    let empty = tempfile::tempdir().unwrap();
    hearth(&home)
        .env("PATH", empty.path())
        .arg("doctor")
        .assert()
        .code(1)
        .stdout(contains("[FAIL] git"));
}

#[test]
fn status_without_daemon_exits_2() {
    let home = tempfile::tempdir().unwrap();
    hearth(&home)
        .arg("status")
        .assert()
        .code(2)
        .stdout(contains("hearthd"));
}

#[test]
fn status_with_daemon() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let addr = rt.block_on(async {
        let l = hearthd::bind("127.0.0.1:0".parse().unwrap()).await.unwrap();
        let a = l.local_addr().unwrap();
        tokio::spawn(hearthd::serve(l, std::future::pending()));
        a
    });
    let home = tempfile::tempdir().unwrap();
    hearth(&home)
        .env("HEARTH_DAEMON", format!("http://{addr}"))
        .arg("status")
        .assert()
        .success()
        .stdout(contains(hearth_core::VERSION))
        .stdout(contains("uptime"));
    drop(rt);
}
