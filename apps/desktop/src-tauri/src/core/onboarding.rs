//! First run and the service lifecycle in the app (changes add-onboarding-wizard,
//! add-in-app-service-update, add-settings-secrets-telegram): the service update with progress,
//! the service state for Settings, ChatGPT sign-in and secrets through the daemon, the
//! Telegram pairing link with its QR code, connecting the macOS calendar.
//!
//! Secrets only travel from the webview to the daemon; no command returns a value.

use std::time::Duration;

use lh_client::service;
use lh_platform::autostart;
use lh_proto::auth::ChatgptAuthStatus;
use lh_proto::calendar::{ConnectedAccount, NewCalendarAccount};
use lh_proto::secrets::{SecretList, SecretWritten, valid_account};
use serde::Serialize;

use super::{CmdError, Core, DaemonStatus, Result, START_TIMEOUT};

/// A step of the service update, in order (the app shows them as a list).
pub const UPDATE_STEPS: [&str; 3] = ["copy", "restart", "check"];

/// `update_service` result.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ServiceUpdated {
    /// The service runs another build now (false: it already ran this one).
    pub changed: bool,
    /// The service version before the update, when it answered.
    pub from: Option<String>,
    /// Health after the update.
    pub status: DaemonStatus,
}

/// `service_info` result (Settings → «Служба и обновления»).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ServiceInfo {
    /// A service definition exists (`lh service install` or the app installed it).
    pub installed: bool,
    /// `running`, `stopped` or `not_loaded`.
    pub state: String,
    pub pid: Option<u32>,
    /// The `lhd` the definition runs.
    pub program: Option<String>,
    /// That program is the pinned copy in the data directory.
    pub pinned: bool,
    /// Version of this app (and of the `lhd` it carries).
    pub app_version: String,
    pub status: DaemonStatus,
}

/// `telegram_link` result: a pairing code as a `t.me` deep link and its QR code.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TelegramLink {
    pub code: String,
    pub expires_at: String,
    pub bot_username: Option<String>,
    /// `https://t.me/<bot>?start=<code>` when the bot is known.
    pub link: Option<String>,
    /// The link as an SVG QR code (dark modules `currentColor`, no background).
    pub qr_svg: Option<String>,
}

/// The deep link that sends `/start <code>` to the bot.
pub fn deep_link(bot: &str, code: &str) -> String {
    format!(
        "https://t.me/{}?start={}",
        bot.trim_start_matches('@'),
        super::query_escape(code)
    )
}

/// `text` as an SVG QR code with a quiet zone; modules use `currentColor`.
pub fn qr_svg(text: &str) -> Result<String> {
    let code = qrcode::QrCode::with_error_correction_level(text, qrcode::EcLevel::M)
        .map_err(|e| CmdError::new("failed", format!("cannot encode the QR code: {e}")))?;
    Ok(code
        .render::<qrcode::render::svg::Color<'_>>()
        .min_dimensions(168, 168)
        .dark_color(qrcode::render::svg::Color("currentColor"))
        .light_color(qrcode::render::svg::Color("transparent"))
        .build())
}

/// Accounts the app may write: provider keys and the Telegram token, not the ChatGPT token
/// records (`chatgpt:<client>`), which only the sign-in writes.
pub fn writable_account(account: &str) -> Result<&str> {
    if valid_account(account) && !account.contains(':') {
        Ok(account)
    } else {
        Err(CmdError::new(
            "invalid_account",
            format!("the app cannot write the secret `{account}`"),
        ))
    }
}

impl Core {
    /// Replace the service's `lhd` with the one next to the app and restart it, as
    /// `lh service update` (including signing an ad-hoc build on macOS), then wait until the
    /// daemon answers again. `on_step` gets each of [`UPDATE_STEPS`] when it starts.
    pub async fn update_service(&self, on_step: impl Fn(&str)) -> Result<ServiceUpdated> {
        let lhd = service::first_executable(&self.lhd_candidates)
            .map_err(|e| CmdError::new("lhd_not_found", e.to_string()))?;
        let from = self.health().await.version;
        on_step(UPDATE_STEPS[0]);
        let factory = self.service.clone();
        let pinned = tokio::task::spawn_blocking(move || {
            let ctx = factory();
            let signer = service::system_signer(ctx.os(), false);
            let sign = signer.as_ref().map(service::sign_fn);
            service::update_with(
                &ctx,
                &lhd,
                false,
                sign.as_ref().map(|f| f as service::Signer<'_>),
            )
        })
        .await
        .map_err(|e| CmdError::new("failed", e.to_string()))?
        .map_err(|e| {
            let text = format!("{e:#}");
            if text.contains("not installed") {
                CmdError::new("not_installed", text)
            } else {
                CmdError::new("update_failed", text)
            }
        })?;
        on_step(UPDATE_STEPS[1]);
        if pinned.changed {
            // the old process may still answer for a moment while it stops
            tokio::time::sleep(Duration::from_millis(300)).await;
        }
        on_step(UPDATE_STEPS[2]);
        let status = self.wait_running().await?;
        Ok(ServiceUpdated {
            changed: pinned.changed,
            from,
            status,
        })
    }

    /// Health until the daemon answers, at most [`START_TIMEOUT`].
    pub(crate) async fn wait_running(&self) -> Result<DaemonStatus> {
        let deadline = tokio::time::Instant::now() + START_TIMEOUT;
        loop {
            let s = self.health().await;
            if s.running {
                return Ok(s);
            }
            if tokio::time::Instant::now() > deadline {
                return Err(CmdError::new(
                    "start_timeout",
                    format!(
                        "the daemon did not answer at {} within {} s",
                        self.base,
                        START_TIMEOUT.as_secs()
                    ),
                ));
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    }

    /// The service definition and process, and the daemon's health.
    pub async fn service_info(&self) -> Result<ServiceInfo> {
        let factory = self.service.clone();
        let st = tokio::task::spawn_blocking(move || {
            let ctx = factory();
            autostart::status(&ctx.dir, ctx.manager.as_ref())
                .map(|s| (s, ctx.pinned_lhd()))
                .map_err(|e| e.to_string())
        })
        .await
        .map_err(|e| CmdError::new("failed", e.to_string()))?
        .map_err(|e| CmdError::new("failed", e))?;
        let (s, pinned_path) = st;
        let (state, pid) = match s.state {
            autostart::State::Running { pid } => ("running", pid),
            autostart::State::Stopped => ("stopped", None),
            autostart::State::NotLoaded => ("not_loaded", None),
        };
        Ok(ServiceInfo {
            installed: s.installed,
            state: state.into(),
            pid,
            pinned: s.program.as_deref() == Some(pinned_path.as_path()),
            program: s.program.map(|p| p.display().to_string()),
            app_version: env!("CARGO_PKG_VERSION").into(),
            status: self.health().await,
        })
    }

    // ---- ChatGPT sign-in through the daemon ----

    pub async fn chatgpt_status(&self) -> Result<ChatgptAuthStatus> {
        Ok(self.daemon().get("/v1/auth/chatgpt").await?)
    }

    /// Start the sign-in: the daemon opens the browser and waits for it.
    pub async fn chatgpt_login(&self) -> Result<ChatgptAuthStatus> {
        Ok(self
            .daemon()
            .post("/v1/auth/chatgpt/login", &serde_json::json!({}))
            .await?)
    }

    // ---- secrets through the daemon: presence only, never values back ----

    pub async fn secrets_presence(&self, accounts: Vec<String>) -> Result<SecretList> {
        Ok(self.daemon().secret_presence(&accounts).await?)
    }

    pub async fn secret_set(&self, account: &str, value: &str) -> Result<SecretWritten> {
        let account = writable_account(account)?;
        if value.trim().is_empty() {
            return Err(CmdError::new(
                "invalid_request",
                "empty value, nothing stored",
            ));
        }
        Ok(self.daemon().secret_set(account, value).await?)
    }

    pub async fn secret_delete(&self, account: &str) -> Result<SecretWritten> {
        let account = writable_account(account)?;
        Ok(self.daemon().secret_delete(account).await?)
    }

    // ---- Telegram ----

    /// A pairing code as a `t.me` deep link and QR code.
    pub async fn telegram_link(&self) -> Result<TelegramLink> {
        let p = self.daemon().telegram_pair().await?;
        let link = p.bot_username.as_deref().map(|b| deep_link(b, &p.code));
        let qr_svg = link.as_deref().map(qr_svg).transpose()?;
        Ok(TelegramLink {
            code: p.code,
            expires_at: p.expires_at,
            bot_username: p.bot_username,
            link,
            qr_svg,
        })
    }

    /// Forget the paired chat; true when one was paired.
    pub async fn telegram_unpair(&self) -> Result<bool> {
        Ok(self.daemon().telegram_unpair().await?)
    }

    // ---- calendar ----

    /// Connect the macOS calendar (EventKit): the daemon asks macOS for access, which may wait
    /// for the user's answer.
    pub async fn calendar_connect_eventkit(&self) -> Result<ConnectedAccount> {
        let req = NewCalendarAccount {
            kind: "eventkit".into(),
            name: None,
            url: None,
            username: None,
            password: None,
        };
        Ok(self.daemon().calendar_connect(&req).await?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deep_link_and_qr() {
        assert_eq!(
            deep_link("@lh_bot", "K7Q29F"),
            "https://t.me/lh_bot?start=K7Q29F"
        );
        let svg = qr_svg("https://t.me/lh_bot?start=K7Q29F").unwrap();
        assert!(svg.starts_with("<?xml") || svg.starts_with("<svg"), "{svg}");
        assert!(svg.contains("currentColor"));
    }

    #[test]
    fn app_writes_keys_not_token_records() {
        assert!(writable_account("openrouter").is_ok());
        assert!(writable_account("telegram").is_ok());
        assert_eq!(
            writable_account("chatgpt:oaiapp_1").unwrap_err().code,
            "invalid_account"
        );
        assert!(writable_account("a b").is_err());
    }
}
