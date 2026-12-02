//! All secrets in one OS secret-store item (spec: platform-secrets "Single vault item", design of
//! `keychain-single-item-vault`).
//!
//! macOS binds Keychain access of self-signed builds to their code hash, so every new `lhd` build
//! asks once per item. Keeping every secret in one item (service [`super::SERVICE`], account
//! [`VAULT_ACCOUNT`], value: versioned JSON `{ "version", "secrets": { account: value },
//! "migrated": [account…] }`) makes that one dialog per build. The item is read once into memory
//! (values zeroized when dropped) and every change replaces the whole item, read back before the
//! in-memory copy changes.
//!
//! Older versions stored one item per account. Those are migrated: read once, written into the
//! vault, and deleted only after the vault write was read back. [`VaultStore::load`] migrates the
//! accounts the daemon knows at start; any other account is looked up once per process on first
//! use (a missing item never prompts).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use super::{Result, SecretError, SecretStore};

/// Account of the vault item.
pub const VAULT_ACCOUNT: &str = "vault";

/// Format version this build writes and reads.
pub const VAULT_VERSION: u32 = 1;

/// What `lh doctor` (through the daemon) shows about the vault. Never contains values.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VaultStatus {
    /// The vault item was read (or found missing) in this process.
    pub loaded: bool,
    /// The vault item exists in the OS store.
    pub exists: bool,
    /// Format version of the item (0 when it does not exist).
    pub version: u32,
    /// Number of secrets in the vault.
    pub items: usize,
    /// Accounts ever migrated from per-account items (names only).
    pub migrated: Vec<String>,
    /// Old per-account items that were copied into the vault but could not be deleted.
    pub legacy_left: Vec<String>,
    /// Why the last load or migration failed, if it did.
    pub error: Option<String>,
}

/// Serialized form of the vault item (borrowed for writing).
#[derive(Serialize)]
struct VaultOut<'a> {
    version: u32,
    secrets: BTreeMap<&'a str, &'a str>,
    migrated: &'a BTreeSet<String>,
}

#[derive(Deserialize)]
struct VaultIn {
    version: u32,
    #[serde(default)]
    secrets: BTreeMap<String, String>,
    #[serde(default)]
    migrated: BTreeSet<String>,
}

/// The decrypted vault in memory. Values are zeroized when dropped (also the copies made for a
/// write, which are dropped after it).
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Vault {
    secrets: BTreeMap<String, Zeroizing<String>>,
    migrated: BTreeSet<String>,
}

impl std::fmt::Debug for Vault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Vault")
            .field("accounts", &self.secrets.keys().collect::<Vec<_>>())
            .field("values", &"<redacted>")
            .finish()
    }
}

impl Vault {
    /// Parse the item value. A newer format version is refused (and never overwritten).
    pub fn parse(text: &str) -> Result<Vault> {
        let v: VaultIn = serde_json::from_str(text).map_err(|e| {
            // serde_json errors name a position, never the content.
            SecretError::Other(format!("the secret vault item is not valid JSON: {e}"))
        })?;
        if v.version == 0 || v.version > VAULT_VERSION {
            return Err(SecretError::Other(format!(
                "the secret vault has format version {} but this build reads version {VAULT_VERSION}; update Little Helper",
                v.version
            )));
        }
        Ok(Vault {
            secrets: v
                .secrets
                .into_iter()
                .map(|(k, v)| (k, Zeroizing::new(v)))
                .collect(),
            migrated: v.migrated,
        })
    }

    /// The item value, in a buffer that is zeroized when dropped.
    pub fn to_json(&self) -> Zeroizing<String> {
        let size: usize = self
            .secrets
            .iter()
            .map(|(k, v)| k.len() + v.len() + 8)
            .sum();
        let mut buf = Zeroizing::new(Vec::with_capacity(size * 2 + 256));
        let out = VaultOut {
            version: VAULT_VERSION,
            secrets: self
                .secrets
                .iter()
                .map(|(k, v)| (k.as_str(), v.as_str()))
                .collect(),
            migrated: &self.migrated,
        };
        serde_json::to_writer(&mut *buf, &out).expect("vault serializes");
        Zeroizing::new(String::from_utf8(std::mem::take(&mut *buf)).expect("json is utf-8"))
    }

    pub fn get(&self, account: &str) -> Option<&str> {
        self.secrets.get(account).map(|v| v.as_str())
    }

    pub fn len(&self) -> usize {
        self.secrets.len()
    }

    pub fn is_empty(&self) -> bool {
        self.secrets.is_empty()
    }

    /// Overwrite every value with zeros and forget all secrets (also done on drop).
    pub fn wipe(&mut self) {
        // Dropping a `Zeroizing<String>` zeroizes its buffer.
        self.secrets.clear();
    }
}

#[derive(Default)]
struct State {
    /// `None` until the item was read successfully.
    vault: Option<Vault>,
    exists: bool,
    /// Accounts whose old per-account item was looked up in this process.
    checked: BTreeSet<String>,
    legacy_left: BTreeSet<String>,
    error: Option<String>,
}

/// A [`SecretStore`] that keeps all secrets in one item of `backend` (the OS store, wrapped in a
/// timeout). Calls are serialized: a change holds the lock until the item is written and read
/// back, so concurrent writers never lose each other's changes.
pub struct VaultStore {
    backend: Arc<dyn SecretStore>,
    state: Mutex<State>,
}

impl VaultStore {
    pub fn new(backend: Arc<dyn SecretStore>) -> VaultStore {
        VaultStore {
            backend,
            state: Mutex::new(State::default()),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Read the vault item unless it is already in memory.
    fn ensure_loaded<'a>(&self, st: &'a mut State) -> Result<&'a mut Vault> {
        if st.vault.is_none() {
            let read = self.backend.get(VAULT_ACCOUNT).and_then(|raw| match raw {
                Some(text) => {
                    let text = Zeroizing::new(text);
                    Vault::parse(&text).map(|v| (v, true))
                }
                None => Ok((Vault::default(), false)),
            });
            match read {
                Ok((v, exists)) => {
                    st.vault = Some(v);
                    st.exists = exists;
                    st.error = None;
                }
                Err(e) => {
                    st.error = Some(e.to_string());
                    return Err(e);
                }
            }
        }
        Ok(st.vault.as_mut().expect("loaded"))
    }

    /// Write `next` as the whole item and read it back; only then does it replace the copy in
    /// memory. On any failure memory (and the old per-account items) stay as they were.
    fn commit(&self, st: &mut State, next: Vault) -> Result<()> {
        let json = next.to_json();
        self.backend.set(VAULT_ACCOUNT, &json)?;
        let back = self.backend.get(VAULT_ACCOUNT)?.map(Zeroizing::new);
        match back.as_deref().map(|t| Vault::parse(t)) {
            Some(Ok(v)) if v == next => {}
            Some(Err(e)) => return Err(e),
            _ => {
                return Err(SecretError::Other(
                    "the secret vault did not read back as written; nothing changed".into(),
                ));
            }
        }
        st.vault = Some(next);
        st.exists = true;
        Ok(())
    }

    /// Move the old per-account items of `accounts` (those not yet in the vault and not yet
    /// looked up in this process) into the vault. Each old item is read once; old items are
    /// deleted only after the vault write was read back. A timeout stops the migration (it is
    /// not retried in this call; the account is looked up again on its next use).
    fn migrate(&self, st: &mut State, accounts: &[&str]) -> Result<()> {
        let vault = self.ensure_loaded(st)?.clone();
        let mut found: Vec<(String, Zeroizing<String>)> = Vec::new();
        let mut first_error = None;
        for &a in accounts {
            if a == VAULT_ACCOUNT || st.checked.contains(a) || found.iter().any(|(f, _)| f == a) {
                continue;
            }
            if vault.migrated.contains(a) {
                // Copied earlier, but the old item may have survived (a failed delete, or a
                // write that landed although its read-back failed): delete it without reading.
                st.checked.insert(a.to_string());
                if self.backend.delete(a).is_ok() {
                    st.legacy_left.remove(a);
                } else {
                    st.legacy_left.insert(a.to_string());
                }
                continue;
            }
            if vault.secrets.contains_key(a) {
                st.checked.insert(a.to_string());
                continue;
            }
            match self.backend.get(a) {
                Ok(Some(v)) => found.push((a.to_string(), Zeroizing::new(v))),
                Ok(None) => {
                    st.checked.insert(a.to_string());
                }
                Err(e) => {
                    let stop = matches!(e, SecretError::Timeout(_));
                    first_error.get_or_insert(e);
                    if stop {
                        break;
                    }
                }
            }
        }
        if !found.is_empty() {
            let mut next = vault;
            for (a, v) in &found {
                next.secrets.insert(a.clone(), v.clone());
                next.migrated.insert(a.clone());
            }
            if let Err(e) = self.commit(st, next) {
                st.error = Some(format!("cannot migrate old secret items: {e}"));
                return Err(e);
            }
            for (a, _) in &found {
                st.checked.insert(a.clone());
                match self.backend.delete(a) {
                    Ok(_) => {
                        st.legacy_left.remove(a);
                    }
                    Err(_) => {
                        st.legacy_left.insert(a.clone());
                    }
                }
            }
        }
        match first_error {
            Some(e) => {
                st.error = Some(format!("cannot read an old secret item: {e}"));
                Err(e)
            }
            None => Ok(()),
        }
    }

    /// The per-account lookup before any operation on `account`.
    fn legacy(&self, st: &mut State, account: &str) -> Result<()> {
        self.ensure_loaded(st)?;
        if st.checked.contains(account) {
            return Ok(());
        }
        self.migrate(st, &[account])
    }
}

impl SecretStore for VaultStore {
    fn get(&self, account: &str) -> Result<Option<String>> {
        let mut st = self.lock();
        self.legacy(&mut st, account)?;
        Ok(self
            .ensure_loaded(&mut st)?
            .get(account)
            .map(str::to_string))
    }

    fn set(&self, account: &str, value: &str) -> Result<()> {
        let mut st = self.lock();
        self.legacy(&mut st, account)?;
        let mut next = self.ensure_loaded(&mut st)?.clone();
        if next.get(account) == Some(value) {
            return Ok(());
        }
        next.secrets
            .insert(account.to_string(), Zeroizing::new(value.to_string()));
        self.commit(&mut st, next)
    }

    fn delete(&self, account: &str) -> Result<bool> {
        let mut st = self.lock();
        self.legacy(&mut st, account)?;
        let mut next = self.ensure_loaded(&mut st)?.clone();
        if next.secrets.remove(account).is_none() {
            return Ok(false);
        }
        self.commit(&mut st, next)?;
        Ok(true)
    }

    fn kind(&self) -> &'static str {
        self.backend.kind()
    }

    fn load(&self, legacy_accounts: &[String]) -> Result<()> {
        let mut st = self.lock();
        let accounts: Vec<&str> = legacy_accounts.iter().map(String::as_str).collect();
        self.migrate(&mut st, &accounts)
    }

    fn vault_status(&self) -> Option<VaultStatus> {
        let st = self.lock();
        let (items, migrated) = st
            .vault
            .as_ref()
            .map(|v| (v.len(), v.migrated.iter().cloned().collect()))
            .unwrap_or_default();
        Some(VaultStatus {
            loaded: st.vault.is_some(),
            exists: st.exists,
            version: if st.exists { VAULT_VERSION } else { 0 },
            items,
            migrated,
            legacy_left: st.legacy_left.iter().cloned().collect(),
            error: st.error.clone(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::secrets::MemoryStore;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// A backend that counts reads of each account and can fail writes or corrupt read-backs.
    #[derive(Default)]
    struct Fake {
        inner: MemoryStore,
        reads: Mutex<BTreeMap<String, usize>>,
        fail_set: std::sync::atomic::AtomicBool,
        corrupt_readback: std::sync::atomic::AtomicBool,
        fail_delete: std::sync::atomic::AtomicBool,
        timeout_on: Mutex<Option<String>>,
        writes: AtomicUsize,
    }

    impl Fake {
        fn reads(&self, a: &str) -> usize {
            self.reads.lock().unwrap().get(a).copied().unwrap_or(0)
        }
        fn raw(&self, a: &str) -> Option<String> {
            self.inner.get(a).unwrap()
        }
    }

    impl SecretStore for Fake {
        fn get(&self, account: &str) -> Result<Option<String>> {
            *self
                .reads
                .lock()
                .unwrap()
                .entry(account.to_string())
                .or_default() += 1;
            if self.timeout_on.lock().unwrap().as_deref() == Some(account) {
                return Err(SecretError::Timeout("approval".into()));
            }
            if account == VAULT_ACCOUNT && self.corrupt_readback.load(Ordering::SeqCst) {
                return Ok(Some(
                    r#"{"version":1,"secrets":{"other":"x"},"migrated":[]}"#.into(),
                ));
            }
            self.inner.get(account)
        }
        fn set(&self, account: &str, value: &str) -> Result<()> {
            if self.fail_set.load(Ordering::SeqCst) {
                return Err(SecretError::Other("write refused".into()));
            }
            self.writes.fetch_add(1, Ordering::SeqCst);
            self.inner.set(account, value)
        }
        fn delete(&self, account: &str) -> Result<bool> {
            if self.fail_delete.load(Ordering::SeqCst) {
                return Err(SecretError::Other("delete refused".into()));
            }
            self.inner.delete(account)
        }
        fn kind(&self) -> &'static str {
            "os"
        }
    }

    fn legacy_backend() -> Arc<Fake> {
        let f = Arc::new(Fake::default());
        f.inner.set("chatgpt:app_1", "{\"token\":\"t1\"}").unwrap();
        f.inner.set("openrouter", "sk-or-1").unwrap();
        f.inner.set("telegram", "123:abc").unwrap();
        f
    }

    fn accounts(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    /// platform-secrets "Store and read back" / "Missing secret" / "Delete" on the vault.
    #[test]
    fn vault_store_round_trip() {
        let f = Arc::new(Fake::default());
        let s = VaultStore::new(f.clone());
        assert_eq!(s.get("openai"), Ok(None));
        s.set("kimi", "sk-test-value").unwrap();
        assert_eq!(s.get("kimi").unwrap().as_deref(), Some("sk-test-value"));
        // One item holds everything.
        let raw = f.raw(VAULT_ACCOUNT).unwrap();
        assert!(raw.contains("\"version\":1"), "{raw}");
        assert_eq!(f.raw("kimi"), None);
        assert!(s.delete("kimi").unwrap());
        assert_eq!(s.get("kimi"), Ok(None));
        assert!(!s.delete("kimi").unwrap());
        // A new process reads the same item.
        let again = VaultStore::new(f.clone());
        again.set("a", "1").unwrap();
        assert_eq!(VaultStore::new(f).get("a").unwrap().as_deref(), Some("1"));
    }

    /// platform-secrets "Read once at start": after loading, reads come from memory.
    #[test]
    fn vault_is_read_once() {
        let f = Arc::new(Fake::default());
        VaultStore::new(f.clone()).set("kimi", "v").unwrap();
        let before = f.reads(VAULT_ACCOUNT);
        let s = VaultStore::new(f.clone());
        s.load(&[]).unwrap();
        for _ in 0..5 {
            assert_eq!(s.get("kimi").unwrap().as_deref(), Some("v"));
        }
        assert_eq!(f.reads(VAULT_ACCOUNT), before + 1);
    }

    /// platform-secrets "Migrate per-account items".
    #[test]
    fn migrate_per_account_items() {
        let f = legacy_backend();
        let s = VaultStore::new(f.clone());
        s.load(&accounts(&[
            "telegram",
            "openrouter",
            "chatgpt:app_1",
            "openai",
        ]))
        .unwrap();
        // Old items are gone, the vault has them.
        for a in ["telegram", "openrouter", "chatgpt:app_1"] {
            assert_eq!(f.raw(a), None, "{a}");
            assert_eq!(f.reads(a), 1, "{a} read once");
        }
        assert_eq!(s.get("telegram").unwrap().as_deref(), Some("123:abc"));
        assert_eq!(s.get("openrouter").unwrap().as_deref(), Some("sk-or-1"));
        let st = s.vault_status().unwrap();
        assert!(st.loaded && st.exists);
        assert_eq!(st.items, 3);
        assert_eq!(st.migrated, ["chatgpt:app_1", "openrouter", "telegram"]);
        assert!(st.legacy_left.is_empty() && st.error.is_none());
        // One vault write for the whole migration.
        assert_eq!(f.writes.load(Ordering::SeqCst), 1);
        // The next start reads no old item that exists any more.
        let next = VaultStore::new(f.clone());
        next.load(&accounts(&["telegram", "openrouter"])).unwrap();
        assert_eq!(next.get("telegram").unwrap().as_deref(), Some("123:abc"));
        assert_eq!(f.reads("telegram"), 1);
        assert_eq!(f.writes.load(Ordering::SeqCst), 1);
    }

    /// An account the daemon did not know at start is migrated on its first use.
    #[test]
    fn migrate_unknown_account_on_first_use() {
        let f = legacy_backend();
        f.inner.set("calendar:acc1", "pw").unwrap();
        let s = VaultStore::new(f.clone());
        s.load(&accounts(&["telegram"])).unwrap();
        assert_eq!(f.raw("calendar:acc1").as_deref(), Some("pw"));
        assert_eq!(s.get("calendar:acc1").unwrap().as_deref(), Some("pw"));
        assert_eq!(f.raw("calendar:acc1"), None);
        // A missing account is looked up once per process.
        assert_eq!(s.get("nothing"), Ok(None));
        assert_eq!(s.get("nothing"), Ok(None));
        assert_eq!(f.reads("nothing"), 1);
    }

    /// platform-secrets "Failed vault write keeps the old items".
    #[test]
    fn failed_vault_write_keeps_old_items() {
        let f = legacy_backend();
        f.fail_set.store(true, Ordering::SeqCst);
        let s = VaultStore::new(f.clone());
        assert!(s.load(&accounts(&["telegram", "openrouter"])).is_err());
        assert_eq!(f.raw("telegram").as_deref(), Some("123:abc"));
        assert_eq!(f.raw("openrouter").as_deref(), Some("sk-or-1"));
        assert!(s.vault_status().unwrap().error.is_some());
        // A read-back that differs from what was written also keeps them.
        f.fail_set.store(false, Ordering::SeqCst);
        f.corrupt_readback.store(true, Ordering::SeqCst);
        let s = VaultStore::new(f.clone());
        assert!(s.load(&accounts(&["telegram"])).is_err());
        assert_eq!(f.raw("telegram").as_deref(), Some("123:abc"));
        // Once writes work, the migration completes.
        f.corrupt_readback.store(false, Ordering::SeqCst);
        let s = VaultStore::new(f.clone());
        s.load(&accounts(&["telegram", "openrouter"])).unwrap();
        assert_eq!(f.raw("telegram"), None);
        assert_eq!(s.get("openrouter").unwrap().as_deref(), Some("sk-or-1"));
    }

    /// A failed write changes neither the item nor the copy in memory.
    #[test]
    fn failed_write_is_atomic() {
        let f = Arc::new(Fake::default());
        let s = VaultStore::new(f.clone());
        s.set("kimi", "old").unwrap();
        let raw = f.raw(VAULT_ACCOUNT);
        f.fail_set.store(true, Ordering::SeqCst);
        assert!(s.set("kimi", "new").is_err());
        assert!(s.set("other", "x").is_err());
        assert!(s.delete("kimi").is_err());
        assert_eq!(s.get("kimi").unwrap().as_deref(), Some("old"));
        assert_eq!(s.get("other"), Ok(None));
        assert_eq!(f.raw(VAULT_ACCOUNT), raw);
    }

    /// Old items that cannot be deleted are reported; the vault still has them.
    #[test]
    fn undeletable_old_item_is_reported() {
        let f = legacy_backend();
        f.fail_delete.store(true, Ordering::SeqCst);
        let s = VaultStore::new(f.clone());
        s.load(&accounts(&["telegram"])).unwrap();
        let st = s.vault_status().unwrap();
        assert_eq!(st.legacy_left, ["telegram"]);
        assert_eq!(s.get("telegram").unwrap().as_deref(), Some("123:abc"));
        // The next process deletes the leftover without reading it again.
        f.fail_delete.store(false, Ordering::SeqCst);
        let next = VaultStore::new(f.clone());
        next.load(&accounts(&["telegram"])).unwrap();
        assert_eq!(f.raw("telegram"), None);
        assert_eq!(f.reads("telegram"), 1);
        assert!(next.vault_status().unwrap().legacy_left.is_empty());
    }

    /// A timeout on an old item stops the migration without deleting anything unread.
    #[test]
    fn timeout_stops_migration() {
        let f = legacy_backend();
        *f.timeout_on.lock().unwrap() = Some("openrouter".into());
        let s = VaultStore::new(f.clone());
        let e = s
            .load(&accounts(&["chatgpt:app_1", "openrouter", "telegram"]))
            .unwrap_err();
        assert!(matches!(e, SecretError::Timeout(_)));
        // What was read before the timeout is migrated; the rest stays for later.
        assert_eq!(f.raw("chatgpt:app_1"), None);
        assert_eq!(f.reads("telegram"), 0);
        assert_eq!(f.raw("telegram").as_deref(), Some("123:abc"));
        *f.timeout_on.lock().unwrap() = None;
        assert_eq!(s.get("openrouter").unwrap().as_deref(), Some("sk-or-1"));
    }

    /// platform-secrets "Newer vault format".
    #[test]
    fn newer_vault_format_is_not_overwritten() {
        let f = Arc::new(Fake::default());
        let newer = r#"{"version":2,"secrets":{"kimi":"v"}}"#;
        f.inner.set(VAULT_ACCOUNT, newer).unwrap();
        let s = VaultStore::new(f.clone());
        let e = s.set("kimi", "x").unwrap_err();
        assert!(e.to_string().contains("version 2"), "{e}");
        assert!(!e.to_string().contains("\"v\""), "{e}");
        assert_eq!(f.raw(VAULT_ACCOUNT).as_deref(), Some(newer));
    }

    /// platform-secrets "Concurrent writes": no change is lost.
    #[test]
    fn concurrent_writes_keep_every_change() {
        let f = Arc::new(Fake::default());
        let s = Arc::new(VaultStore::new(f.clone()));
        let threads: Vec<_> = (0..8)
            .map(|i| {
                let s = s.clone();
                std::thread::spawn(move || {
                    for j in 0..10 {
                        s.set(&format!("k{i}-{j}"), &format!("v{i}-{j}")).unwrap();
                    }
                })
            })
            .collect();
        for t in threads {
            t.join().unwrap();
        }
        let fresh = VaultStore::new(f);
        for i in 0..8 {
            for j in 0..10 {
                assert_eq!(
                    fresh.get(&format!("k{i}-{j}")).unwrap(),
                    Some(format!("v{i}-{j}"))
                );
            }
        }
        assert_eq!(fresh.vault_status().unwrap().items, 80);
    }

    /// platform-secrets "Values zeroized": values live in zeroizing buffers, wipe forgets them,
    /// and neither `Debug` nor errors print them.
    #[test]
    fn values_are_zeroized_and_redacted() {
        let mut v = Vault::parse(r#"{"version":1,"secrets":{"kimi":"sk-canary"}}"#).unwrap();
        let dbg = format!("{v:?}");
        assert!(dbg.contains("kimi") && !dbg.contains("sk-canary"), "{dbg}");
        // The value type zeroizes on drop (compile-time guarantee of the field type).
        fn is_zeroizing(_: &BTreeMap<String, Zeroizing<String>>) {}
        is_zeroizing(&v.secrets);
        let json = v.to_json();
        assert!(json.contains("sk-canary"));
        v.wipe();
        assert!(v.is_empty());
        // Zeroizing really clears the buffer it owns.
        let mut z = Zeroizing::new(String::from("sk-canary"));
        zeroize::Zeroize::zeroize(&mut *z);
        assert!(z.is_empty());
        let e = Vault::parse("{\"version\":1,\"secrets\":{\"kimi\":sk-canary}}").unwrap_err();
        assert!(!e.to_string().contains("sk-canary"), "{e}");
    }
}
