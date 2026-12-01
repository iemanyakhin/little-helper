//! Single-owner lock of a memory store (spec: memory-graph-store, "Storage location and
//! ownership"): an exclusive advisory lock (`flock` on Unix) on `<store>.lock`, held for the
//! lifetime of the engine. A second open, in this or another process, fails with
//! [`Error::Locked`] naming the store and the lock file.

use std::fs::{File, OpenOptions, TryLockError};
use std::path::{Path, PathBuf};

use crate::{Error, Result};

/// A held lock; released on drop.
#[derive(Debug)]
pub struct StoreLock {
    _file: File,
    path: PathBuf,
}

impl StoreLock {
    pub fn path(&self) -> &Path {
        &self.path
    }
}

/// The lock file of a store: `<store>.lock` next to it.
pub fn lock_path(store: &Path) -> PathBuf {
    let mut name = store.file_name().unwrap_or_default().to_os_string();
    name.push(".lock");
    store.with_file_name(name)
}

/// Take the exclusive lock of `store` without waiting.
pub fn acquire(store: &Path) -> Result<StoreLock> {
    let path = lock_path(store);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)
            .map_err(|e| Error::Store(format!("cannot create {}: {e}", dir.display())))?;
    }
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&path)
        .map_err(|e| Error::Store(format!("cannot open {}: {e}", path.display())))?;
    match file.try_lock() {
        Ok(()) => Ok(StoreLock { _file: file, path }),
        Err(TryLockError::WouldBlock) => Err(Error::Locked {
            path: store.display().to_string(),
            detail: format!("lock {} is held", path.display()),
        }),
        Err(TryLockError::Error(e)) => {
            Err(Error::Store(format!("cannot lock {}: {e}", path.display())))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn second_lock_fails_until_released() {
        let t = tempfile::tempdir().unwrap();
        let store = t.path().join("memory").join("memory.db");
        let a = acquire(&store).unwrap();
        let e = acquire(&store).unwrap_err().to_string();
        assert!(
            e.contains("memory.db") && e.contains("memory.db.lock"),
            "{e}"
        );
        drop(a);
        acquire(&store).unwrap();
    }
}
