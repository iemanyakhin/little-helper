use assert_cmd::Command;
use predicates::str::contains;

#[test]
fn non_loopback_listen_refused() {
    Command::cargo_bin("hearthd")
        .unwrap()
        .args(["--listen", "0.0.0.0:38470"])
        .assert()
        .failure()
        .stderr(contains("authentication"));
}
