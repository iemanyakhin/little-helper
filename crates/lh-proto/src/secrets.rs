//! Secret writes through the daemon (spec: daemon-secrets). Values travel only from the client
//! to the daemon (`PUT`); no response ever carries a value.

use serde::{Deserialize, Serialize};

/// Body of `PUT /v1/secrets/{account}`.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct SecretValue {
    pub value: String,
}

impl std::fmt::Debug for SecretValue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SecretValue")
            .field("value", &"<redacted>")
            .finish()
    }
}

/// Answer of `PUT` and `DELETE /v1/secrets/{account}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SecretWritten {
    pub account: String,
    /// `PUT`: always true. `DELETE`: whether the secret existed.
    pub changed: bool,
    /// Kind of the daemon's store (`os`, `memory`).
    pub store: String,
}

/// One account of `GET /v1/secrets?account=…`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SecretPresence {
    pub account: String,
    pub present: bool,
    /// Why presence is unknown (e.g. the store timed out); `present` is then false.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// `GET /v1/secrets?account=a&account=b`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SecretList {
    pub secrets: Vec<SecretPresence>,
    pub store: String,
}

/// Account names: non-empty, at most 128 characters, no whitespace, `/` or control characters.
pub fn valid_account(account: &str) -> bool {
    !account.is_empty()
        && account.chars().count() <= 128
        && !account
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || c == '/')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_hides_the_value() {
        let v = SecretValue {
            value: "sk-very-secret".into(),
        };
        assert!(!format!("{v:?}").contains("sk-very-secret"));
    }

    #[test]
    fn account_names() {
        assert!(valid_account("telegram"));
        assert!(valid_account("chatgpt:oaiapp_x"));
        assert!(!valid_account(""));
        assert!(!valid_account("a b"));
        assert!(!valid_account("a/b"));
        assert!(!valid_account(&"x".repeat(129)));
    }
}
