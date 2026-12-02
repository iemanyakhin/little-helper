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

/// Upper bound for the daemon to start or stop: generous so a loaded machine does not fail the
/// tests; a passing test returns as soon as the readiness signal appears.
const WAIT: std::time::Duration = std::time::Duration::from_secs(60);

/// A spawned `lhd` killed (and reaped) when dropped, so a failing or panicking test leaves no
/// orphan daemon behind.
struct Daemon(std::process::Child);

impl Daemon {
    fn spawn(cmd: &mut std::process::Command) -> Self {
        Daemon(cmd.spawn().unwrap())
    }
}

impl Drop for Daemon {
    fn drop(&mut self) {
        if self.0.try_wait().ok().flatten().is_none() {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}

/// Poll `ready` every 50 ms until it holds; panics with `what` after [`WAIT`] or when the daemon
/// exits first.
fn wait_for(daemon: &mut Daemon, what: &str, mut ready: impl FnMut() -> bool) {
    let start = std::time::Instant::now();
    while !ready() {
        if let Some(status) = daemon.0.try_wait().unwrap() {
            panic!("lhd exited ({status}) before: {what}");
        }
        assert!(start.elapsed() < WAIT, "timed out waiting for: {what}");
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

fn free_port() -> u16 {
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    l.local_addr().unwrap().port()
}

#[cfg(unix)]
#[test]
fn sigterm_shuts_down_gracefully() {
    let home = tempfile::tempdir().unwrap();
    let port = free_port();
    let log = home.path().join("lhd.log");
    let mut d = Daemon::spawn(
        std::process::Command::new(assert_cmd::cargo::cargo_bin("lhd"))
            .args(["--listen", &format!("127.0.0.1:{port}")])
            .arg("--log-file")
            .arg(&log)
            .env("LH_HOME", home.path())
            .env("LH_SECRET_STORE", "memory"),
    );
    // Wait for this daemon's own "listening" line (logged after the signal handlers are
    // installed), not for any listener on the port: a port from `free_port` can be taken by
    // another test's daemon, and connecting to it would send SIGTERM to ours mid-startup.
    wait_for(&mut d, "lhd listening", || {
        std::fs::read_to_string(&log).is_ok_and(|t| t.contains("lhd listening"))
    });
    let ok = std::process::Command::new("kill")
        .args(["-TERM", &d.0.id().to_string()])
        .status()
        .unwrap();
    assert!(ok.success());
    let start = std::time::Instant::now();
    loop {
        if let Some(status) = d.0.try_wait().unwrap() {
            assert!(status.success(), "exit status {status:?}");
            break;
        }
        assert!(start.elapsed() < WAIT, "lhd ignored SIGTERM");
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

/// `lhd --log-file` writes its log (no ANSI colors) to the file instead of stderr.
#[test]
fn log_file_option_writes_log() {
    let home = tempfile::tempdir().unwrap();
    let log = home.path().join("logs/lhd.log");
    let port = free_port();
    let mut d = Daemon::spawn(
        std::process::Command::new(assert_cmd::cargo::cargo_bin("lhd"))
            .args(["--listen", &format!("127.0.0.1:{port}"), "--log-file"])
            .arg(&log)
            .env("LH_HOME", home.path())
            .env("LH_SECRET_STORE", "memory")
            .env("LH_LOG", "info"),
    );
    wait_for(&mut d, "'lhd listening' in the log file", || {
        std::fs::read_to_string(&log)
            .unwrap_or_default()
            .contains("lhd listening")
    });
    drop(d);
    assert!(!std::fs::read_to_string(&log).unwrap().contains('\x1b'));
}
