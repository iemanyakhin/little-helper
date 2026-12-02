//! Secret writes through the daemon (spec: daemon-secrets). Values are only sent, never received.

use lh_proto::secrets::{SecretList, SecretStoreInfo, SecretValue, SecretWritten};

use crate::{Daemon, Error};

/// Percent-encode one path segment or query value (account names are short ASCII in practice).
fn encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

impl Daemon {
    /// `PUT /v1/secrets/{account}`: the daemon stores the value in its secret store.
    pub async fn secret_set(&self, account: &str, value: &str) -> Result<SecretWritten, Error> {
        let path = format!("/v1/secrets/{}", encode(account));
        let body = SecretValue {
            value: value.to_string(),
        };
        let r = self
            .req(&self.http, reqwest::Method::PUT, &path)
            .json(&body)
            .send()
            .await?;
        Ok(Self::check(r).await?.json().await?)
    }

    /// `DELETE /v1/secrets/{account}`: `changed` tells whether it existed.
    pub async fn secret_delete(&self, account: &str) -> Result<SecretWritten, Error> {
        let path = format!("/v1/secrets/{}", encode(account));
        let r = self
            .req(&self.http, reqwest::Method::DELETE, &path)
            .send()
            .await?;
        Ok(Self::check(r).await?.json().await?)
    }

    /// `GET /v1/secret-store`: the store kind and the vault state (no values).
    pub async fn secret_store(&self) -> Result<SecretStoreInfo, Error> {
        self.get("/v1/secret-store").await
    }

    /// `GET /v1/secrets?account=…`: presence of each account, never values.
    pub async fn secret_presence(&self, accounts: &[String]) -> Result<SecretList, Error> {
        let q: Vec<String> = accounts
            .iter()
            .map(|a| format!("account={}", encode(a)))
            .collect();
        self.get(&format!("/v1/secrets?{}", q.join("&"))).await
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn encode_account() {
        assert_eq!(super::encode("chatgpt:oaiapp_1"), "chatgpt%3Aoaiapp_1");
        assert_eq!(super::encode("telegram"), "telegram");
    }
}
