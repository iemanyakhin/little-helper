//! cli-office scenarios: `lh office diff|apply|undo|history` on generated files over a temp
//! `LH_HOME` (no daemon needed).

use assert_cmd::Command;
use predicates::prelude::PredicateBooleanExt;
use predicates::str::contains;

struct Env {
    home: tempfile::TempDir,
    file: std::path::PathBuf,
}

impl Env {
    fn new() -> Env {
        let home = tempfile::tempdir().unwrap();
        let dir = std::fs::canonicalize(home.path()).unwrap().join("docs");
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("Бюджет.xlsx");
        lh_office::fixtures_rich::xlsx_budget(&file).unwrap();
        Env { home, file }
    }

    fn lh(&self) -> Command {
        let mut c = Command::cargo_bin("lh").unwrap();
        c.env("LH_HOME", self.home.path())
            .env("LH_LANG", "en")
            .env("LH_DAEMON", "http://127.0.0.1:9");
        c
    }
}

const OPS: &str = r#"[{"op":"set_cell","cell":"Бюджет!C4","value":1800}]"#;

#[test]
fn office_apply_and_undo_from_the_cli() {
    let e = Env::new();
    let original = std::fs::read(&e.file).unwrap();
    // diff writes nothing
    e.lh()
        .args(["office", "diff"])
        .arg(&e.file)
        .arg(OPS)
        .assert()
        .success()
        .stdout(
            contains("Бюджет!C4")
                .and(contains("1500"))
                .and(contains("1800")),
        );
    assert_eq!(std::fs::read(&e.file).unwrap(), original);
    // apply needs confirmation when not interactive
    e.lh()
        .args(["office", "apply"])
        .arg(&e.file)
        .arg(OPS)
        .assert()
        .failure()
        .stderr(contains("--yes"));
    assert_eq!(std::fs::read(&e.file).unwrap(), original);
    e.lh()
        .args(["office", "apply", "--yes"])
        .arg(&e.file)
        .arg(OPS)
        .assert()
        .success()
        .stdout(contains("Done: 1 change(s). Undo: lh office undo "));
    assert_ne!(std::fs::read(&e.file).unwrap(), original);
    e.lh()
        .args(["office", "history"])
        .assert()
        .success()
        .stdout(contains("Бюджет.xlsx"));
    e.lh()
        .args(["office", "undo"])
        .arg(&e.file)
        .assert()
        .success()
        .stdout(contains("Restored"));
    assert_eq!(std::fs::read(&e.file).unwrap(), original);
    e.lh()
        .args(["office", "undo"])
        .arg(&e.file)
        .assert()
        .failure()
        .stderr(contains("no edit"));
}

#[test]
fn office_cli_refuses_invalid_operations() {
    let e = Env::new();
    e.lh()
        .args(["office", "apply", "--yes"])
        .arg(&e.file)
        .arg(r#"{"ops":[{"op":"add_paragraph","after":1,"text":"x"}]}"#)
        .assert()
        .failure()
        .stderr(contains("does not apply to xlsx"));
    e.lh()
        .args(["office", "diff"])
        .arg(&e.file)
        .arg(r#"[{"op":"set_cel","cell":"A1"}]"#)
        .assert()
        .failure()
        .stderr(contains("operation 1"));
}
