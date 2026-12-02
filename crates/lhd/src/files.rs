//! The file index service (spec: file-index; change add-file-index design §4–§6).
//!
//! Owns the [`lh_index::FileIndex`] under `<cache>/files-index`, decides what it covers
//! (`index.roots` plus every workspace project folder that exists; Little Helper's own folders
//! and secret folders never), runs syncs in the background (at start, when `index.*` settings
//! or the project list change, on `rebuild`), keeps a watcher on the roots, and reports
//! progress to SSE subscribers. Searches and the `files_search` tool go through
//! [`Files::search`].

pub mod office_edit;
pub mod tools;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use lh_index::{Config, FileIndex, Root};
use lh_proto::files::{
    IndexError, IndexEvent, IndexProgress, IndexReport, IndexRoot, IndexStatus, SearchGroup,
    SearchHit, SearchResponse,
};
use tokio::sync::{Notify, broadcast};

use crate::settings::Settings;
use crate::workspaces::Workspaces;

/// Folder of the index inside the cache directory.
pub const DIR: &str = "files-index";

/// Directories the service needs.
#[derive(Debug, Clone)]
pub struct Dirs {
    pub data: PathBuf,
    pub config: PathBuf,
    pub cache: PathBuf,
    pub home: PathBuf,
}

#[derive(Default)]
struct State {
    running: bool,
    progress: Option<IndexProgress>,
    last: Option<IndexReport>,
    /// A rebuild was asked: clear before the next sync.
    rebuild: bool,
}

/// The service.
pub struct Files {
    index: Result<Arc<FileIndex>, String>,
    settings: Settings,
    workspaces: Arc<Workspaces>,
    dirs: Dirs,
    state: Mutex<State>,
    events: broadcast::Sender<IndexEvent>,
    kick: Arc<Notify>,
    cancel: Arc<AtomicBool>,
    /// The config of the last sync, shared with the watcher callback.
    current: Arc<Mutex<Config>>,
    watcher: Mutex<Option<lh_index::watch::Watcher>>,
    clock: crate::store::Clock,
}

/// Expand `~`/`~/…` against `home`.
pub fn expand(s: &str, home: &Path) -> PathBuf {
    let s = s.trim();
    if s == "~" {
        home.to_path_buf()
    } else if let Some(rest) = s.strip_prefix("~/") {
        home.join(rest)
    } else {
        PathBuf::from(s)
    }
}

fn report_of(r: &lh_index::Report, finished_at: String) -> IndexReport {
    IndexReport {
        seen: r.seen,
        indexed: r.indexed,
        unchanged: r.unchanged,
        removed: r.removed,
        errors: r.errors,
        millis: r.millis,
        cancelled: r.cancelled,
        finished_at,
    }
}

fn progress_of(p: &lh_index::Progress) -> IndexProgress {
    IndexProgress {
        phase: p.phase.clone(),
        done: p.done,
        total: p.total,
        current: p.current.clone(),
    }
}

impl Files {
    pub fn new(
        settings: Settings,
        workspaces: Arc<Workspaces>,
        dirs: Dirs,
        clock: crate::store::Clock,
    ) -> Files {
        let index = FileIndex::open(&dirs.cache.join(DIR))
            .map(Arc::new)
            .map_err(|e| {
                tracing::warn!("file index unavailable: {e}");
                e.to_string()
            });
        Files {
            index,
            settings,
            workspaces,
            dirs,
            state: Mutex::new(State::default()),
            events: broadcast::channel(256).0,
            kick: Arc::new(Notify::new()),
            cancel: Arc::new(AtomicBool::new(false)),
            current: Arc::new(Mutex::new(Config::default())),
            watcher: Mutex::new(None),
            clock,
        }
    }

    pub fn subscribe(&self) -> broadcast::Receiver<IndexEvent> {
        self.events.subscribe()
    }

    fn now(&self) -> String {
        crate::store::format_ts((self.clock)())
    }

    pub fn index(&self) -> Option<&Arc<FileIndex>> {
        self.index.as_ref().ok()
    }

    /// Folders that are never indexed: Little Helper's own and secret folders.
    fn excluded(&self) -> Vec<PathBuf> {
        let paths = lh_platform::paths::Paths {
            data: self.dirs.data.clone(),
            config: self.dirs.config.clone(),
            cache: self.dirs.cache.clone(),
            logs: self.dirs.data.join("logs"),
        };
        let mut v = lh_platform::paths::secret_dirs(&self.dirs.home, &paths);
        v.extend([
            self.dirs.data.clone(),
            self.dirs.config.clone(),
            self.dirs.cache.clone(),
        ]);
        v
    }

    /// The roots with where they come from: settings first, then project folders.
    pub async fn roots(&self) -> Vec<IndexRoot> {
        let s = self.settings.current().index;
        let mut out: Vec<IndexRoot> = s
            .roots
            .iter()
            .map(|r| {
                let p = expand(r, &self.dirs.home);
                IndexRoot {
                    exists: p.is_dir(),
                    path: p.display().to_string(),
                    source: "settings".into(),
                    project_id: None,
                    project_name: None,
                    files: 0,
                    errors: 0,
                }
            })
            .collect();
        if let Ok(list) = self.workspaces.list().await {
            for w in list {
                if w.status == "ok" {
                    out.push(IndexRoot {
                        exists: Path::new(&w.path).is_dir(),
                        path: w.path,
                        source: "project".into(),
                        project_id: Some(w.id),
                        project_name: Some(w.name),
                        files: 0,
                        errors: 0,
                    });
                }
            }
        }
        out
    }

    /// The index config for the current settings and projects.
    pub async fn config(&self) -> Config {
        let s = self.settings.current().index;
        let roots = self
            .roots()
            .await
            .into_iter()
            .filter(|r| r.exists)
            .map(|r| Root {
                path: PathBuf::from(&r.path),
                project: r.project_id,
            })
            .collect();
        Config {
            roots,
            exclude: self.excluded(),
            max_file_bytes: s.max_file_mb.saturating_mul(1024 * 1024),
            include_hidden: s.include_hidden,
            ..Default::default()
        }
    }

    /// Status for the API and the app.
    pub async fn status(&self) -> IndexStatus {
        let enabled = self.settings.current().index.enabled;
        let mut roots = self.roots().await;
        let (running, progress, last) = {
            let s = self.state.lock().expect("files state");
            (s.running, s.progress.clone(), s.last.clone())
        };
        let watching = self.watcher.lock().expect("watcher").is_some();
        let Some(index) = self.index() else {
            return IndexStatus {
                enabled,
                state: "error".into(),
                roots,
                message: self.index.as_ref().err().cloned(),
                ..Default::default()
            };
        };
        let i = index.clone();
        let (st, errors) = tokio::task::spawn_blocking(move || (i.status(), i.errors(20)))
            .await
            .unwrap_or_else(|e| (Err(lh_index::Error::Store(e.to_string())), Ok(Vec::new())));
        let st = st.unwrap_or_default();
        let counts: BTreeMap<PathBuf, &lh_index::RootCount> =
            st.roots.iter().map(|r| (r.path.clone(), r)).collect();
        for r in &mut roots {
            if let Some(c) = counts.get(Path::new(&r.path)) {
                r.files = c.files;
                r.errors = c.errors;
            }
        }
        IndexStatus {
            enabled,
            state: if !enabled {
                "off"
            } else if running {
                "indexing"
            } else {
                "idle"
            }
            .into(),
            progress: if running { progress } else { None },
            files: st.files,
            chunks: st.chunks,
            errors: st.errors,
            bytes: st.bytes,
            watching,
            last,
            roots,
            recent_errors: errors
                .unwrap_or_default()
                .into_iter()
                .map(|e| IndexError {
                    path: e.path.display().to_string(),
                    error: e.error,
                })
                .collect(),
            message: None,
        }
    }

    /// Ask for a sync (the background loop runs it; a running sync is not interrupted).
    pub fn request_sync(&self) {
        self.kick.notify_one();
    }

    /// Drop the index and build it again in the background.
    pub fn request_rebuild(&self) {
        self.state.lock().expect("files state").rebuild = true;
        self.cancel.store(true, Ordering::Relaxed);
        self.kick.notify_one();
    }

    /// Run one sync now (the background loop and tests).
    pub async fn sync_now(&self) -> Option<IndexReport> {
        let index = self.index()?.clone();
        let enabled = self.settings.current().index.enabled;
        let cfg = if enabled {
            self.config().await
        } else {
            // a disabled index keeps nothing
            Config {
                exclude: self.excluded(),
                ..Default::default()
            }
        };
        let rebuild = {
            let mut s = self.state.lock().expect("files state");
            if s.running {
                return None;
            }
            s.running = true;
            s.progress = None;
            std::mem::take(&mut s.rebuild)
        };
        self.cancel.store(false, Ordering::Relaxed);
        *self.current.lock().expect("config") = cfg.clone();
        let events = self.events.clone();
        let cancel = self.cancel.clone();
        let progress_state = Arc::new(Mutex::new(None::<IndexProgress>));
        let ps = progress_state.clone();
        let c2 = cfg.clone();
        let result = tokio::task::spawn_blocking(move || {
            if rebuild {
                index.clear()?;
            }
            index.sync(
                &c2,
                &|p| {
                    let p = progress_of(&p);
                    *ps.lock().expect("progress") = Some(p.clone());
                    let _ = events.send(IndexEvent {
                        kind: "progress".into(),
                        progress: Some(p),
                        report: None,
                    });
                },
                &cancel,
            )
        });
        // mirror progress into the state while the sync runs
        let mut result = result;
        let report = loop {
            tokio::select! {
                r = &mut result => break r,
                _ = tokio::time::sleep(std::time::Duration::from_millis(200)) => {
                    let p = progress_state.lock().expect("progress").clone();
                    self.state.lock().expect("files state").progress = p;
                }
            }
        };
        let report = match report {
            Ok(Ok(r)) => Some(report_of(&r, self.now())),
            Ok(Err(e)) => {
                tracing::warn!("file index sync: {e}");
                None
            }
            Err(e) => {
                tracing::warn!("file index sync: {e}");
                None
            }
        };
        {
            let mut s = self.state.lock().expect("files state");
            s.running = false;
            s.progress = None;
            if report.is_some() {
                s.last = report.clone();
            }
        }
        if let Some(r) = &report {
            tracing::info!(
                seen = r.seen,
                indexed = r.indexed,
                removed = r.removed,
                errors = r.errors,
                millis = r.millis,
                "file index synced"
            );
            let _ = self.events.send(IndexEvent {
                kind: "done".into(),
                progress: None,
                report: Some(r.clone()),
            });
        }
        let watch = enabled && self.settings.current().index.watch;
        let none = Config::default();
        self.rewatch(if watch { &cfg } else { &none });
        report
    }

    /// (Re)start the watcher on the roots of `cfg` (none: stop it).
    fn rewatch(&self, cfg: &Config) {
        let mut w = self.watcher.lock().expect("watcher");
        *w = None;
        if cfg.roots.is_empty() {
            return;
        }
        let Some(index) = self.index().cloned() else {
            return;
        };
        let current = self.current.clone();
        let events = self.events.clone();
        let roots: Vec<PathBuf> = cfg.roots.iter().map(|r| r.path.clone()).collect();
        let clock = self.clock.clone();
        match lh_index::watch::watch(&roots, Default::default(), move |paths| {
            let cfg = current.lock().expect("config").clone();
            match index.update(&cfg, &paths) {
                Ok(r) if r.indexed + r.removed > 0 => {
                    let _ = events.send(IndexEvent {
                        kind: "updated".into(),
                        progress: None,
                        report: Some(report_of(&r, crate::store::format_ts(clock()))),
                    });
                }
                Ok(_) => {}
                Err(e) => tracing::warn!("file index update: {e}"),
            }
        }) {
            Ok(watcher) => *w = Some(watcher),
            Err(e) => tracing::warn!("file index: watcher not started: {e}"),
        }
    }

    /// Background loop: a sync at start, then on every request, `index.*` settings change
    /// and project list change.
    pub fn spawn(self: &Arc<Self>) {
        let me = Arc::downgrade(self);
        let mut settings_rx = self.settings.subscribe();
        let mut ws_rx = self.workspaces.subscribe();
        // forward the triggers into the kick
        let me2 = me.clone();
        tokio::spawn(async move {
            loop {
                let kick = tokio::select! {
                    s = settings_rx.recv() => match s {
                        Ok(ch) => ch.keys.iter().any(|k| k.starts_with("index.")),
                        Err(broadcast::error::RecvError::Lagged(_)) => true,
                        Err(_) => return,
                    },
                    w = ws_rx.recv() => match w {
                        Ok(_) => true,
                        Err(broadcast::error::RecvError::Lagged(_)) => true,
                        Err(_) => return,
                    },
                };
                let Some(f) = me2.upgrade() else { return };
                if kick {
                    f.request_sync();
                }
            }
        });
        tokio::spawn(async move {
            // first sync shortly after start, so the API is up first
            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
            loop {
                let Some(f) = me.upgrade() else { return };
                f.sync_now().await;
                let kick = f.kick.clone();
                drop(f);
                kick.notified().await;
                // let bursts of changes settle
                tokio::time::sleep(std::time::Duration::from_millis(500)).await;
            }
        });
    }

    /// Search the index; hits grouped by file (files in the order of their best hit).
    pub async fn search(
        &self,
        text: &str,
        project: Option<String>,
        kinds: Vec<String>,
        under: Option<PathBuf>,
        limit: usize,
    ) -> Result<SearchResponse, String> {
        let index = self
            .index()
            .cloned()
            .ok_or_else(|| self.index.as_ref().err().cloned().unwrap_or_default())?;
        let lang = self.settings.lang();
        let q = lh_index::Query {
            text: text.to_string(),
            project,
            kinds,
            under,
            limit: limit.clamp(1, 200),
            lang,
        };
        let started = std::time::Instant::now();
        let hits = tokio::task::spawn_blocking(move || index.search(&q))
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())?;
        let mut groups: Vec<SearchGroup> = Vec::new();
        for h in hits {
            let path = h.path.display().to_string();
            let hit = SearchHit {
                locator: h.locator.key(),
                label: h.label,
                cite: h.cite,
                snippet: h.snippet,
                highlights: h.highlights,
                score: h.score,
            };
            match groups.iter_mut().find(|g| g.path == path) {
                Some(g) => {
                    // more places of a file only when their text matched (a file-name match
                    // ranks every chunk of the file)
                    if !hit.highlights.is_empty()
                        && !g.hits.iter().any(|x| x.locator == hit.locator)
                    {
                        g.hits.push(hit)
                    }
                }
                None => groups.push(SearchGroup {
                    path,
                    name: h.name,
                    kind: h.kind,
                    format: h.format,
                    projects: h.projects,
                    modified: jiff::Timestamp::from_second(h.mtime)
                        .map(|t| t.to_string())
                        .unwrap_or_default(),
                    hits: vec![hit],
                }),
            }
        }
        Ok(SearchResponse {
            query: text.to_string(),
            groups,
            took_ms: started.elapsed().as_millis() as u64,
            indexing: self.state.lock().expect("files state").running,
        })
    }

    /// Whether `path` is an indexed file.
    pub fn is_indexed(&self, path: &Path) -> bool {
        self.index().is_some_and(|i| i.contains(path))
    }

    /// The workspace project id for a name or id (`None` when unknown).
    pub async fn project_id(&self, key: &str) -> Option<String> {
        self.workspaces.row(key).await.ok().map(|r| r.id)
    }

    /// Add a folder to `index.roots` (validated: an existing folder, not a Little Helper or
    /// secret folder), then sync.
    pub async fn add_root(&self, path: &str) -> Result<(), String> {
        let p = expand(path, &self.dirs.home);
        if !p.is_absolute() {
            return Err(format!("`{path}` is not an absolute path or ~/…"));
        }
        if !p.is_dir() {
            return Err(format!("{} is not an existing folder", p.display()));
        }
        if self
            .excluded()
            .iter()
            .any(|e| p.starts_with(e) || e.starts_with(&p) && e != &self.dirs.home)
        {
            return Err(format!(
                "{} holds Little Helper's own or secret folders and cannot be indexed",
                p.display()
            ));
        }
        let mut roots = self.settings.current().index.roots;
        let shown = p.display().to_string();
        if roots.iter().any(|r| expand(r, &self.dirs.home) == p) {
            return Ok(());
        }
        roots.push(shown);
        self.set_roots(roots)
    }

    /// Remove a folder from `index.roots` (its files leave the index on the next sync).
    pub async fn remove_root(&self, path: &str) -> Result<bool, String> {
        let p = expand(path, &self.dirs.home);
        let roots = self.settings.current().index.roots;
        let kept: Vec<String> = roots
            .iter()
            .filter(|r| expand(r, &self.dirs.home) != p)
            .cloned()
            .collect();
        if kept.len() == roots.len() {
            return Ok(false);
        }
        self.set_roots(kept)?;
        Ok(true)
    }

    fn set_roots(&self, roots: Vec<String>) -> Result<(), String> {
        self.settings
            .patch(&serde_json::json!({"index": {"roots": roots}}), &|_| Ok(()))
            .map_err(|e| e.to_string())?;
        self.request_sync();
        Ok(())
    }
}
