//! Watching roots for changes: `notify` (FSEvents on macOS, inotify on Linux), events
//! collected until the folders are quiet for [`Debounce::quiet`] (or at most
//! [`Debounce::max`]), then handed over as one batch of distinct paths.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};

use notify::{RecursiveMode, Watcher as _};

/// Debounce timing.
#[derive(Debug, Clone, Copy)]
pub struct Debounce {
    /// Hand over a batch once no event came for this long.
    pub quiet: Duration,
    /// Hand over a batch at the latest this long after its first event.
    pub max: Duration,
}

impl Default for Debounce {
    /// 1.5 s quiet, 10 s at most.
    fn default() -> Debounce {
        Debounce {
            quiet: Duration::from_millis(1500),
            max: Duration::from_secs(10),
        }
    }
}

/// A running watcher; dropping it stops watching (the batch thread ends with it).
pub struct Watcher {
    _inner: notify::RecommendedWatcher,
    /// Roots that could not be watched, with the reason.
    pub failed: Vec<(PathBuf, String)>,
}

/// Watch `roots` recursively; `on_batch` gets each debounced batch of changed paths on a
/// background thread.
pub fn watch(
    roots: &[PathBuf],
    debounce: Debounce,
    on_batch: impl Fn(Vec<PathBuf>) + Send + 'static,
) -> notify::Result<Watcher> {
    let (tx, rx) = mpsc::channel::<PathBuf>();
    let mut w = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
        if let Ok(ev) = res {
            if matches!(ev.kind, notify::EventKind::Access(_)) {
                return;
            }
            for p in ev.paths {
                let _ = tx.send(p);
            }
        }
    })?;
    let mut failed = Vec::new();
    for r in roots {
        if let Err(e) = w.watch(r, RecursiveMode::Recursive) {
            tracing::warn!(root = %r.display(), "file index: cannot watch: {e}");
            failed.push((r.clone(), e.to_string()));
        }
    }
    std::thread::Builder::new()
        .name("lh-index-watch".into())
        .spawn(move || {
            loop {
                // wait for the first event of a batch; the sender is gone when the watcher is
                let Ok(first) = rx.recv() else { return };
                let mut batch: BTreeSet<PathBuf> = BTreeSet::from([first]);
                let started = Instant::now();
                loop {
                    let left = debounce.max.saturating_sub(started.elapsed());
                    if left.is_zero() {
                        break;
                    }
                    match rx.recv_timeout(debounce.quiet.min(left)) {
                        Ok(p) => {
                            batch.insert(p);
                        }
                        Err(RecvTimeoutError::Timeout) => break,
                        Err(RecvTimeoutError::Disconnected) => {
                            on_batch(batch.into_iter().collect());
                            return;
                        }
                    }
                }
                on_batch(batch.into_iter().collect());
            }
        })
        .map_err(|e| notify::Error::generic(&e.to_string()))?;
    Ok(Watcher { _inner: w, failed })
}
