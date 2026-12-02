//! Git for project folders: status, the first commit of a new project, cloning template
//! repositories. Git runs without prompts, hooks or signing; the user's own identity is used
//! when configured, otherwise `Little Helper <little-helper@localhost>`.

use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use lh_proto::workspaces::GitStatus;

use crate::{Error, Result};

/// Longest git run (clone included).
pub const TIMEOUT: Duration = Duration::from_secs(120);

const FALLBACK_NAME: &str = "Little Helper";
const FALLBACK_EMAIL: &str = "little-helper@localhost";

fn base(dir: &Path) -> Command {
    let mut c = Command::new("git");
    c.current_dir(dir)
        .args([
            "-c",
            "commit.gpgsign=false",
            "-c",
            "core.hooksPath=/dev/null",
        ])
        .args(["-c", "core.quotepath=false"])
        .env("GIT_TERMINAL_PROMPT", "0")
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if std::env::var_os("GIT_SSH_COMMAND").is_none() {
        c.env("GIT_SSH_COMMAND", "ssh -o BatchMode=yes");
    }
    c
}

/// Run a command with [`TIMEOUT`]; stdout on success, stderr as the error.
pub fn run_with_timeout(mut c: Command, timeout: Duration) -> std::result::Result<String, String> {
    let mut child = c.spawn().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            "not found on PATH".to_string()
        } else {
            e.to_string()
        }
    })?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if start.elapsed() > timeout => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("timed out after {timeout:?}"));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
            Err(e) => return Err(e.to_string()),
        }
    }
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    if out.status.success() {
        Ok(stdout)
    } else {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        Err(if err.is_empty() { stdout } else { err })
    }
}

fn git(dir: &Path, args: &[&str]) -> std::result::Result<String, String> {
    let mut c = base(dir);
    c.args(args);
    run_with_timeout(c, TIMEOUT)
}

/// Whether git is installed.
pub fn available() -> bool {
    git(Path::new("."), &["--version"]).is_ok()
}

/// `dir` is the top of a git work tree.
pub fn is_repo(dir: &Path) -> bool {
    dir.join(".git").exists()
}

/// `git init` + `git add -A` + commit. `Ok(false)` when git is not installed.
pub fn init_and_commit(dir: &Path, message: &str) -> Result<bool> {
    if !available() {
        tracing::warn!("git not found: project created without a repository");
        return Ok(false);
    }
    git(dir, &["init", "-q"]).map_err(Error::Git)?;
    // keep the user's default branch setting; name the branch only when git would say master
    // without one configured
    if git(dir, &["config", "--get", "init.defaultBranch"]).is_err() {
        let _ = git(dir, &["symbolic-ref", "HEAD", "refs/heads/main"]);
    }
    git(dir, &["add", "-A"]).map_err(Error::Git)?;
    let mut args: Vec<String> = Vec::new();
    if git(dir, &["config", "--get", "user.name"]).is_err() {
        args.extend(["-c".into(), format!("user.name={FALLBACK_NAME}")]);
    }
    if git(dir, &["config", "--get", "user.email"]).is_err() {
        args.extend(["-c".into(), format!("user.email={FALLBACK_EMAIL}")]);
    }
    args.extend(["commit", "-q", "--no-verify", "-m", message].map(String::from));
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    git(dir, &refs).map_err(Error::Git)?;
    Ok(true)
}

/// Remote URL without credentials.
pub fn redact(url: &str) -> String {
    let Some((scheme, rest)) = url.split_once("://") else {
        return url.to_string();
    };
    let (authority, path) = match rest.find('/') {
        Some(i) => rest.split_at(i),
        None => (rest, ""),
    };
    match authority.rsplit_once('@') {
        Some((_, host)) => format!("{scheme}://{host}{path}"),
        None => url.to_string(),
    }
}

/// Git state of `dir` (no repository: `repo: false`).
pub fn status(dir: &Path) -> GitStatus {
    if !is_repo(dir) {
        return GitStatus::default();
    }
    let porcelain = git(dir, &["status", "--porcelain=v1", "-z"]).unwrap_or_default();
    let changed = porcelain.split('\0').filter(|l| !l.is_empty()).count() as u32;
    let branch = git(dir, &["symbolic-ref", "--short", "-q", "HEAD"])
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let remote = git(dir, &["remote", "get-url", "origin"])
        .ok()
        .map(|s| redact(s.trim()))
        .filter(|s| !s.is_empty());
    let last_commit = git(dir, &["log", "-1", "--format=%s"])
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    GitStatus {
        repo: true,
        branch,
        clean: changed == 0,
        changed,
        remote,
        last_commit,
    }
}

/// Shallow clone of `url` into `dest` (which must not exist). Checkout runs no hooks.
pub fn clone(url: &str, dest: &Path) -> Result<()> {
    let parent = dest
        .parent()
        .ok_or_else(|| Error::Invalid("bad clone destination".into()))?;
    std::fs::create_dir_all(parent).map_err(|e| crate::io(parent, e))?;
    let d = dest.to_string_lossy().into_owned();
    git(
        parent,
        &[
            "clone",
            "-q",
            "--depth",
            "1",
            "--no-recurse-submodules",
            "--",
            url,
            &d,
        ],
    )
    .map(|_| ())
    .map_err(|e| Error::Git(format!("cannot clone {}: {e}", redact(url))))
}

/// Tracked files of a repository (`git ls-files`), `None` when `dir` is not one.
pub fn tracked(dir: &Path) -> Option<Vec<String>> {
    if !is_repo(dir) {
        return None;
    }
    let out = git(
        dir,
        &[
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
        ],
    )
    .ok()?;
    Some(
        out.split('\0')
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remote_credentials_are_removed() {
        assert_eq!(
            redact("https://user:tok@github.com/a/b.git"),
            "https://github.com/a/b.git"
        );
        assert_eq!(
            redact("https://github.com/a/b.git"),
            "https://github.com/a/b.git"
        );
        assert_eq!(redact("git@github.com:a/b.git"), "git@github.com:a/b.git");
    }

    #[test]
    fn status_of_a_new_repo() {
        if !available() {
            return;
        }
        let t = tempfile::tempdir().unwrap();
        assert!(!status(t.path()).repo);
        std::fs::write(t.path().join("a.txt"), "x").unwrap();
        assert!(init_and_commit(t.path(), "first").unwrap());
        let s = status(t.path());
        assert!(s.repo && s.clean, "{s:?}");
        assert_eq!(s.last_commit.as_deref(), Some("first"));
        std::fs::write(t.path().join("b.txt"), "y").unwrap();
        let s = status(t.path());
        assert!(!s.clean);
        assert_eq!(s.changed, 1);
    }
}
