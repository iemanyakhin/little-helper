//! Telegram bot calls (spec: telegram-bot, "Telegram status and test API", "Pairing").

use lh_proto::telegram::{TelegramPairing, TelegramSent, TelegramStatus};
use serde_json::Value;

use crate::{Daemon, Error};

impl Daemon {
    /// `GET /v1/telegram` (asks the Bot API's `getMe`).
    pub async fn telegram_status(&self) -> Result<TelegramStatus, Error> {
        self.get("/v1/telegram").await
    }

    /// `POST /v1/telegram/pair`: a one-time code; turns `telegram.enabled` on.
    pub async fn telegram_pair(&self) -> Result<TelegramPairing, Error> {
        self.post("/v1/telegram/pair", &serde_json::json!({})).await
    }

    /// `DELETE /v1/telegram/owner`: whether someone was paired.
    pub async fn telegram_unpair(&self) -> Result<bool, Error> {
        let r = self
            .req(&self.http, reqwest::Method::DELETE, "/v1/telegram/owner")
            .send()
            .await?;
        let v: Value = Self::check(r).await?.json().await?;
        Ok(v["unpaired"].as_bool().unwrap_or(false))
    }

    /// `POST /v1/telegram/test`: a test message to the owner.
    pub async fn telegram_test(&self) -> Result<TelegramSent, Error> {
        self.post("/v1/telegram/test", &serde_json::json!({})).await
    }
}
