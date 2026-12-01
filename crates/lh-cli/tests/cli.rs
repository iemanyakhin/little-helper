use assert_cmd::Command;
use predicates::str::contains;

/// An address where nothing listens (bound then dropped).
fn dead_url() -> String {
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let a = l.local_addr().unwrap();
    drop(l);
    format!("http://{a}")
}

fn lh(home: &tempfile::TempDir) -> Command {
    let mut c = Command::cargo_bin("lh").unwrap();
    c.env("LH_HOME", home.path())
        .env("LH_OLLAMA_URL", dead_url())
        .env("LH_DAEMON", dead_url());
    c
}

#[test]
fn version() {
    let out = Command::cargo_bin("lh")
        .unwrap()
        .arg("--version")
        .assert()
        .success();
    let s = String::from_utf8(out.get_output().stdout.clone()).unwrap();
    assert_eq!(s.trim(), format!("lh {}", env!("CARGO_PKG_VERSION")));
}

#[test]
fn doctor_json_has_all_checks_and_warns_without_model_server() {
    let home = tempfile::tempdir().unwrap();
    let out = lh(&home).args(["doctor", "--json"]).assert();
    let v: serde_json::Value = serde_json::from_slice(&out.get_output().stdout).unwrap();
    let ids: Vec<&str> = v["checks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["id"].as_str().unwrap())
        .collect();
    assert_eq!(
        ids,
        [
            "os",
            "data_dir",
            "git",
            "local_model",
            "office",
            "sandbox",
            "daemon",
            "service"
        ]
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

/// cli-doctor "Models listed": a fake Ollama `/api/tags` answers with two models.
#[test]
fn models_listed() {
    use std::io::{Read, Write};
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    std::thread::spawn(move || {
        for s in l.incoming() {
            let Ok(mut s) = s else { return };
            let mut buf = [0u8; 4096];
            let _ = s.read(&mut buf);
            let body = r#"{"models":[{"name":"qwen3.5:4b"},{"name":"llama3:8b"}]}"#;
            let _ = write!(
                s,
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    let home = tempfile::tempdir().unwrap();
    let out = lh(&home)
        .env("LH_OLLAMA_URL", &url)
        .args(["doctor", "--json"])
        .assert();
    let v: serde_json::Value = serde_json::from_slice(&out.get_output().stdout).unwrap();
    let c = v["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "local_model")
        .unwrap()
        .clone();
    assert_eq!(c["status"], "ok", "{c}");
    let msg = c["message"].as_str().unwrap();
    assert!(
        msg.contains("qwen3.5:4b") && msg.contains("llama3:8b"),
        "{msg}"
    );
}

/// cli-doctor "Sandbox check": `sandbox` comes after `office` and before `daemon`.
#[test]
fn sandbox_check() {
    let home = tempfile::tempdir().unwrap();
    let out = lh(&home).args(["doctor", "--json"]).assert();
    let v: serde_json::Value = serde_json::from_slice(&out.get_output().stdout).unwrap();
    let ids: Vec<&str> = v["checks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["id"].as_str().unwrap())
        .collect();
    let pos = |id: &str| ids.iter().position(|i| *i == id).unwrap();
    assert_eq!(pos("sandbox"), pos("office") + 1, "{ids:?}");
    assert_eq!(pos("daemon"), pos("sandbox") + 1, "{ids:?}");
}

/// service-autostart "Doctor without service": with `LH_HOME` the service directory is
/// `$LH_HOME/service`, empty here, so the check warns and points to `lh service install`.
#[test]
fn doctor_without_service() {
    let home = tempfile::tempdir().unwrap();
    let out = lh(&home).args(["doctor", "--json"]).assert();
    let v: serde_json::Value = serde_json::from_slice(&out.get_output().stdout).unwrap();
    let c = v["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "service")
        .expect("service check")
        .clone();
    assert_eq!(c["status"], "warn", "{c}");
    assert!(
        c["message"]
            .as_str()
            .unwrap()
            .contains("lh service install"),
        "{c}"
    );
    assert!(!home.path().join("service").exists());
}

/// service-autostart "Not installed", through the binary.
#[test]
fn service_status_not_installed() {
    let home = tempfile::tempdir().unwrap();
    lh(&home)
        .args(["service", "status"])
        .assert()
        .success()
        .stdout(contains("not installed"))
        .stdout(contains("lh service install"));
}

/// `lh service install --lhd <missing>` fails naming the path and writes nothing.
#[test]
fn service_install_missing_lhd_writes_nothing() {
    let home = tempfile::tempdir().unwrap();
    let missing = home.path().join("nope/lhd");
    lh(&home)
        .args(["service", "install", "--lhd"])
        .arg(&missing)
        .assert()
        .failure()
        .stderr(contains(missing.display().to_string()));
    assert!(!home.path().join("service").exists());
}

/// platform-sandbox "Availability probe": `ok` with the mechanism name, or `warn` with what to
/// install.
#[test]
fn availability_probe() {
    let home = tempfile::tempdir().unwrap();
    let out = lh(&home).args(["doctor", "--json"]).assert();
    let v: serde_json::Value = serde_json::from_slice(&out.get_output().stdout).unwrap();
    let c = v["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "sandbox")
        .expect("sandbox check")
        .clone();
    let msg = c["message"].as_str().unwrap();
    if cfg!(target_os = "macos") {
        assert_eq!(c["status"], "ok", "{c}");
        assert!(msg.contains("Seatbelt"), "{msg}");
    } else if c["status"] == "ok" {
        assert!(msg.contains("bubblewrap"), "{msg}");
    } else {
        assert_eq!(c["status"], "warn", "{c}");
        assert!(msg.contains("bwrap"), "{msg}");
    }
}

#[test]
fn doctor_fails_without_git() {
    let home = tempfile::tempdir().unwrap();
    let empty = tempfile::tempdir().unwrap();
    lh(&home)
        .env("PATH", empty.path())
        .arg("doctor")
        .assert()
        .code(1)
        .stdout(contains("[FAIL] git"));
}

#[test]
fn status_without_daemon_exits_2() {
    let home = tempfile::tempdir().unwrap();
    lh(&home)
        .arg("status")
        .assert()
        .code(2)
        .stdout(contains("lhd"));
}

#[test]
fn status_with_daemon() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let home = tempfile::tempdir().unwrap();
    let addr = rt.block_on(async {
        let models = lh_models::Client::new(
            lh_models::Registry::presets(),
            std::sync::Arc::new(lh_platform::secrets::MemoryStore::new()),
        );
        let d = lhd::Daemon::open(lhd::Options::new(
            home.path().join("data"),
            home.path().join("config"),
            std::sync::Arc::new(models),
        ))
        .unwrap();
        let l = lhd::bind("127.0.0.1:0".parse().unwrap()).await.unwrap();
        let a = l.local_addr().unwrap();
        tokio::spawn(lhd::serve(l, d.router(), std::future::pending()));
        a
    });
    lh(&home)
        .env("LH_DAEMON", format!("http://{addr}"))
        .arg("status")
        .assert()
        .success()
        .stdout(contains(lh_core::VERSION))
        .stdout(contains("uptime"));
    drop(rt);
}
