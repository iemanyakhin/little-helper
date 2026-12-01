//! Secrets (API keys) in the OS secret store (spec: platform-secrets).
//!
//! macOS: Keychain; Linux: Secret Service (GNOME Keyring, KWallet) over D-Bus. Everything is stored
//! under service [`SERVICE`] with one account per secret.
//!
//! Tests never touch the real store. `LH_SECRET_STORE=memory` selects [`MemoryStore`]; when
//! `LH_HOME` is also set the memory store is persisted to `$LH_HOME/secrets.test.json` (plain text,
//! test-only) so that separate CLI processes share it.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Service name of every Little Helper secret in the OS store.
pub const SERVICE: &str = "little-helper";

/// Environment switch that replaces the OS store (tests only).
pub const STORE_ENV: &str = "LH_SECRET_STORE";

/// Failure of a secret store operation. "Not found" is not an error: reads return `Ok(None)`.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SecretError {
    #[error(
        "secret store is unavailable ({0}); use an `env:<VAR>` key source in providers.yaml instead"
    )]
    Unavailable(String),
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

/// Pick the store from explicit inputs: the value of `LH_SECRET_STORE` and of `LH_HOME`.
pub fn select(store_env: Option<&str>, lh_home: Option<&str>) -> Result<Box<dyn SecretStore>> {
    match store_env.filter(|s| !s.is_empty()) {
        None | Some("os") => Ok(Box::new(OsStore::new())),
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
        select(Some("memory"), Some(home))
            .unwrap()
            .set("kimi", "sk-test-value")
            .unwrap();
        let again = select(Some("memory"), Some(home)).unwrap();
        assert_eq!(again.kind(), "memory");
        assert_eq!(again.get("kimi").unwrap().as_deref(), Some("sk-test-value"));
    }

    #[test]
    fn select_defaults_to_os_and_rejects_unknown() {
        assert_eq!(select(None, None).unwrap().kind(), "os");
        assert_eq!(select(Some("memory"), None).unwrap().kind(), "memory");
        assert!(select(Some("plaintext"), None).is_err());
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
