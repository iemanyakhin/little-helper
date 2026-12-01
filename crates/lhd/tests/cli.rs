use assert_cmd::Command;
use predicates::str::contains;

#[test]
fn non_loopback_listen_refused() {
    Command::cargo_bin("lhd")
        .unwrap()
        .args(["--listen", "0.0.0.0:38470"])
        .assert()
        .failure()
        .stderr(contains("authentication"));
}

#[cfg(unix)]
#[test]
fn sigterm_shuts_down_gracefully() {
    use std::time::{Duration, Instant};
    let home = tempfile::tempdir().unwrap();
    let port = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap().port()
    };
    let mut child = std::process::Command::new(assert_cmd::cargo::cargo_bin("lhd"))
        .args(["--listen", &format!("127.0.0.1:{port}")])
        .env("LH_HOME", home.path())
        .env("LH_SECRET_STORE", "memory")
        .spawn()
        .unwrap();
    let start = Instant::now();
    while std::net::TcpStream::connect(("127.0.0.1", port)).is_err() {
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "lhd did not start"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    let ok = std::process::Command::new("kill")
        .args(["-TERM", &child.id().to_string()])
        .status()
        .unwrap();
    assert!(ok.success());
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            assert!(status.success(), "exit status {status:?}");
            break;
        }
        assert!(Instant::now() < deadline, "lhd ignored SIGTERM");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// `lhd --log-file` writes its log (no ANSI colors) to the file instead of stderr.
#[test]
fn log_file_option_writes_log() {
    use std::time::{Duration, Instant};
    let home = tempfile::tempdir().unwrap();
    let log = home.path().join("logs/lhd.log");
    let port = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap().port()
    };
    let mut child = std::process::Command::new(assert_cmd::cargo::cargo_bin("lhd"))
        .args(["--listen", &format!("127.0.0.1:{port}"), "--log-file"])
        .arg(&log)
        .env("LH_HOME", home.path())
        .env("LH_SECRET_STORE", "memory")
        .env("LH_LOG", "info")
        .spawn()
        .unwrap();
    let start = Instant::now();
    while !std::fs::read_to_string(&log)
        .unwrap_or_default()
        .contains("lhd listening")
    {
        if start.elapsed() > Duration::from_secs(10) {
            let _ = child.kill();
            panic!("no 'lhd listening' in {}", log.display());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let _ = child.kill();
    let _ = child.wait();
    assert!(!std::fs::read_to_string(&log).unwrap().contains('\x1b'));
}
