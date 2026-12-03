//! Memory backup to git (spec: git-backup; add-git-backup design): a deterministic export of
//! the memory store committed to `<data>/backup/` after a quiet period, an optional push to a
//! user-configured remote with retry, and restore from a backup repository.
//!
//! Git runs as the `git` CLI with a fixed author; credentials for push come from the user's
//! git setup and are never stored or shown by Little Helper.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use lh_memory::export::{
    self, ENTITIES_FILE, Export, FACTS_FILE, INTERACTIONS_FILE, NODES_FILE, PeopleExport, Summary,
};
use lh_proto::{BackupCommit, BackupDone, BackupStatus, Restored};
use tokio::sync::Notify;
use tokio::time::Instant;

use crate::threads::Threads;

/// Directory of the backup repository inside the data directory.
pub const DIR: &str = "backup";
const README: &str = "README.md";
const SETTINGS: &str = crate::settings::FILE_NAME;
const BRANCH: &str = "main";
const REMOTE: &str = "origin";
const AUTHOR_NAME: &str = "Little Helper";
const AUTHOR_EMAIL: &str = "lh@localhost";
/// Longest wait for one git command (clone and push talk to the network).
const GIT_TIMEOUT: Duration = Duration::from_secs(120);

#[derive(Debug)]
pub enum BackupError {
    /// Refused because of the current state (memory exists, no repository...).
    Conflict(String),
    Invalid(String),
    /// Git or the store failed; the message is safe to show (credentials removed).
    Failed(String),
}

impl std::fmt::Display for BackupError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BackupError::Conflict(m) | BackupError::Invalid(m) | BackupError::Failed(m) => {
                f.write_str(m)
            }
        }
    }
}

impl From<crate::memory::MemoryError> for BackupError {
    fn from(e: crate::memory::MemoryError) -> Self {
        BackupError::Failed(e.to_string())
    }
}

pub type Result<T, E = BackupError> = std::result::Result<T, E>;

#[derive(Default)]
struct State {
    /// When the debounced commit runs.
    due: Option<Instant>,
    /// When a failed push is retried.
    retry_at: Option<Instant>,
    push_error: Option<String>,
    last_push: Option<String>,
    error: Option<String>,
}

pub struct Backup {
    threads: Arc<Threads>,
    data_dir: PathBuf,
    config_dir: PathBuf,
    /// One git operation at a time.
    ops: tokio::sync::Mutex<()>,
    state: Mutex<State>,
    /// Wakes the task for a push attempt.
    kick: Arc<Notify>,
}

/// `url` without user name and password (for display and logs). Non-URL forms
/// (`git@host:path`, local paths) are returned as they are.
pub fn redact(url: &str) -> String {
    match url::Url::parse(url) {
        Ok(mut u)
            if url.contains("://") && (!u.username().is_empty() || u.password().is_some()) =>
        {
            let _ = u.set_username("");
            let _ = u.set_password(None);
            u.to_string()
        }
        _ => url.to_string(),
    }
}

/// Run git in `dir` with the fixed author and no hooks, signing or prompts. Returns stdout,
/// or stderr (with `secret` replaced by its redacted form) as the error.
async fn git_in(dir: &Path, args: &[&str], secret: Option<&str>) -> Result<String, String> {
    let mut c = tokio::process::Command::new("git");
    c.current_dir(dir)
        .args(["-c", &format!("user.name={AUTHOR_NAME}")])
        .args(["-c", &format!("user.email={AUTHOR_EMAIL}")])
        .args([
            "-c",
            "commit.gpgsign=false",
            "-c",
            "core.hooksPath=/dev/null",
        ])
        .args(["-c", "core.quotepath=false"])
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_AUTHOR_NAME", AUTHOR_NAME)
        .env("GIT_AUTHOR_EMAIL", AUTHOR_EMAIL)
        .env("GIT_COMMITTER_NAME", AUTHOR_NAME)
        .env("GIT_COMMITTER_EMAIL", AUTHOR_EMAIL)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .stdin(std::process::Stdio::null())
        .kill_on_drop(true);
    if std::env::var_os("GIT_SSH_COMMAND").is_none() {
        // never wait for a password prompt in the daemon
        c.env("GIT_SSH_COMMAND", "ssh -o BatchMode=yes");
    }
    let clean = |s: &str| match secret {
        Some(u) if !u.is_empty() => s.replace(u, &redact(u)),
        _ => s.to_string(),
    };
    let out = match tokio::time::timeout(GIT_TIMEOUT, c.output()).await {
        Err(_) => return Err(format!("git {} timed out after {GIT_TIMEOUT:?}", args[0])),
        Ok(Err(e)) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err("git not found on PATH; install git".into());
        }
        Ok(Err(e)) => return Err(format!("cannot run git: {e}")),
        Ok(Ok(o)) => o,
    };
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        let err = String::from_utf8_lossy(&out.stderr);
        let err = err.trim();
        Err(clean(if err.is_empty() {
            "git failed without a message"
        } else {
            err
        }))
    }
}

/// Write `text` to `path` only when it differs (keeps mtimes, and the tree, stable).
fn write_if_changed(path: &Path, text: &str) -> std::io::Result<()> {
    if std::fs::read_to_string(path).is_ok_and(|old| old == text) {
        return Ok(());
    }
    lh_platform::fs::write_private(path, text.as_bytes())
}

fn io(what: &str, p: &Path) -> impl FnOnce(std::io::Error) -> BackupError {
    let m = format!("cannot {what} {}", p.display());
    move |e| BackupError::Failed(format!("{m}: {e}"))
}

fn stamp() -> String {
    jiff::Timestamp::now()
        .strftime("%Y%m%dT%H%M%SZ")
        .to_string()
}

impl Backup {
    pub fn new(threads: Arc<Threads>, data_dir: PathBuf, config_dir: PathBuf) -> Arc<Backup> {
        Arc::new(Backup {
            threads,
            data_dir,
            config_dir,
            ops: tokio::sync::Mutex::new(()),
            state: Mutex::new(State::default()),
            kick: Arc::new(Notify::new()),
        })
    }

    pub fn dir(&self) -> PathBuf {
        self.data_dir.join(DIR)
    }

    fn settings(&self) -> crate::settings::BackupSettings {
        self.threads.settings().current().backup
    }

    fn st(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().expect("backup state")
    }

    fn initialized(&self) -> bool {
        self.dir().join(".git").exists()
    }

    async fn git(&self, args: &[&str]) -> Result<String> {
        git_in(&self.dir(), args, None)
            .await
            .map_err(BackupError::Failed)
    }

    /// Start the background task (needs a tokio runtime): debounced commits after memory
    /// changes, pushes and push retries. The task holds the backup only while it works, so
    /// dropping the daemon releases the memory store.
    pub fn spawn(self: &Arc<Self>) {
        let changes = self.threads.memory().changes();
        tokio::spawn(run(Arc::downgrade(self), changes, self.kick.clone()));
    }

    /// Commit a scheduled backup now (daemon shutdown, best effort; no push).
    pub async fn flush(&self) {
        if self.st().due.take().is_some()
            && let Err(e) = self.commit().await
        {
            tracing::warn!("memory backup at shutdown failed: {e}");
        }
    }

    /// The export of the current store with the current settings.
    async fn export(&self) -> Result<(Export, Vec<String>)> {
        let facts = self.threads.memory().all().await?;
        let ids = facts.iter().map(|f| f.id.clone()).collect();
        Ok((export::export(&facts, self.settings().include_private), ids))
    }

    /// The export of typed entities and interactions (change add-people-v0).
    async fn export_people(&self) -> Result<PeopleExport> {
        let (e, i) = self.threads.memory().people_all().await?;
        Ok(export::export_people(
            &e,
            &i,
            self.settings().include_private,
        ))
    }

    fn settings_copy(&self) -> Option<String> {
        std::fs::read_to_string(self.config_dir.join(SETTINGS)).ok()
    }

    /// Create the repository when missing.
    async fn ensure_repo(&self) -> Result<()> {
        if self.initialized() {
            return Ok(());
        }
        let dir = self.dir();
        lh_platform::paths::ensure_dir(&dir).map_err(|e| BackupError::Failed(e.to_string()))?;
        git_in(&dir, &["init", "-q"], None)
            .await
            .map_err(BackupError::Failed)?;
        // `init -b` needs git 2.28; this works everywhere
        git_in(
            &dir,
            &["symbolic-ref", "HEAD", &format!("refs/heads/{BRANCH}")],
            None,
        )
        .await
        .map_err(BackupError::Failed)?;
        Ok(())
    }

    /// Write the export files into the repository.
    fn write_files(&self, e: &Export, pe: &PeopleExport) -> Result<()> {
        let dir = self.dir();
        let w = |name: &str, text: &str| {
            let p = dir.join(name);
            write_if_changed(&p, text).map_err(io("write", &p))
        };
        w(FACTS_FILE, &e.facts)?;
        w(ENTITIES_FILE, &e.entities)?;
        w(NODES_FILE, &pe.nodes)?;
        w(INTERACTIONS_FILE, &pe.interactions)?;
        w(README, &export::readme(self.settings().include_private))?;
        match self.settings_copy() {
            Some(s) => w(SETTINGS, &s)?,
            None => {
                let p = dir.join(SETTINGS);
                if p.exists() {
                    std::fs::remove_file(&p).map_err(io("remove", &p))?;
                }
            }
        }
        Ok(())
    }

    /// Export and commit when something changed. Returns the export and the new commit.
    async fn commit(&self) -> Result<(Export, Option<BackupCommit>)> {
        let _op = self.ops.lock().await;
        let r = self.commit_locked().await;
        self.st().error = r.as_ref().err().map(|e| e.to_string());
        r
    }

    async fn commit_locked(&self) -> Result<(Export, Option<BackupCommit>)> {
        let (e, ids) = self.export().await?;
        let pe = self.export_people().await?;
        self.ensure_repo().await?;
        let at_head = async |name: &str| match self.head().await {
            Some(_) => self
                .git(&["show", &format!("HEAD:{name}")])
                .await
                .unwrap_or_default(),
            None => String::new(),
        };
        let old = at_head(FACTS_FILE).await;
        let people_changed = at_head(NODES_FILE).await != pe.nodes
            || at_head(INTERACTIONS_FILE).await != pe.interactions;
        self.write_files(&e, &pe)?;
        self.git(&["add", "-A"]).await?;
        if self
            .git(&["status", "--porcelain"])
            .await?
            .trim()
            .is_empty()
        {
            return Ok((e, None));
        }
        let ids: std::collections::HashSet<String> = ids.into_iter().collect();
        let summary = Summary::between(&old, &e.facts, |id| ids.contains(id));
        let message = if summary.is_empty() && people_changed {
            "memory: people updated".to_string()
        } else if summary.is_empty() {
            "settings or format updated".to_string()
        } else {
            format!("memory: {}", summary.text())
        };
        self.git(&["commit", "-q", "-m", &message]).await?;
        Ok((e, self.head().await))
    }

    async fn head(&self) -> Option<BackupCommit> {
        if !self.initialized() {
            return None;
        }
        let out = self
            .git(&["log", "-1", "--format=%H%x00%cI%x00%B"])
            .await
            .ok()?;
        let mut p = out.splitn(3, '\0');
        Some(BackupCommit {
            id: p.next()?.trim().to_string(),
            time: p.next()?.trim().to_string(),
            message: p.next().unwrap_or("").trim().to_string(),
        })
    }

    /// The configured remote URL as stored (may hold credentials; never shown).
    async fn remote_raw(&self) -> Option<String> {
        if !self.initialized() {
            return None;
        }
        git_in(&self.dir(), &["remote", "get-url", REMOTE], None)
            .await
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    }

    /// Commits on `main` that the remote does not have.
    async fn unpushed(&self) -> u64 {
        if self.head().await.is_none() {
            return 0;
        }
        self.git(&[
            "rev-list",
            "--count",
            "HEAD",
            "--not",
            &format!("--remotes={REMOTE}"),
        ])
        .await
        .ok()
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or(0)
    }

    /// Push when a remote is set and commits are waiting; failures are recorded and retried
    /// after `backup.retry_s`.
    async fn push_now(&self) {
        let _op = self.ops.lock().await;
        let Some(remote) = self.remote_raw().await else {
            return;
        };
        if self.unpushed().await == 0 {
            return;
        }
        let r = git_in(
            &self.dir(),
            &[
                "push",
                "-q",
                "-u",
                REMOTE,
                &format!("HEAD:refs/heads/{BRANCH}"),
            ],
            Some(&remote),
        )
        .await;
        let retry = Duration::from_secs(self.settings().retry_s);
        let mut s = self.st();
        match r {
            Ok(_) => {
                s.push_error = None;
                s.retry_at = None;
                s.last_push = Some(jiff::Timestamp::now().to_string());
                tracing::info!("memory backup pushed");
            }
            Err(e) => {
                tracing::warn!("memory backup push failed (retry in {retry:?}): {e}");
                s.push_error = Some(e.to_string());
                s.retry_at = Some(Instant::now() + retry);
            }
        }
    }

    /// `lh backup now`: export and commit immediately; a push starts in the background.
    pub async fn now(&self) -> Result<BackupDone> {
        self.st().due = None;
        let (e, commit) = self.commit().await?;
        let pushing = self.remote_raw().await.is_some() && self.unpushed().await > 0;
        if pushing {
            self.kick.notify_one();
        }
        Ok(BackupDone {
            committed: commit.is_some(),
            commit: if commit.is_some() {
                commit
            } else {
                self.head().await
            },
            facts: e.fact_count,
            entities: e.entity_count,
            private_excluded: e.private_excluded,
            pushing,
        })
    }

    /// Set (or clear) the remote. Setting it creates the repository (with a first commit when
    /// memory has facts) and starts a push.
    pub async fn set_remote(&self, url: Option<&str>) -> Result<BackupStatus> {
        match url.map(str::trim).filter(|u| !u.is_empty()) {
            Some(u) => {
                if u.starts_with('-') {
                    return Err(BackupError::Invalid(format!("invalid remote `{u}`")));
                }
                // a store with facts but no commit yet gets its first commit, so there is
                // something to push
                if self.head().await.is_none() && !self.threads.memory().all().await?.is_empty() {
                    self.commit().await?;
                }
                let _op = self.ops.lock().await;
                self.ensure_repo().await?;
                let _ = git_in(&self.dir(), &["remote", "remove", REMOTE], None).await;
                git_in(&self.dir(), &["remote", "add", REMOTE, u], Some(u))
                    .await
                    .map_err(BackupError::Failed)?;
                let mut s = self.st();
                s.push_error = None;
                s.retry_at = None;
                s.last_push = None;
                drop(s);
                tracing::info!(remote = %redact(u), "memory backup remote set");
                self.kick.notify_one();
            }
            None => {
                let _op = self.ops.lock().await;
                if self.remote_raw().await.is_some() {
                    self.git(&["remote", "remove", REMOTE]).await?;
                }
                let mut s = self.st();
                s.push_error = None;
                s.retry_at = None;
                tracing::info!("memory backup remote cleared");
            }
        }
        self.status().await
    }

    pub async fn status(&self) -> Result<BackupStatus> {
        let (e, _) = self.export().await?;
        let pe = self.export_people().await?;
        let initialized = self.initialized();
        let pending = if !initialized {
            e.fact_count > 0
        } else {
            let dir = self.dir();
            let same = |name: &str, text: &str| {
                std::fs::read_to_string(dir.join(name)).is_ok_and(|t| t == text)
            };
            let settings_same = match self.settings_copy() {
                Some(s) => same(SETTINGS, &s),
                None => !dir.join(SETTINGS).exists(),
            };
            let tree_clean = self
                .git(&["status", "--porcelain"])
                .await
                .map(|s| s.trim().is_empty())
                .unwrap_or(false);
            !(same(FACTS_FILE, &e.facts)
                && same(ENTITIES_FILE, &e.entities)
                && same(NODES_FILE, &pe.nodes)
                && same(INTERACTIONS_FILE, &pe.interactions)
                && settings_same
                && tree_clean
                && self.head().await.is_some())
        };
        let remote = self.remote_raw().await;
        let (commit_in_s, push_error, last_push, error) = {
            let s = self.st();
            (
                s.due
                    .map(|d| d.saturating_duration_since(Instant::now()).as_secs()),
                s.push_error.clone(),
                s.last_push.clone(),
                s.error.clone(),
            )
        };
        Ok(BackupStatus {
            dir: self.dir().display().to_string(),
            initialized,
            last_commit: self.head().await,
            pending,
            commit_in_s,
            remote: remote.as_deref().map(redact),
            unpushed: if remote.is_some() {
                self.unpushed().await
            } else {
                0
            },
            push_error,
            last_push,
            error,
            include_private: self.settings().include_private,
        })
    }

    /// `lh restore`: clone `source`, rebuild the memory store and search index from it and
    /// keep the clone as the backup repository (same remote). Refused when memory exists
    /// unless `replace`; then the old store (as a full export, private facts included) and the
    /// old backup repository are moved to `<data>/backup-previous-<time>/`.
    pub async fn restore(&self, source: &str, replace: bool) -> Result<Restored> {
        let source = source.trim();
        if source.is_empty() || source.starts_with('-') {
            return Err(BackupError::Invalid(format!(
                "invalid backup source `{source}`"
            )));
        }
        let _op = self.ops.lock().await;
        let memory = self.threads.memory().clone();
        let existing = memory.all().await?;
        if !existing.is_empty() && !replace {
            return Err(BackupError::Conflict(format!(
                "memory already has {} facts; nothing was changed. To replace them with the backup run `lh restore {} --replace` (the current memory is kept in {}/backup-previous-<time>/)",
                existing.len(),
                redact(source),
                self.data_dir.display()
            )));
        }
        let tmp = self.data_dir.join(format!("{DIR}.restore-{}", stamp()));
        let _ = std::fs::remove_dir_all(&tmp);
        let tmp_s = tmp.to_string_lossy().into_owned();
        let cleanup = |e: String| {
            let _ = std::fs::remove_dir_all(&tmp);
            BackupError::Failed(e)
        };
        git_in(
            &self.data_dir,
            &["clone", "-q", "--", source, &tmp_s],
            Some(source),
        )
        .await
        .map_err(|e| cleanup(format!("cannot clone the backup: {e}")))?;
        let facts = match std::fs::read_to_string(tmp.join(FACTS_FILE)) {
            Ok(t) => export::parse_facts(&t).map_err(|e| e.to_string()),
            Err(e) => Err(format!(
                "{} is not a Little Helper backup (no {FACTS_FILE}: {e})",
                redact(source)
            )),
        };
        let facts = match facts {
            Ok(f) => f,
            Err(e) => {
                let _ = std::fs::remove_dir_all(&tmp);
                return Err(BackupError::Invalid(e));
            }
        };
        let read = |name: &str| std::fs::read_to_string(tmp.join(name)).unwrap_or_default();
        let people = match export::parse_people(&read(NODES_FILE), &read(INTERACTIONS_FILE)) {
            Ok(p) => p,
            Err(e) => {
                let _ = std::fs::remove_dir_all(&tmp);
                return Err(BackupError::Invalid(e.to_string()));
            }
        };
        let (old_entities, old_interactions) = memory.people_all().await?;
        // keep what is replaced
        let dir = self.dir();
        let previous = if !existing.is_empty() || dir.exists() {
            let prev = self.data_dir.join(format!("{DIR}-previous-{}", stamp()));
            std::fs::create_dir_all(&prev).map_err(io("create", &prev))?;
            if !existing.is_empty() {
                let full = export::export(&existing, true);
                let pe = export::export_people(&old_entities, &old_interactions, true);
                for (name, text) in [
                    (FACTS_FILE, &full.facts),
                    (ENTITIES_FILE, &full.entities),
                    (NODES_FILE, &pe.nodes),
                    (INTERACTIONS_FILE, &pe.interactions),
                ] {
                    let p = prev.join(name);
                    lh_platform::fs::write_private(&p, text.as_bytes()).map_err(io("write", &p))?;
                }
            }
            if dir.exists() {
                std::fs::rename(&dir, prev.join(DIR)).map_err(io("move", &dir))?;
            }
            Some(prev.display().to_string())
        } else {
            None
        };
        let current = facts.iter().filter(|f| f.is_current()).count();
        let n = facts.len();
        memory.replace_all(facts).await?;
        memory.replace_people(people.0, people.1).await?;
        std::fs::rename(&tmp, &dir).map_err(io("move", &tmp))?;
        let mut settings_restored = false;
        let cfg = self.config_dir.join(SETTINGS);
        if !cfg.exists()
            && let Ok(s) = std::fs::read_to_string(dir.join(SETTINGS))
        {
            lh_platform::paths::ensure_dir(&self.config_dir)
                .map_err(|e| BackupError::Failed(e.to_string()))?;
            lh_platform::fs::write_private(&cfg, s.as_bytes()).map_err(io("write", &cfg))?;
            settings_restored = true;
        }
        {
            let mut s = self.st();
            *s = State::default();
        }
        let remote = self.remote_raw().await.as_deref().map(redact);
        tracing::info!(facts = n, current, source = %redact(source), "memory restored from backup");
        Ok(Restored {
            facts: n,
            current,
            previous,
            remote,
            settings_restored,
        })
    }
}

async fn run(weak: std::sync::Weak<Backup>, changes: Arc<Notify>, kick: Arc<Notify>) {
    loop {
        let (due, retry) = {
            let Some(b) = weak.upgrade() else { return };
            let s = b.st();
            (s.due, s.retry_at)
        };
        let wake = [due, retry].into_iter().flatten().min();
        let sleep = async {
            match wake {
                Some(t) => tokio::time::sleep_until(t).await,
                None => std::future::pending().await,
            }
        };
        enum Wake {
            Changed,
            Kick,
            Timer,
        }
        let w = tokio::select! {
            _ = changes.notified() => Wake::Changed,
            _ = kick.notified() => Wake::Kick,
            _ = sleep => Wake::Timer,
        };
        let Some(b) = weak.upgrade() else { return };
        match w {
            Wake::Changed => {
                let s = b.settings();
                if s.enabled {
                    b.st().due = Some(Instant::now() + Duration::from_secs(s.debounce_s));
                }
            }
            Wake::Kick => b.push_now().await,
            Wake::Timer => {
                let now = Instant::now();
                if due.is_some_and(|d| d <= now) {
                    b.st().due = None;
                    match b.commit().await {
                        Ok((_, Some(c))) => {
                            tracing::info!(commit = %c.id, message = %c.message, "memory backup committed")
                        }
                        Ok(_) => {}
                        Err(e) => tracing::warn!("memory backup failed: {e}"),
                    }
                    b.push_now().await;
                } else if retry.is_some_and(|r| r <= now) {
                    b.st().retry_at = None;
                    b.push_now().await;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redact_removes_credentials() {
        assert_eq!(
            redact("https://user:tok@github.com/a/b.git"),
            "https://github.com/a/b.git"
        );
        assert_eq!(
            redact("https://tok@github.com/a/b.git"),
            "https://github.com/a/b.git"
        );
        assert_eq!(redact("git@github.com:a/b.git"), "git@github.com:a/b.git");
        assert_eq!(redact("/tmp/x.git"), "/tmp/x.git");
    }
}
