//! Where ChatGPT sign-ins live: token records in the OS secret store (one item per issued client
//! id, account `chatgpt:<client_id>`), non-secret registration metadata in
//! `<config>/accounts.json`.

use std::io::Write as _;
use std::path::Path;

use lh_platform::secrets::SecretStore;
use serde::{Deserialize, Serialize};

/// File with registration metadata (no tokens) inside the config directory.
pub const ACCOUNTS_FILE: &str = "accounts.json";

/// Secret-store account of a registration's token record.
pub fn secret_account(client_id: &str) -> String {
    format!("chatgpt:{client_id}")
}

/// One credential record (format of the SIWC docs' example plus `expires_at`). Secret.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record {
    #[serde(default)]
    pub email: Option<String>,
    pub issuer: String,
    pub subject: String,
    pub client_id: String,
    pub ext_agent_host_id: String,
    #[serde(default)]
    pub id_token: Option<String>,
    #[serde(default)]
    pub access_token: Option<String>,
    #[serde(default)]
    pub refresh_token: Option<String>,
    #[serde(default)]
    pub token_type: Option<String>,
    #[serde(default)]
    pub expires_in: Option<u64>,
    #[serde(default)]
    pub scopes: Vec<String>,
    /// Unix seconds when the token response was received.
    pub saved_at: u64,
    /// Unix seconds when the access token expires (`saved_at + expires_in`).
    pub expires_at: u64,
}

impl std::fmt::Debug for Record {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Record")
            .field("subject", &self.subject)
            .field("client_id", &self.client_id)
            .field("scopes", &self.scopes)
            .field("expires_at", &self.expires_at)
            .finish_non_exhaustive()
    }
}

impl Record {
    pub fn has_plan_scope(&self) -> bool {
        self.scopes.iter().any(|s| s == super::oauth::PLAN_SCOPE)
    }

    pub fn load(store: &dyn SecretStore, client_id: &str) -> Result<Option<Record>, String> {
        match store
            .get(&secret_account(client_id))
            .map_err(|e| e.to_string())?
        {
            None => Ok(None),
            Some(v) => serde_json::from_str(&v)
                .map(Some)
                .map_err(|_| "stored ChatGPT credential record is not valid JSON".to_string()),
        }
    }

    pub fn save(&self, store: &dyn SecretStore) -> Result<(), String> {
        let v = serde_json::to_string(self).expect("record json");
        store
            .set(&secret_account(&self.client_id), &v)
            .map_err(|e| e.to_string())
    }
}

/// Non-secret metadata of one registration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Account {
    /// Distinct, stable label shown to the user (email, or `email (2)` for a duplicate).
    pub label: String,
    #[serde(default)]
    pub email: Option<String>,
    pub subject: String,
    pub client_id: String,
    /// Whether the grant includes `chatgpt.tokens.use.direct`.
    pub plan_usage: bool,
    /// False after sign-out or an unusable refresh token (tokens cleared, registration kept).
    pub signed_in: bool,
}

impl Account {
    /// `enabled`, `disabled` or `signed out`.
    pub fn plan_usage_state(&self) -> &'static str {
        match (self.signed_in, self.plan_usage) {
            (false, _) => "signed out",
            (true, true) => "enabled",
            (true, false) => "disabled",
        }
    }
}

/// Contents of `accounts.json`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Accounts {
    /// Client id of the active registration.
    #[serde(default)]
    pub active: Option<String>,
    /// The one-time "You're using your ChatGPT plan" confirmation was shown.
    #[serde(default)]
    pub plan_notice_shown: bool,
    #[serde(default)]
    pub chatgpt: Vec<Account>,
}

impl Accounts {
    pub fn load(config_dir: &Path) -> Result<Accounts, String> {
        let file = config_dir.join(ACCOUNTS_FILE);
        match std::fs::read_to_string(&file) {
            Ok(t) => serde_json::from_str(&t).map_err(|e| format!("{}: {e}", file.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Accounts::default()),
            Err(e) => Err(format!("{}: {e}", file.display())),
        }
    }

    pub fn save(&self, config_dir: &Path) -> Result<(), String> {
        let file = config_dir.join(ACCOUNTS_FILE);
        let text = serde_json::to_string_pretty(self).expect("accounts json");
        write_atomic(&file, text.as_bytes()).map_err(|e| format!("{}: {e}", file.display()))
    }

    pub fn active(&self) -> Option<&Account> {
        let id = self.active.as_deref()?;
        self.chatgpt.iter().find(|a| a.client_id == id)
    }

    /// Find by label or client id.
    pub fn find(&self, key: &str) -> Option<&Account> {
        self.chatgpt
            .iter()
            .find(|a| a.label == key || a.client_id == key)
    }

    pub fn get_mut(&mut self, client_id: &str) -> Option<&mut Account> {
        self.chatgpt.iter_mut().find(|a| a.client_id == client_id)
    }

    /// A label not used by another registration.
    pub fn unique_label(&self, base: &str) -> String {
        if self.chatgpt.iter().all(|a| a.label != base) {
            return base.to_string();
        }
        (2..)
            .map(|n| format!("{base} ({n})"))
            .find(|l| self.chatgpt.iter().all(|a| &a.label != l))
            .expect("some label is free")
    }
}

/// Write a file atomically (temp file + rename) with owner-only permissions on Unix.
pub fn write_atomic(file: &Path, data: &[u8]) -> std::io::Result<()> {
    let dir = file.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir)?;
    let tmp = dir.join(format!(
        ".{}.tmp-{}",
        file.file_name().and_then(|n| n.to_str()).unwrap_or("file"),
        std::process::id()
    ));
    {
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            opts.mode(0o600);
        }
        let mut f = opts.open(&tmp)?;
        f.write_all(data)?;
        f.sync_all()?;
    }
    std::fs::rename(&tmp, file)
}

/// Exclusive advisory lock on `<data>/locks/<name>.lock`, held until the returned file is dropped.
/// Serializes refreshes of a rotating refresh token across processes (CLI and daemon).
pub async fn lock_file(data_dir: &Path, name: &str) -> std::io::Result<std::fs::File> {
    let dir = data_dir.join("locks");
    std::fs::create_dir_all(&dir)?;
    let f = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join(format!("{name}.lock")))?;
    tokio::task::spawn_blocking(move || f.lock().map(|()| f))
        .await
        .map_err(std::io::Error::other)?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_are_distinct() {
        let mut a = Accounts::default();
        for id in ["c1", "c2"] {
            let label = a.unique_label("u@example.com");
            a.chatgpt.push(Account {
                label,
                email: Some("u@example.com".into()),
                subject: "s".into(),
                client_id: id.into(),
                plan_usage: true,
                signed_in: true,
            });
        }
        assert_eq!(a.chatgpt[1].label, "u@example.com (2)");
        assert_eq!(a.unique_label("u@example.com"), "u@example.com (3)");
    }

    #[test]
    fn record_debug_has_no_tokens() {
        let r = Record {
            access_token: Some("at-secret".into()),
            refresh_token: Some("rt-secret".into()),
            id_token: Some("id-secret".into()),
            ..Record::default()
        };
        let d = format!("{r:?}");
        assert!(!d.contains("secret"), "{d}");
    }
}
