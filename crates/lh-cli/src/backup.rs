//! `lh backup status|now|remote set|remote clear` and `lh restore` through the daemon
//! (spec: git-backup "Backup CLI", "Restore").

use std::process::ExitCode;
use std::time::Duration;

use lh_client::{Daemon, Error as Failure};
use lh_proto::{BackupDone, BackupStatus, RestoreBackup, Restored, SetBackupRemote};

use crate::chat::report;
use crate::memory::read_line;

/// Base URL of the GitHub API (overridable for tests).
pub const GITHUB_API_ENV: &str = "LH_GITHUB_API";
const GITHUB_API: &str = "https://api.github.com";

/// A restore clones over the network: allow it time.
const RESTORE_TIMEOUT: Duration = Duration::from_secs(15 * 60);

fn run(d: &Daemon, r: Result<(), Failure>) -> ExitCode {
    match r {
        Ok(()) => ExitCode::SUCCESS,
        Err(f) => report(f, d.base()),
    }
}

/// `(owner, repo)` of a github.com remote in any of its URL forms.
pub fn github_repo(url: &str) -> Option<(String, String)> {
    let u = url.trim();
    let path = if let Some(rest) = u.strip_prefix("git@github.com:") {
        rest.to_string()
    } else {
        let parsed = reqwest::Url::parse(u).ok()?;
        if !parsed.host_str().is_some_and(|h| {
            h.eq_ignore_ascii_case("github.com") || h.eq_ignore_ascii_case("www.github.com")
        }) {
            return None;
        }
        parsed.path().trim_start_matches('/').to_string()
    };
    let mut parts = path.trim_end_matches('/').splitn(3, '/');
    let owner = parts.next().filter(|s| !s.is_empty())?;
    let repo = parts.next()?.trim_end_matches(".git");
    if repo.is_empty() || parts.next().is_some() {
        return None;
    }
    Some((owner.to_string(), repo.to_string()))
}

/// Whether a GitHub repository is public: the API answers 200 without authentication only
/// for public repositories (design §4). `Err` when the check could not be made.
pub async fn github_is_public(owner: &str, repo: &str) -> Result<bool, String> {
    let base = std::env::var(GITHUB_API_ENV)
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| GITHUB_API.to_string());
    let url = format!("{}/repos/{owner}/{repo}", base.trim_end_matches('/'));
    let r = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .user_agent(concat!("little-helper/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| e.to_string())?
        .get(url)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| e.to_string())?;
    match r.status().as_u16() {
        200 => Ok(true),
        404 => Ok(false),
        s => Err(format!("GitHub answered {s}")),
    }
}

fn plural(n: u64, one: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {one}s")
    }
}

fn duration(s: u64) -> String {
    if s >= 60 {
        format!("{}m {}s", s / 60, s % 60)
    } else {
        format!("{s}s")
    }
}

pub fn status_text(s: &BackupStatus) -> String {
    let mut out = vec![format!("backup:  {}", s.dir)];
    out.push(match &s.last_commit {
        Some(c) => format!(
            "last commit:  {}  {}  {}",
            &c.id[..c.id.len().min(10)],
            c.time,
            c.message
        ),
        None => "last commit:  none yet".into(),
    });
    out.push(match (s.pending, s.commit_in_s) {
        (false, _) => "pending changes:  none".into(),
        (true, Some(t)) => format!("pending changes:  yes, commit in {}", duration(t)),
        (true, None) => "pending changes:  yes (commit now with: lh backup now)".into(),
    });
    match &s.remote {
        Some(r) => {
            out.push(format!("remote:  {r}"));
            out.push(match &s.push_error {
                Some(e) => format!(
                    "push:  FAILED, {} not pushed, will retry: {e}",
                    plural(s.unpushed, "commit")
                ),
                None if s.unpushed > 0 => {
                    format!("push:  {} not pushed yet", plural(s.unpushed, "commit"))
                }
                None => "push:  up to date".into(),
            });
        }
        None => {
            out.push("remote:  none (local only; add one with: lh backup remote set <url>)".into())
        }
    }
    out.push(format!(
        "private facts:  {}",
        if s.include_private {
            "included (backup.include_private)"
        } else {
            "not exported"
        }
    ));
    if let Some(e) = &s.error {
        out.push(format!("last error:  {e}"));
    }
    out.join("\n")
}

pub async fn status(base: &str, json: bool) -> ExitCode {
    let d = Daemon::from_env(base);
    let r = async {
        let s: BackupStatus = d.get("/v1/backup").await?;
        if json {
            println!("{}", serde_json::to_string_pretty(&s).expect("json"));
        } else {
            println!("{}", status_text(&s));
        }
        Ok(())
    }
    .await;
    run(&d, r)
}

pub async fn now(base: &str) -> ExitCode {
    let d = Daemon::from_env(base);
    let r = async {
        let b: BackupDone = d
            .post_with_timeout(
                "/v1/backup/now",
                &serde_json::json!({}),
                Duration::from_secs(300),
            )
            .await?;
        let what = format!(
            "{} facts, {} entities{}",
            b.facts,
            b.entities,
            if b.private_excluded > 0 {
                format!(" ({} private facts not exported)", b.private_excluded)
            } else {
                String::new()
            }
        );
        match (&b.commit, b.committed) {
            (Some(c), true) => println!(
                "committed {}: {} — {what}",
                &c.id[..c.id.len().min(10)],
                c.message
            ),
            _ => println!("nothing changed since the last commit — {what}"),
        }
        if b.pushing {
            println!("pushing to the remote in the background; check with: lh backup status");
        }
        Ok(())
    }
    .await;
    run(&d, r)
}

pub async fn remote_set(base: &str, url: &str, yes: bool) -> ExitCode {
    let d = Daemon::from_env(base);
    match github_repo(url) {
        Some((owner, repo)) => match github_is_public(&owner, &repo).await {
            Ok(true) => {
                eprintln!(
                    "WARNING: github.com/{owner}/{repo} is a PUBLIC repository. Your memory would be public: anyone could read every exported fact."
                );
                if !yes {
                    let a = read_line("Use it anyway? Type yes to confirm: ");
                    if !matches!(a.as_deref(), Some("yes" | "y")) {
                        eprintln!("remote not set; make the repository private and try again");
                        return ExitCode::from(1);
                    }
                }
            }
            Ok(false) => {}
            Err(e) => eprintln!(
                "note: could not check whether github.com/{owner}/{repo} is public ({e}); make sure it is private"
            ),
        },
        None => eprintln!(
            "note: visibility can only be checked for github.com; make sure this repository is private"
        ),
    }
    let r = async {
        let s: BackupStatus = d
            .post(
                "/v1/backup/remote",
                &SetBackupRemote {
                    url: Some(url.to_string()),
                },
            )
            .await?;
        println!(
            "remote set: {}; commits are pushed after each backup (check with: lh backup status)",
            s.remote.as_deref().unwrap_or(url)
        );
        Ok(())
    }
    .await;
    run(&d, r)
}

pub async fn remote_clear(base: &str) -> ExitCode {
    let d = Daemon::from_env(base);
    let r = async {
        let _: BackupStatus = d
            .post("/v1/backup/remote", &SetBackupRemote { url: None })
            .await?;
        println!("remote cleared; the backup stays local");
        Ok(())
    }
    .await;
    run(&d, r)
}

/// A local path is sent as an absolute path (the daemon runs elsewhere); URLs as they are.
fn source_arg(source: &str) -> String {
    let p = std::path::Path::new(source);
    if !source.contains("://")
        && p.exists()
        && let Ok(abs) = std::fs::canonicalize(p)
    {
        return abs.display().to_string();
    }
    source.to_string()
}

pub async fn restore(base: &str, source: &str, replace: bool) -> ExitCode {
    let d = Daemon::from_env(base);
    let r = async {
        let r: Restored = d
            .post_with_timeout(
                "/v1/backup/restore",
                &RestoreBackup {
                    source: source_arg(source),
                    replace,
                },
                RESTORE_TIMEOUT,
            )
            .await?;
        println!(
            "restored {} facts ({} current) and rebuilt the search index",
            r.facts, r.current
        );
        if let Some(p) = &r.previous {
            println!("previous memory and backup kept in {p}");
        }
        if r.settings_restored {
            println!("settings.yaml restored from the backup");
        }
        match &r.remote {
            Some(u) => println!("backup remote: {u}"),
            None => println!("backup remote: none"),
        }
        Ok(())
    }
    .await;
    run(&d, r)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn github_urls() {
        let want = Some(("me".to_string(), "mem".to_string()));
        for u in [
            "https://github.com/me/mem.git",
            "https://github.com/me/mem",
            "https://tok@github.com/me/mem.git",
            "git@github.com:me/mem.git",
            "ssh://git@github.com/me/mem.git",
        ] {
            assert_eq!(github_repo(u), want, "{u}");
        }
        assert_eq!(github_repo("https://gitlab.com/me/mem.git"), None);
        assert_eq!(github_repo("/tmp/mem.git"), None);
        assert_eq!(github_repo("https://github.com/me"), None);
    }
}
