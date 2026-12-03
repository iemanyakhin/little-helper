//! Signing scripts for development builds (spec: dev-signing).
//!
//! The scripts live in `scripts/`. Tests that need a signing identity use the real
//! "Little Helper Dev" identity when it exists (created once by the user with
//! `scripts/dev-cert.sh`) and are skipped otherwise. With `LH_TEST_TEMP_KEYCHAIN=1` they instead
//! create a throwaway keychain with a known password (no dialogs, the login keychain is not
//! touched); it is put on the user keychain search list only while signing, because codesign
//! finds identities only there, and the previous search list is restored afterwards.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::Mutex;

const IDENTITY: &str = "Little Helper Dev";

/// Serializes tests that change the keychain search list.
static SEARCH_LIST: Mutex<()> = Mutex::new(());

fn script(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../scripts")
        .join(name)
}

fn run(cmd: &mut Command) -> Output {
    let out = cmd.output().expect("run script");
    eprintln!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    out
}

fn text(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

fn find_identity(keychain: Option<&Path>) -> String {
    let mut c = Command::new("security");
    c.args(["find-identity", "-p", "codesigning"]);
    if let Some(k) = keychain {
        c.arg(k);
    }
    String::from_utf8_lossy(&c.output().unwrap().stdout).into_owned()
}

/// Where the identity comes from in this run.
enum Keychain {
    /// The user's real identity in the login keychain.
    Real,
    /// A throwaway keychain with identity `name`.
    Temp {
        _dir: tempfile::TempDir,
        path: PathBuf,
        name: String,
    },
}

const TEMP_PASSWORD: &str = "lh-test-keychain";

impl Keychain {
    /// `None` (test skipped) when not on macOS, or no real identity and no opt-in.
    fn get() -> Option<Keychain> {
        if !cfg!(target_os = "macos") {
            eprintln!("skipped: macOS only");
            return None;
        }
        if find_identity(None).contains(&format!("\"{IDENTITY}\"")) {
            return Some(Keychain::Real);
        }
        if std::env::var("LH_TEST_TEMP_KEYCHAIN").as_deref() != Ok("1") {
            eprintln!(
                "skipped: no \"{IDENTITY}\" identity (run scripts/dev-cert.sh, or set LH_TEST_TEMP_KEYCHAIN=1)"
            );
            return None;
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("lh-test.keychain-db");
        for args in [
            vec!["create-keychain", "-p", TEMP_PASSWORD],
            vec!["set-keychain-settings"],
            vec!["unlock-keychain", "-p", TEMP_PASSWORD],
        ] {
            let ok = Command::new("security")
                .args(&args)
                .arg(&path)
                .status()
                .unwrap()
                .success();
            assert!(ok, "security {args:?}");
        }
        Some(Keychain::Temp {
            _dir: dir,
            path,
            name: format!("Little Helper Dev Test {}", std::process::id()),
        })
    }

    fn env(&self, c: &mut Command) {
        if let Keychain::Temp { path, name, .. } = self {
            c.env("LH_DEV_KEYCHAIN", path)
                .env("LH_DEV_KEYCHAIN_PASSWORD", TEMP_PASSWORD)
                .env("LH_DEV_IDENTITY", name);
        }
    }

    fn path(&self) -> Option<&Path> {
        match self {
            Keychain::Real => None,
            Keychain::Temp { path, .. } => Some(path),
        }
    }

    fn dev_cert(&self) -> Output {
        let mut c = Command::new(script("dev-cert.sh"));
        self.env(&mut c);
        run(&mut c)
    }

    /// Run `dev-sign.sh` on `bins`; a temp keychain is on the search list only meanwhile.
    fn dev_sign(&self, bins: &[&Path]) -> Output {
        let mut c = Command::new(script("dev-sign.sh"));
        c.args(bins);
        self.env(&mut c);
        match self.path() {
            None => run(&mut c),
            Some(k) => {
                let _g = SEARCH_LIST.lock().unwrap_or_else(|e| e.into_inner());
                let _restore = SearchList::add(k);
                run(&mut c)
            }
        }
    }
}

impl Drop for Keychain {
    fn drop(&mut self) {
        if let Keychain::Temp { path, .. } = self {
            let _ = Command::new("security")
                .arg("delete-keychain")
                .arg(&*path)
                .status();
        }
    }
}

/// Adds a keychain to the user search list and restores the previous list on drop.
struct SearchList(Vec<String>);

impl SearchList {
    fn current() -> Vec<String> {
        let out = Command::new("security")
            .args(["list-keychains", "-d", "user"])
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .map(|l| l.trim().trim_matches('"').to_string())
            .filter(|l| !l.is_empty())
            .collect()
    }

    fn set(list: &[String]) {
        let ok = Command::new("security")
            .args(["list-keychains", "-d", "user", "-s"])
            .args(list)
            .status()
            .unwrap()
            .success();
        assert!(ok, "restore keychain search list");
    }

    fn add(k: &Path) -> SearchList {
        let before = SearchList::current();
        let mut with = before.clone();
        with.push(k.display().to_string());
        SearchList::set(&with);
        SearchList(before)
    }
}

impl Drop for SearchList {
    fn drop(&mut self) {
        SearchList::set(&self.0);
    }
}

fn designated_requirement(bin: &Path) -> String {
    let out = Command::new("codesign")
        .args(["-d", "-r-"])
        .arg(bin)
        .output()
        .unwrap();
    let t = text(&out);
    t.lines()
        .find_map(|l| {
            l.trim()
                .trim_start_matches("# ")
                .strip_prefix("designated => ")
        })
        .unwrap_or_else(|| panic!("no designated requirement: {t}"))
        .to_string()
}

/// The created certificate is still valid `years` from now (spec: valid for 10 years).
fn valid_for_years(k: &Keychain, years: u64) {
    let Keychain::Temp { path, name, .. } = k else {
        return;
    };
    let pem = Command::new("security")
        .args(["find-certificate", "-p", "-c", name])
        .arg(path)
        .output()
        .unwrap();
    assert!(pem.status.success());
    let mut child = Command::new("/usr/bin/openssl")
        .args(["x509", "-noout", "-checkend"])
        .arg((years * 365 * 86_400).to_string())
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    use std::io::Write;
    child.stdin.take().unwrap().write_all(&pem.stdout).unwrap();
    assert!(
        child.wait().unwrap().success(),
        "certificate expires too early"
    );
}

/// dev-signing "Idempotent": with the identity present, `dev-cert.sh` reports it and changes
/// nothing (with a temp keychain it first creates the identity, then runs again).
#[test]
fn idempotent() {
    let Some(k) = Keychain::get() else { return };
    if let Keychain::Temp { .. } = k {
        let out = k.dev_cert();
        assert!(out.status.success(), "first run: {}", text(&out));
        valid_for_years(&k, 9);
    }
    let before = find_identity(k.path());
    let out = k.dev_cert();
    assert!(out.status.success(), "{}", text(&out));
    assert!(text(&out).contains("already exists"), "{}", text(&out));
    assert_eq!(find_identity(k.path()), before, "nothing changed");
}

/// dev-signing "Identity missing": `dev-sign.sh` exits non-zero and points to `dev-cert.sh`.
/// Only reads the keychain (an identity name that cannot exist).
#[test]
fn identity_missing() {
    let dir = tempfile::tempdir().unwrap();
    let bin = dir.path().join("lhd");
    std::fs::copy(env!("CARGO_BIN_EXE_lh"), &bin).unwrap();
    let before = std::fs::read(&bin).unwrap();
    let out = run(Command::new(script("dev-sign.sh")).arg(&bin).env(
        "LH_DEV_IDENTITY",
        format!("Little Helper Dev missing {}", std::process::id()),
    ));
    if cfg!(target_os = "macos") {
        assert!(!out.status.success());
        assert!(text(&out).contains("scripts/dev-cert.sh"), "{}", text(&out));
        assert_eq!(std::fs::read(&bin).unwrap(), before, "binary untouched");
    } else {
        assert!(out.status.success(), "nothing to sign on Linux");
        assert!(
            text(&out).contains("only needed on macOS"),
            "{}",
            text(&out)
        );
    }
}

/// dev-signing "Same designated requirement after rebuild": two different builds of `lhd` (here
/// two different binaries, both named `lhd`) signed by `dev-sign.sh` have the same designated
/// requirement, bound to the identifier and the certificate rather than the binary's hash.
#[test]
fn same_designated_requirement_after_rebuild() {
    let Some(k) = Keychain::get() else { return };
    if let Keychain::Temp { .. } = k {
        assert!(k.dev_cert().status.success());
    }
    let dir = tempfile::tempdir().unwrap();
    let first = dir.path().join("1/lhd");
    let second = dir.path().join("2/lhd");
    for (src, dst) in [
        (PathBuf::from(env!("CARGO_BIN_EXE_lh")), &first),
        (std::env::current_exe().unwrap(), &second),
    ] {
        std::fs::create_dir_all(dst.parent().unwrap()).unwrap();
        std::fs::copy(src, dst).unwrap();
    }
    assert_ne!(
        designated_requirement(&first),
        designated_requirement(&second),
        "ad-hoc requirements differ per binary"
    );
    let out = k.dev_sign(&[&first]);
    assert!(out.status.success(), "{}", text(&out));
    let out = k.dev_sign(&[&second]);
    assert!(out.status.success(), "{}", text(&out));
    let a = designated_requirement(&first);
    let b = designated_requirement(&second);
    assert_eq!(a, b);
    assert!(a.contains("identifier \"dev.littlehelper.lhd\""), "{a}");
    assert!(a.contains("certificate"), "{a}");
    let ok = Command::new("codesign")
        .args(["--verify", "--strict"])
        .arg(&second)
        .status()
        .unwrap()
        .success();
    assert!(ok, "signature verifies");
}
