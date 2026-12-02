//! Telegram bot wire types (spec: telegram-bot, "Telegram status and test API").

use serde::{Deserialize, Serialize};

/// The bot as `getMe` reports it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TelegramBot {
    pub id: i64,
    pub username: String,
}

/// The paired owner chat.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TelegramOwner {
    pub chat_id: i64,
    /// Name from the pairing message (`@username` or the first name).
    pub name: String,
    pub paired_at: String,
}

/// `GET /v1/telegram`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TelegramStatus {
    /// `telegram.enabled` in settings.
    pub enabled: bool,
    /// Whether the secret `telegram` (the bot token) is stored.
    pub token_set: bool,
    /// The bot from `getMe`, when the token works.
    pub bot: Option<TelegramBot>,
    /// Why `bot` is missing (no token, network, rejected token).
    pub bot_error: Option<String>,
    pub paired: bool,
    pub owner: Option<TelegramOwner>,
    /// A pairing code is waiting for `/start <code>`.
    pub pairing_pending: bool,
    /// The poller is running and polling (enabled, token present).
    pub polling: bool,
    /// The last failed poll, cleared by a success.
    pub last_error: Option<String>,
}

/// `POST /v1/telegram/pair`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TelegramPairing {
    pub code: String,
    /// RFC 3339.
    pub expires_at: String,
    /// The bot's username when `getMe` answered (for the `t.me` link).
    pub bot_username: Option<String>,
}

/// `POST /v1/telegram/test`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TelegramSent {
    pub chat_id: i64,
    pub messages: u32,
}
