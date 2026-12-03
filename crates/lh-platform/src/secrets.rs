//! Secrets (API keys) in the OS secret store (spec: platform-secrets).
//!
//! macOS: Keychain; Linux: Secret Service (GNOME Keyring, KWallet) over D-Bus. Everything is stored
//! in one item, service [`SERVICE`], account [`vault::VAULT_ACCOUNT`] ([`VaultStore`]): a new
//! self-signed `lhd` build then costs one Keychain approval, not one per secret. Per-account items
//! of older versions are migrated into it.
//!
//! Tests never touch the real store. `LH_SECRET_STORE=memory` selects [`MemoryStore`]; when
//! `LH_HOME` is also set the memory store is persisted to `$LH_HOME/secrets.test.json` (plain text,
//! test-only) so that separate CLI processes share it.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use zeroize::Zeroizing;

pub mod vault;

pub use vault::{VaultStatus, VaultStore};

/// Service name of every Little Helper secret in the OS store.
pub const SERVICE: &str = "little-helper";

/// Environment switch that replaces the OS store (tests only).
pub const STORE_ENV: &str = "LH_SECRET_STORE";

/// Environment override of [`DEFAULT_TIMEOUT`], in whole seconds (spec: "Secret access timeout").
pub const TIMEOUT_ENV: &str = "LH_SECRET_TIMEOUT_S";

/// How long one OS secret-store call may block (e.g. on an unanswered Keychain dialog).
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);

/// Failure of a secret store operation. "Not found" is not an error: reads return `Ok(None)`.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SecretError {
    #[error(
        "secret store is unavailable ({0}); use an `env:<VAR>` key source in providers.yaml instead"
    )]
    Unavailable(String),
    /// The OS call did not return in time; almost always an unanswered approval dialog.
    #[error("{0}")]
    Timeout(String),
    #[error("secret store error: {0}")]
    Other(String),
}

pub type Result<T, E = SecretError> = std::result::Result<T, E>;

/// A place to keep secrets. Implementations must never log values.
pub trait SecretStore: Send + Sync {
    /// Read a secret; `Ok(None)` when it was never stored.
    fn get(&self, account: &str) -> Result<Option<String>>;
    fn set(&self, account: &str, value: &str) -> Result<()>;
    /// Delete a secret; returns whether it existed.
    fn delete(&self, account: &str) -> Result<bool>;
    /// Short name for diagnostics (`"os"`, `"memory"`).
    fn kind(&self) -> &'static str;
    /// Read the store and migrate the named old per-account items (the vault; others: nothing).
    fn load(&self, _legacy_accounts: &[String]) -> Result<()> {
        Ok(())
    }
    /// State of the single-item vault, for stores that are one ([`VaultStore`]).
    fn vault_status(&self) -> Option<VaultStatus> {
        None
    }
}

/// The OS secret store via the `keyring` crate.
#[derive(Debug, Clone)]
pub struct OsStore {
    service: String,
}

impl OsStore {
    pub fn new() -> OsStore {
        OsStore::with_service(SERVICE)
    }

    /// A store under another service name (used by the ignored real-Keychain test).
    pub fn with_service(service: &str) -> OsStore {
        OsStore {
            service: service.to_string(),
        }
    }

    fn entry(&self, account: &str) -> Result<keyring::Entry> {
        keyring::Entry::new(&self.service, account).map_err(map_keyring_error)
    }
}

impl Default for OsStore {
    fn default() -> Self {
        OsStore::new()
    }
}

impl SecretStore for OsStore {
    fn get(&self, account: &str) -> Result<Option<String>> {
        match self.entry(account)?.get_password() {
            Ok(v) => Ok(Some(v)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(map_keyring_error(e)),
        }
    }

    fn set(&self, account: &str, value: &str) -> Result<()> {
        self.entry(account)?
            .set_password(value)
            .map_err(map_keyring_error)
    }

    fn delete(&self, account: &str) -> Result<bool> {
        match self.entry(account)?.delete_credential() {
            Ok(()) => Ok(true),
            Err(keyring::Error::NoEntry) => Ok(false),
            Err(e) => Err(map_keyring_error(e)),
        }
    }

    fn kind(&self) -> &'static str {
        "os"
    }
}

/// Map a `keyring` error to our classes. Platform failures (no D-Bus, no Secret Service, locked
/// store) mean the store is unavailable. The error text never contains a secret value.
pub fn map_keyring_error(e: keyring::Error) -> SecretError {
    match e {
        keyring::Error::PlatformFailure(inner) | keyring::Error::NoStorageAccess(inner) => {
            SecretError::Unavailable(inner.to_string())
        }
        other => SecretError::Other(other.to_string()),
    }
}

/// Parse `LH_SECRET_TIMEOUT_S`: a positive number of seconds; anything else means the default.
pub fn timeout_from_env(value: Option<&str>) -> Duration {
    value
        .and_then(|v| v.trim().parse::<u64>().ok())
        .filter(|s| *s > 0)
        .map(Duration::from_secs)
        .unwrap_or(DEFAULT_TIMEOUT)
}

/// The text of a [`SecretError::Timeout`], from explicit inputs so both OS variants are testable.
pub fn timeout_message(os: crate::paths::Os, program: &str, timeout: Duration) -> String {
    let secs = timeout.as_secs();
    match os {
        crate::paths::Os::Macos => format!(
            "the secret store did not answer within {secs} s: macOS is probably waiting for Keychain approval \
             (a dialog asking whether `{program}` may access a `{SERVICE}` item); answer it with \
             \"Always Allow\" and retry. To keep the approval across rebuilds the program needs the «Little Helper Dev» signature: \
             `lh service update` signs the service's copy, `scripts/dev-sign.sh` signs builds you run directly"
        ),
        crate::paths::Os::Linux => format!(
            "the secret store did not answer within {secs} s: the Secret Service is probably waiting for the user's approval \
             (an unlock prompt for `{program}`); answer it and retry"
        ),
    }
}

/// File name of the running program, for error messages.
fn program_name() -> String {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_else(|| "this program".into())
}

/// Process-wide permit: at most one secret-store call runs (or hangs) at a time, so a stuck OS
/// call leaves at most one detached thread behind.
static PERMIT: (Mutex<bool>, Condvar) = (Mutex::new(false), Condvar::new());

struct Permit;

impl Permit {
    fn acquire(deadline: Instant) -> Option<Permit> {
        let (lock, cv) = &PERMIT;
        let mut busy = lock.lock().unwrap_or_else(|e| e.into_inner());
        while *busy {
            let left = deadline.checked_duration_since(Instant::now())?;
            busy = cv
                .wait_timeout(busy, left)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
        *busy = true;
        Some(Permit)
    }
}

impl Drop for Permit {
    fn drop(&mut self) {
        let (lock, cv) = &PERMIT;
        *lock.lock().unwrap_or_else(|e| e.into_inner()) = false;
        cv.notify_one();
    }
}

/// Run a blocking secret-store call on a helper thread and wait at most `timeout` for it.
///
/// On timeout the thread is detached: the OS call may still finish later and its result is
/// dropped. The call is never retried. Waiting for a call that another thread left hanging
/// counts against the same deadline.
pub fn with_timeout<T, F>(timeout: Duration, op: F) -> Result<T>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T> + Send + 'static,
{
    let deadline = Instant::now() + timeout;
    let timed_out = || {
        SecretError::Timeout(timeout_message(
            crate::paths::Os::current(),
            &program_name(),
            timeout,
        ))
    };
    let permit = Permit::acquire(deadline).ok_or_else(timed_out)?;
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    std::thread::Builder::new()
        .name("lh-secret-store".into())
        .spawn(move || {
            let r = op();
            drop(permit);
            let _ = tx.send(r);
        })
        .map_err(|e| SecretError::Other(format!("cannot start secret-store thread: {e}")))?;
    let left = deadline.saturating_duration_since(Instant::now());
    match rx.recv_timeout(left) {
        Ok(r) => r,
        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => Err(timed_out()),
        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => Err(SecretError::Other(
            "secret-store thread ended without a result".into(),
        )),
    }
}

/// A store whose every call goes through [`with_timeout`]. Wraps the OS store in production.
pub struct TimeoutStore {
    inner: Arc<dyn SecretStore>,
    timeout: Duration,
}

impl TimeoutStore {
    pub fn new(inner: Arc<dyn SecretStore>, timeout: Duration) -> TimeoutStore {
        TimeoutStore { inner, timeout }
    }

    fn call<T: Send + 'static>(
        &self,
        f: impl FnOnce(&dyn SecretStore) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        let inner = self.inner.clone();
        with_timeout(self.timeout, move || f(inner.as_ref()))
    }
}

impl SecretStore for TimeoutStore {
    fn get(&self, account: &str) -> Result<Option<String>> {
        let account = account.to_string();
        self.call(move |s| s.get(&account))
    }

    fn set(&self, account: &str, value: &str) -> Result<()> {
        let (account, value) = (account.to_string(), Zeroizing::new(value.to_string()));
        self.call(move |s| s.set(&account, &value))
    }

    fn delete(&self, account: &str) -> Result<bool> {
        let account = account.to_string();
        self.call(move |s| s.delete(&account))
    }

    fn kind(&self) -> &'static str {
        self.inner.kind()
    }
}

/// In-memory store for tests, optionally persisted to a JSON file.
#[derive(Debug, Default)]
pub struct MemoryStore {
    map: Mutex<BTreeMap<String, String>>,
    file: Option<PathBuf>,
}

impl MemoryStore {
    pub fn new() -> MemoryStore {
        MemoryStore::default()
    }

    /// A memory store that loads from and saves to `file` (created on first write).
    pub fn persisted(file: &Path) -> Result<MemoryStore> {
        let map = match std::fs::read(file) {
            Ok(bytes) => serde_json::from_slice(&bytes)
                .map_err(|e| SecretError::Other(format!("{}: {e}", file.display())))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => BTreeMap::new(),
            Err(e) => return Err(SecretError::Other(format!("{}: {e}", file.display()))),
        };
        Ok(MemoryStore {
            map: Mutex::new(map),
            file: Some(file.to_path_buf()),
        })
    }

    fn save(&self, map: &BTreeMap<String, String>) -> Result<()> {
        let Some(file) = &self.file else {
            return Ok(());
        };
        let io = |e: std::io::Error| SecretError::Other(format!("{}: {e}", file.display()));
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir).map_err(io)?;
        }
        let json = serde_json::to_vec(map).map_err(|e| SecretError::Other(e.to_string()))?;
        std::fs::write(file, json).map_err(io)
    }
}

impl SecretStore for MemoryStore {
    fn get(&self, account: &str) -> Result<Option<String>> {
        Ok(self.map.lock().expect("secret map").get(account).cloned())
    }

    fn set(&self, account: &str, value: &str) -> Result<()> {
        let mut map = self.map.lock().expect("secret map");
        map.insert(account.to_string(), value.to_string());
        self.save(&map)
    }

    fn delete(&self, account: &str) -> Result<bool> {
        let mut map = self.map.lock().expect("secret map");
        let existed = map.remove(account).is_some();
        self.save(&map)?;
        Ok(existed)
    }

    fn kind(&self) -> &'static str {
        "memory"
    }
}

/// Pick the store from explicit inputs: the value of `LH_SECRET_STORE` and of `LH_HOME`. The OS
/// store is the single-item [`VaultStore`] over a [`TimeoutStore`] with `timeout` (each OS call
/// times out on its own).
pub fn select(
    store_env: Option<&str>,
    lh_home: Option<&str>,
    timeout: Duration,
) -> Result<Box<dyn SecretStore>> {
    match store_env.filter(|s| !s.is_empty()) {
        None | Some("os") => Ok(Box::new(VaultStore::new(Arc::new(TimeoutStore::new(
            Arc::new(OsStore::new()),
            timeout,
        ))))),
        Some("memory") => match lh_home.filter(|s| !s.is_empty()) {
            Some(home) => Ok(Box::new(MemoryStore::persisted(
                &Path::new(home).join("secrets.test.json"),
            )?)),
            None => Ok(Box::new(MemoryStore::new())),
        },
        Some(other) => Err(SecretError::Other(format!(
            "unknown {STORE_ENV} value `{other}` (expected `os` or `memory`)"
        ))),
    }
}

/// The store for the current process (OS store unless `LH_SECRET_STORE` says otherwise).
pub fn default_store() -> Result<Box<dyn SecretStore>> {
    select(
        std::env::var(STORE_ENV).ok().as_deref(),
        std::env::var("LH_HOME").ok().as_deref(),
        timeout_from_env(std::env::var(TIMEOUT_ENV).ok().as_deref()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn store_and_read_back() {
        let s = MemoryStore::new();
        s.set("kimi", "sk-test-value").unwrap();
        assert_eq!(s.get("kimi").unwrap().as_deref(), Some("sk-test-value"));
    }

    #[test]
    fn missing_secret() {
        let s = MemoryStore::new();
        // "not found" is Ok(None), distinct from Err(store failure)
        assert_eq!(s.get("openai"), Ok(None));
    }

    #[test]
    fn delete() {
        let s = MemoryStore::new();
        s.set("kimi", "sk-test-value").unwrap();
        assert!(s.delete("kimi").unwrap());
        assert_eq!(s.get("kimi"), Ok(None));
        assert!(!s.delete("kimi").unwrap());
    }

    #[test]
    fn headless_linux_without_secret_service() {
        // What keyring reports when D-Bus / Secret Service is not running.
        let e = map_keyring_error(keyring::Error::PlatformFailure(
            "org.freedesktop.DBus.Error.ServiceUnknown: The name org.freedesktop.secrets was not provided"
                .into(),
        ));
        assert!(matches!(e, SecretError::Unavailable(_)));
        let msg = e.to_string();
        assert!(msg.contains("secret store is unavailable"), "{msg}");
        assert!(msg.contains("env:"), "{msg}");
        let e = map_keyring_error(keyring::Error::NoStorageAccess("locked".into()));
        assert!(matches!(e, SecretError::Unavailable(_)));
    }

    #[test]
    fn persisted_memory_store_is_shared_between_instances() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().to_str().unwrap();
        select(Some("memory"), Some(home), DEFAULT_TIMEOUT)
            .unwrap()
            .set("kimi", "sk-test-value")
            .unwrap();
        let again = select(Some("memory"), Some(home), DEFAULT_TIMEOUT).unwrap();
        assert_eq!(again.kind(), "memory");
        assert_eq!(again.get("kimi").unwrap().as_deref(), Some("sk-test-value"));
    }

    #[test]
    fn select_defaults_to_os_and_rejects_unknown() {
        let t = DEFAULT_TIMEOUT;
        let os = select(None, None, t).unwrap();
        assert_eq!(os.kind(), "os");
        // The OS store is the single-item vault; nothing is read until it is used.
        let v = os.vault_status().unwrap();
        assert!(!v.loaded && v.items == 0);
        assert_eq!(select(Some("memory"), None, t).unwrap().kind(), "memory");
        assert!(select(Some("plaintext"), None, t).is_err());
    }

    /// A store whose reads block like an unanswered Keychain dialog.
    struct SlowStore(Duration);

    impl SecretStore for SlowStore {
        fn get(&self, _: &str) -> Result<Option<String>> {
            std::thread::sleep(self.0);
            Ok(Some("late".into()))
        }
        fn set(&self, _: &str, _: &str) -> Result<()> {
            std::thread::sleep(self.0);
            Ok(())
        }
        fn delete(&self, _: &str) -> Result<bool> {
            Ok(false)
        }
        fn kind(&self) -> &'static str {
            "slow"
        }
    }

    /// platform-secrets "Keychain dialog unanswered" (store part; the model-request part is in
    /// lh-models/tests/client.rs).
    #[test]
    fn keychain_dialog_unanswered() {
        let s = TimeoutStore::new(
            Arc::new(SlowStore(Duration::from_millis(1500))),
            Duration::from_secs(1),
        );
        let started = Instant::now();
        let e = s.get("openrouter").unwrap_err();
        let waited = started.elapsed();
        assert!(matches!(e, SecretError::Timeout(_)), "{e:?}");
        assert!(
            waited >= Duration::from_secs(1) && waited < Duration::from_millis(1400),
            "{waited:?}"
        );
        let msg = e.to_string();
        let program = program_name();
        assert!(msg.contains(&format!("`{program}`")), "{msg}");
        if cfg!(target_os = "macos") {
            assert!(msg.contains("Keychain approval"), "{msg}");
        }
        // The detached call finishes later and releases the permit; the next call works.
        let fast = TimeoutStore::new(Arc::new(MemoryStore::new()), Duration::from_secs(5));
        assert_eq!(fast.get("x"), Ok(None));
    }

    #[test]
    fn timeout_message_names_program_and_approval() {
        let t = Duration::from_secs(30);
        let m = timeout_message(crate::paths::Os::Macos, "lhd", t);
        assert!(
            m.contains("Keychain approval") && m.contains("`lhd`") && m.contains("30 s"),
            "{m}"
        );
        assert!(m.contains("scripts/dev-sign.sh"), "{m}");
        assert!(m.contains("lh service update"), "{m}");
        let l = timeout_message(crate::paths::Os::Linux, "lhd", t);
        assert!(l.contains("approval") && l.contains("`lhd`"), "{l}");
    }

    #[test]
    fn timeout_env() {
        assert_eq!(timeout_from_env(None), DEFAULT_TIMEOUT);
        assert_eq!(timeout_from_env(Some("2")), Duration::from_secs(2));
        assert_eq!(timeout_from_env(Some("0")), DEFAULT_TIMEOUT);
        assert_eq!(timeout_from_env(Some("soon")), DEFAULT_TIMEOUT);
    }

    #[test]
    fn timeout_store_passes_results_through() {
        let s = TimeoutStore::new(Arc::new(MemoryStore::new()), DEFAULT_TIMEOUT);
        s.set("kimi", "sk-test-value").unwrap();
        assert_eq!(s.get("kimi").unwrap().as_deref(), Some("sk-test-value"));
        assert!(s.delete("kimi").unwrap());
        assert_eq!(s.kind(), "memory");
    }

    /// Touches the real OS store under a separate service name. Run manually:
    /// `cargo test -p lh-platform -- --ignored real_os_store_roundtrip`.
    #[test]
    #[ignore = "uses the real Keychain / Secret Service"]
    fn real_os_store_roundtrip() {
        let s = OsStore::with_service("little-helper-test");
        let account = format!("roundtrip-{}", std::process::id());
        s.set(&account, "not-a-real-secret").unwrap();
        assert_eq!(
            s.get(&account).unwrap().as_deref(),
            Some("not-a-real-secret")
        );
        assert!(s.delete(&account).unwrap());
        assert_eq!(s.get(&account).unwrap(), None);
    }
}
