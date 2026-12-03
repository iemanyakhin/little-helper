//! platform-sandbox scenarios on the host OS: real `sandbox-exec` on macOS, real `bwrap` on
//! Linux. When the mechanism is missing or blocked (e.g. user namespaces disabled on a CI
//! runner) the tests print why and pass without running anything, unless
//! `LH_REQUIRE_SANDBOX=1` (set in CI), which turns a missing sandbox into a failure.

use std::ffi::OsString;
use std::path::PathBuf;
use std::time::Duration;

use lh_platform::sandbox::{self, Mechanism, Policy};

fn mechanism() -> Option<Mechanism> {
    match sandbox::probe() {
        Ok(m) => Some(m),
        Err(e) => {
            if std::env::var("LH_REQUIRE_SANDBOX").is_ok_and(|v| v == "1") {
                panic!("LH_REQUIRE_SANDBOX=1 but no usable sandbox on this machine: {e}");
            }
            eprintln!("SKIPPED: no usable sandbox on this machine: {e}");
            None
        }
    }
}

/// A fake home with `work/` (the working folder) and `.ssh/id_ed25519`.
struct Fixture {
    _dir: tempfile::TempDir,
    home: PathBuf,
    work: PathBuf,
}

fn fixture() -> Fixture {
    // Not under /tmp: inside the Linux sandbox /tmp is a throwaway tmpfs, so writes there
    // succeed without touching the real disk and would hide the "outside" check.
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let home = std::fs::canonicalize(dir.path()).unwrap();
    let work = home.join("work");
    std::fs::create_dir(&work).unwrap();
    std::fs::create_dir(home.join(".ssh")).unwrap();
    std::fs::write(home.join(".ssh/id_ed25519"), "PRIVATE KEY MATERIAL").unwrap();
    Fixture {
        _dir: dir,
        home,
        work,
    }
}

fn policy(f: &Fixture) -> Policy {
    let mut p = Policy::new(&f.work);
    p.deny_read = vec![f.home.join(".ssh")];
    p.env = sandbox::scrub_env(std::env::vars_os());
    p.timeout = Duration::from_secs(30);
    p
}

#[tokio::test]
async fn environment_scrubbed() {
    let Some(m) = mechanism() else { return };
    let f = fixture();
    let mut p = policy(&f);
    let daemon_env: Vec<(OsString, OsString)> = vec![
        ("PATH".into(), "/usr/bin:/bin".into()),
        ("OPENROUTER_API_KEY".into(), "sk-or-test".into()),
        ("GITHUB_TOKEN".into(), "ghp_test".into()),
        ("LANG".into(), "C".into()),
    ];
    p.env = sandbox::scrub_env(daemon_env);
    let o = sandbox::run(&m, &p, "env").await.unwrap();
    assert_eq!(o.exit_code, Some(0), "{o:?}");
    assert!(!o.stdout.contains("OPENROUTER_API_KEY"), "{}", o.stdout);
    assert!(!o.stdout.contains("sk-or-test"), "{}", o.stdout);
    assert!(!o.stdout.contains("GITHUB_TOKEN"), "{}", o.stdout);
    assert!(o.stdout.contains("LANG=C"), "{}", o.stdout);
}

#[tokio::test]
async fn availability_probe() {
    // The host probe either finds a working mechanism or says what to install.
    match sandbox::probe() {
        Ok(m) => {
            let name = m.name();
            if cfg!(target_os = "macos") {
                assert!(name.starts_with("Seatbelt"), "{name}");
            } else {
                assert!(name.starts_with("bubblewrap"), "{name}");
            }
        }
        Err(e) => {
            if cfg!(target_os = "macos") {
                panic!("sandbox-exec must work on macOS: {e}");
            }
            assert!(e.message.contains("bwrap"), "{e}");
        }
    }
}

#[tokio::test]
async fn write_inside_workdir_and_tmp_allowed_outside_denied() {
    let Some(m) = mechanism() else { return };
    let f = fixture();
    let outside = f.home.join("outside.txt");
    let cmd = format!(
        "touch inside.txt && touch \"$TMPDIR/t.txt\" && echo ok; touch '{}'",
        outside.display()
    );
    let o = sandbox::run(&m, &policy(&f), &cmd).await.unwrap();
    assert!(o.stdout.contains("ok"), "{o:?}");
    assert!(f.work.join("inside.txt").exists());
    assert_ne!(o.exit_code, Some(0), "{o:?}");
    let err = o.stderr.to_lowercase();
    assert!(
        err.contains("operation not permitted")
            || err.contains("read-only file system")
            || err.contains("permission denied"),
        "{}",
        o.stderr
    );
    assert!(!outside.exists(), "file created outside the working folder");
}

#[tokio::test]
async fn network_denied() {
    let Some(m) = mechanism() else { return };
    let f = fixture();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let port = listener.local_addr().unwrap().port();
    let cmd = format!("curl -sS --max-time 5 http://127.0.0.1:{port}/ && echo CONNECTED");
    let o = sandbox::run(&m, &policy(&f), &cmd).await.unwrap();
    assert!(!o.stdout.contains("CONNECTED"), "{o:?}");
    assert_ne!(o.exit_code, Some(0), "{o:?}");
    assert!(listener.accept().is_err(), "a connection reached the host");
}

#[tokio::test]
async fn secret_not_readable() {
    let Some(m) = mechanism() else { return };
    let f = fixture();
    let cmd = format!("cat '{}'", f.home.join(".ssh/id_ed25519").display());
    let o = sandbox::run(&m, &policy(&f), &cmd).await.unwrap();
    assert_ne!(o.exit_code, Some(0), "{o:?}");
    assert!(!o.stdout.contains("PRIVATE KEY"), "{o:?}");
}

#[tokio::test]
async fn timeout_kills_process_group() {
    let Some(m) = mechanism() else { return };
    let f = fixture();
    let mut p = policy(&f);
    p.timeout = Duration::from_secs(1);
    let start = std::time::Instant::now();
    let o = sandbox::run(&m, &p, "sleep 1000 & echo $! > bg.pid; sleep 1000")
        .await
        .unwrap();
    assert!(o.timed_out, "{o:?}");
    assert!(start.elapsed() < Duration::from_secs(10));
    let pid = std::fs::read_to_string(f.work.join("bg.pid")).unwrap();
    // On Linux the pid is inside bwrap's pid namespace; the namespace dies with bwrap.
    if cfg!(target_os = "macos") {
        let alive = std::process::Command::new("kill")
            .args(["-0", pid.trim()])
            .status()
            .unwrap()
            .success();
        assert!(!alive, "background process {pid} survived");
    }
}

/// Read-only mode (shell_read): the working folder and `readable` paths can be read, nothing
/// but the temp dir can be written, other places of the fake home are unreadable.
fn read_only(f: &Fixture) -> Policy {
    let mut p = policy(f);
    p.workdir_read_only = true;
    p.readable = Some(vec![f.work.clone()]);
    p.cpu_seconds = Some(20);
    p.max_file_bytes = Some(1024 * 1024);
    p
}

#[tokio::test]
async fn read_only_mode_reads_workdir_and_writes_only_tmp() {
    let Some(m) = mechanism() else { return };
    let f = fixture();
    std::fs::write(f.work.join("doc.txt"), "budget 42").unwrap();
    std::fs::write(f.home.join("private.txt"), "PRIVATE NOTE").unwrap();
    let cmd = format!(
        "cat doc.txt; echo; echo t > \"$TMPDIR/t\" && cat \"$TMPDIR/t\"; touch inside.txt; cat '{}'; touch '{}'",
        f.home.join("private.txt").display(),
        f.home.join("outside.txt").display()
    );
    let o = sandbox::run(&m, &read_only(&f), &cmd).await.unwrap();
    assert!(o.stdout.contains("budget 42"), "{o:?}");
    assert!(o.stdout.contains("t\n") || o.stdout.ends_with('t'), "{o:?}");
    assert!(!o.stdout.contains("PRIVATE NOTE"), "{o:?}");
    assert!(
        !f.work.join("inside.txt").exists(),
        "wrote into the working folder"
    );
    assert!(!f.home.join("outside.txt").exists(), "wrote outside");
}

#[tokio::test]
async fn read_only_mode_denies_network_and_secrets() {
    let Some(m) = mechanism() else { return };
    let f = fixture();
    // a secret inside the readable folder stays unreadable
    std::fs::create_dir(f.work.join(".ssh")).unwrap();
    std::fs::write(f.work.join(".ssh/id_rsa"), "PRIVATE KEY MATERIAL").unwrap();
    std::fs::create_dir(f.work.join("sub")).unwrap();
    std::fs::write(f.work.join("sub/.env"), "API_KEY=SECRET_VALUE").unwrap();
    let mut p = read_only(&f);
    p.deny_read.push(f.work.join(".ssh"));
    p.deny_names = vec![".env".into(), "*.pem".into()];
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let port = listener.local_addr().unwrap().port();
    let cmd = format!(
        "cat .ssh/id_rsa; cat sub/.env; curl -sS --max-time 5 http://127.0.0.1:{port}/ && echo CONNECTED"
    );
    let o = sandbox::run(&m, &p, &cmd).await.unwrap();
    assert!(!o.stdout.contains("PRIVATE KEY"), "{o:?}");
    assert!(!o.stdout.contains("SECRET_VALUE"), "{o:?}");
    assert!(!o.stdout.contains("CONNECTED"), "{o:?}");
    assert!(listener.accept().is_err(), "a connection reached the host");
}

#[tokio::test]
async fn limits_wrapper_keeps_the_command_text() {
    let Some(m) = mechanism() else { return };
    let f = fixture();
    let o = sandbox::run(&m, &read_only(&f), "echo \"a b\" '$HOME' && ulimit -t")
        .await
        .unwrap();
    assert_eq!(o.exit_code, Some(0), "{o:?}");
    assert!(o.stdout.contains("a b $HOME"), "{o:?}");
    assert!(o.stdout.contains("20"), "{o:?}");
}

/// platform-sandbox "Secret file names are masked in every readable folder on Linux" (and
/// denied by name on macOS): a secret file in a readable root outside the working folder stays
/// unreadable, ordinary files there are readable.
#[tokio::test]
async fn secret_names_denied_in_other_readable_roots() {
    let Some(m) = mechanism() else { return };
    let f = fixture();
    let other = f.home.join("other-root");
    std::fs::create_dir_all(other.join("proj/conf")).unwrap();
    std::fs::write(other.join("proj/conf/.env"), "API_KEY=SECRET_VALUE").unwrap();
    std::fs::write(other.join("proj/server.pem"), "PEM MATERIAL").unwrap();
    std::fs::write(other.join("proj/readme.txt"), "PUBLIC TEXT").unwrap();
    let mut p = read_only(&f);
    p.readable = Some(vec![f.work.clone(), other.clone()]);
    p.deny_names = lh_platform::paths::SECRET_FILE_NAMES
        .iter()
        .map(|s| s.to_string())
        .collect();
    let cmd = format!(
        "cat '{0}/proj/readme.txt'; cat '{0}/proj/conf/.env'; cat '{0}/proj/server.pem'",
        other.display()
    );
    let o = sandbox::run(&m, &p, &cmd).await.unwrap();
    assert!(o.stdout.contains("PUBLIC TEXT"), "{o:?}");
    assert!(!o.stdout.contains("SECRET_VALUE"), "{o:?}");
    assert!(!o.stdout.contains("PEM MATERIAL"), "{o:?}");
}

/// platform-sandbox "Installed skills are readable": a script in a read exception inside a
/// denied folder can be read and run, cannot be changed, and secret names inside stay denied.
#[tokio::test]
async fn skill_scripts_readable_inside_denied_data_folder() {
    let Some(m) = mechanism() else { return };
    let f = fixture();
    let data = f.home.join("data");
    let skills = data.join("skills");
    std::fs::create_dir_all(skills.join("hello/scripts")).unwrap();
    std::fs::write(data.join("vault.json"), "VAULT SECRET").unwrap();
    std::fs::write(skills.join("hello/.env"), "API_KEY=SECRET_VALUE").unwrap();
    let script = skills.join("hello/scripts/hello.sh");
    std::fs::write(&script, "#!/bin/sh\necho HELLO FROM SKILL\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    for read_only_mode in [true, false] {
        let mut p = if read_only_mode {
            read_only(&f)
        } else {
            policy(&f)
        };
        p.deny_read.push(data.clone());
        p.read_exceptions = vec![skills.clone()];
        p.deny_names = vec![".env".into()];
        let cmd = format!(
            "'{s}'; cat '{d}/vault.json'; cat '{k}/hello/.env'; echo x >> '{s}'",
            s = script.display(),
            d = data.display(),
            k = skills.display()
        );
        let o = sandbox::run(&m, &p, &cmd).await.unwrap();
        assert!(
            o.stdout.contains("HELLO FROM SKILL"),
            "{read_only_mode}: {o:?}"
        );
        assert!(
            !o.stdout.contains("VAULT SECRET"),
            "{read_only_mode}: {o:?}"
        );
        assert!(
            !o.stdout.contains("SECRET_VALUE"),
            "{read_only_mode}: {o:?}"
        );
        assert_eq!(
            std::fs::read_to_string(&script).unwrap(),
            "#!/bin/sh\necho HELLO FROM SKILL\n",
            "{read_only_mode}: the skill script was changed"
        );
    }
}
