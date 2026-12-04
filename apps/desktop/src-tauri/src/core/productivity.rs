//! Weekly review, reminders, settings sections and the daemon's event streams for the app
//! (add-tasks-weekly-review §4, add-reminders §5). Proxies `/v1/reviews*`, `/v1/reminders*`,
//! `/v1/goals/{id}/nudges`, `/v1/telegram*`, `/v1/backup*`; the settings write is limited to
//! the keys the Settings screen shows ([`SETTING_KEYS`]).

use std::time::Duration;

use futures::StreamExt;
use lh_proto::reminders::{GoalNudges, NewReminder, Reminder, ReminderList};
use lh_proto::review::{AcceptProposal, NewReview, Review, ReviewList};
use lh_proto::sse::SseParser;
use lh_proto::telegram::{TelegramPairing, TelegramStatus};
use lh_proto::{BackupDone, BackupStatus, SettingsView};

use super::{CmdError, Core, Result, path_segment, query_escape};

/// Settings keys the app may write (`PATCH /v1/settings`); anything else, e.g. `tools.fs.roots`,
/// stays out of the webview's reach (redesign-desktop-shell design §3). The daemon validates
/// the values.
pub const SETTING_KEYS: &[&str] = &[
    "ui.language",
    "modules.productivity.review_day",
    "modules.productivity.review_time",
    "modules.productivity.brief_time",
    "nudges.tone",
    "nudges.stalled_after_days",
    "nudges.stalled_frequency",
    "nudges.action_reminders",
    "nudges.action_lead_min",
    "nudges.channels",
    "nudges.quiet_hours.from",
    "nudges.quiet_hours.to",
    "nudges.quiet_days",
    "nudges.daily_limit",
    "backup.enabled",
    "telegram.enabled",
    "mcp.allow_propose",
    "speech.voice",
    "speech.voice_en",
    "speech.rate",
    "voice_input.auto_send",
];

/// `{"a": {"b": value}}` for `a.b`.
pub fn nested_patch(key: &str, value: serde_json::Value) -> serde_json::Value {
    key.rsplit('.').fold(value, |acc, part| {
        let mut m = serde_json::Map::new();
        m.insert(part.to_string(), acc);
        serde_json::Value::Object(m)
    })
}

/// One event of a daemon SSE stream, for the window and the system notification.
#[derive(Debug, Clone, PartialEq)]
pub enum DaemonEvent {
    /// A delivered reminder (`/v1/reminders/events`).
    Reminder(Box<Reminder>),
    /// A scheduled weekly review is ready (`/v1/reviews/events`).
    ReviewReady { id: String },
    /// The calendar changed on these days (`/v1/calendar/changes`); no system notification.
    CalendarChanged { days: Vec<String> },
    /// People, interactions or proposals changed (`/v1/people/changes`); no system notification.
    PeopleChanged { version: u64 },
    /// The thread list changed (`/v1/threads/changes`); no system notification.
    ThreadsChanged { version: u64 },
}

/// Parse one SSE event of the two streams; unknown or malformed events are skipped.
pub fn parse_event(name: &str, data: &str) -> Option<DaemonEvent> {
    match name {
        lh_proto::reminders::REMINDER => serde_json::from_str(data)
            .ok()
            .map(|r| DaemonEvent::Reminder(Box::new(r))),
        lh_proto::review::REVIEW_READY => {
            serde_json::from_str::<lh_proto::review::ReviewReady>(data)
                .ok()
                .map(|r| DaemonEvent::ReviewReady { id: r.id })
        }
        lh_proto::calendar::CALENDAR_CHANGED => {
            serde_json::from_str::<lh_proto::calendar::CalendarChanged>(data)
                .ok()
                .map(|c| DaemonEvent::CalendarChanged { days: c.days })
        }
        lh_proto::people::PEOPLE_CHANGED => {
            serde_json::from_str::<lh_proto::people::PeopleChanged>(data)
                .ok()
                .map(|c| DaemonEvent::PeopleChanged { version: c.version })
        }
        lh_proto::THREADS_CHANGED => serde_json::from_str::<lh_proto::ThreadsChanged>(data)
            .ok()
            .map(|c| DaemonEvent::ThreadsChanged { version: c.version }),
        _ => None,
    }
}

/// Title and body of the system notification for an event (Russian, as the app's texts);
/// `None` for events that only update the window.
pub fn notification_text(ev: &DaemonEvent) -> Option<(String, String)> {
    Some(match ev {
        DaemonEvent::Reminder(r) => {
            let mut body = r.text.clone();
            if r.late {
                body.push_str(&format!(" (было на {})", due_text(&r.due)));
            }
            ("Напоминание".into(), body)
        }
        DaemonEvent::ReviewReady { .. } => (
            "Пора еженедельного обзора".into(),
            "Откройте «Обзор» в Little Helper".into(),
        ),
        DaemonEvent::CalendarChanged { .. }
        | DaemonEvent::PeopleChanged { .. }
        | DaemonEvent::ThreadsChanged { .. } => return None,
    })
}

/// `2026-12-02T10:00:00+03:00` → `02.12 10:00` (the daemon computed the moment; this only cuts it).
pub fn due_text(due: &str) -> String {
    let date = due.get(5..10).map(|md| {
        let (m, d) = md.split_once('-').unwrap_or((md, ""));
        format!("{d}.{m}")
    });
    match (date, due.get(11..16)) {
        (Some(d), Some(t)) => format!("{d} {t}"),
        _ => due.to_string(),
    }
}

impl Core {
    // ---- weekly review ----

    /// The open review, or `None`.
    pub async fn review_current(&self) -> Result<Option<Review>> {
        match self.daemon().get::<Review>("/v1/reviews/current").await {
            Ok(r) => Ok(Some(r)),
            Err(lh_client::Error::Api(a)) if a.error.code == "not_found" => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    /// Start a review (the open one is continued unless `fresh`).
    pub async fn review_start(&self, fresh: bool) -> Result<Review> {
        Ok(self
            .daemon()
            .post("/v1/reviews", &NewReview { fresh })
            .await?)
    }

    pub async fn review_get(&self, id: &str) -> Result<Review> {
        Ok(self
            .daemon()
            .get(&format!("/v1/reviews/{}", path_segment(id)?))
            .await?)
    }

    /// Past reviews (newest first).
    pub async fn reviews_list(&self) -> Result<ReviewList> {
        Ok(self.daemon().get("/v1/reviews?limit=10").await?)
    }

    pub async fn review_accept(
        &self,
        id: &str,
        proposal: &str,
        title: Option<String>,
        date: Option<String>,
    ) -> Result<Review> {
        let clean = |s: Option<String>| s.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        Ok(self
            .daemon()
            .post(
                &format!(
                    "/v1/reviews/{}/proposals/{}/accept",
                    path_segment(id)?,
                    path_segment(proposal)?
                ),
                &AcceptProposal {
                    title: clean(title),
                    date: clean(date),
                },
            )
            .await?)
    }

    pub async fn review_skip(&self, id: &str, proposal: &str) -> Result<Review> {
        Ok(self
            .daemon()
            .post(
                &format!(
                    "/v1/reviews/{}/proposals/{}/skip",
                    path_segment(id)?,
                    path_segment(proposal)?
                ),
                &serde_json::json!({}),
            )
            .await?)
    }

    pub async fn review_step_done(&self, id: &str, step: &str) -> Result<Review> {
        Ok(self
            .daemon()
            .post(
                &format!(
                    "/v1/reviews/{}/steps/{}/done",
                    path_segment(id)?,
                    path_segment(step)?
                ),
                &serde_json::json!({}),
            )
            .await?)
    }

    pub async fn review_complete(&self, id: &str) -> Result<Review> {
        Ok(self
            .daemon()
            .post(
                &format!("/v1/reviews/{}/complete", path_segment(id)?),
                &serde_json::json!({}),
            )
            .await?)
    }

    // ---- reminders ----

    /// Reminders with these statuses (comma-separated; empty = all), newest first.
    pub async fn reminders_list(
        &self,
        status: Option<String>,
        limit: usize,
    ) -> Result<Vec<Reminder>> {
        let mut path = format!("/v1/reminders?limit={limit}");
        if let Some(s) = status.filter(|s| !s.trim().is_empty()) {
            path.push_str(&format!("&status={}", query_escape(s.trim())));
        }
        Ok(self.daemon().get::<ReminderList>(&path).await?.reminders)
    }

    /// An explicit reminder; `when` is an ISO moment or a phrase the daemon resolves by code.
    pub async fn reminder_add(&self, text: &str, when: Option<String>) -> Result<Reminder> {
        let text = text.trim();
        if text.is_empty() {
            return Err(CmdError::new("invalid_request", "empty text"));
        }
        Ok(self
            .daemon()
            .post(
                "/v1/reminders",
                &NewReminder {
                    text: text.to_string(),
                    when: when.map(|w| w.trim().to_string()).filter(|w| !w.is_empty()),
                },
            )
            .await?)
    }

    pub async fn reminder_cancel(&self, id: &str) -> Result<Reminder> {
        Ok(self
            .daemon()
            .delete(&format!("/v1/reminders/{}", path_segment(id)?))
            .await?)
    }

    pub async fn goal_nudges(&self, id: &str) -> Result<GoalNudges> {
        Ok(self
            .daemon()
            .get(&format!("/v1/goals/{}/nudges", path_segment(id)?))
            .await?)
    }

    pub async fn set_goal_nudges(&self, id: &str, n: &GoalNudges) -> Result<GoalNudges> {
        let r: reqwest::Result<reqwest::Response> = self
            .sse_client()
            .put(format!(
                "{}/v1/goals/{}/nudges",
                self.base,
                path_segment(id)?
            ))
            .bearer_auth(self.token())
            .json(n)
            .send()
            .await;
        let r = r.map_err(|e| {
            if e.is_connect() {
                CmdError::new("not_running", "the daemon is not running")
            } else {
                CmdError::new("failed", e.to_string())
            }
        })?;
        let status = r.status();
        let text = r
            .text()
            .await
            .map_err(|e| CmdError::new("failed", e.to_string()))?;
        if status.is_success() {
            serde_json::from_str(&text).map_err(|e| CmdError::new("failed", e.to_string()))
        } else {
            Err(match serde_json::from_str::<lh_proto::ApiError>(&text) {
                Ok(a) => CmdError::new(&a.error.code, a.error.message),
                Err(_) => CmdError::new("failed", format!("daemon answered {status}: {text}")),
            })
        }
    }

    // ---- settings sections ----

    /// Write one setting of [`SETTING_KEYS`] (`null` resets a nullable one, e.g. `brief_time`).
    pub async fn set_setting(&self, key: &str, value: serde_json::Value) -> Result<SettingsView> {
        if !SETTING_KEYS.contains(&key) {
            return Err(CmdError::new(
                "invalid_request",
                format!("the app cannot change `{key}`"),
            ));
        }
        Ok(self
            .daemon()
            .patch_settings(&nested_patch(key, value))
            .await?)
    }

    /// Telegram bot status (the daemon reads the bot token from the Keychain for it).
    pub async fn telegram_status(&self) -> Result<TelegramStatus> {
        Ok(self.daemon().telegram_status().await?)
    }

    /// A pairing code for `/start <code>` in the bot.
    pub async fn telegram_pair(&self) -> Result<TelegramPairing> {
        Ok(self.daemon().telegram_pair().await?)
    }

    pub async fn backup_status(&self) -> Result<BackupStatus> {
        Ok(self.daemon().get("/v1/backup").await?)
    }

    pub async fn backup_now(&self) -> Result<BackupDone> {
        Ok(self
            .daemon()
            .post("/v1/backup/now", &serde_json::json!({}))
            .await?)
    }

    // ---- event streams ----

    /// The current API token (re-read: the service may have created it after the app started).
    fn token(&self) -> String {
        lh_client::token_from(self.token_env.clone(), &self.data_dir).unwrap_or_default()
    }

    fn sse_client(&self) -> reqwest::Client {
        lh_client::init_tls();
        reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(2))
            .read_timeout(Duration::from_secs(60))
            .build()
            .expect("http client")
    }

    /// Read one SSE stream of the daemon (`path`) until it breaks; every parsed event goes to
    /// `on`. `on_open` runs once the daemon accepted the subscription.
    pub async fn read_events(
        &self,
        path: &str,
        on_open: &mut (dyn FnMut() + Send),
        on: &mut (dyn FnMut(DaemonEvent) + Send),
    ) -> Result<()> {
        let r = self
            .sse_client()
            .get(format!("{}{path}", self.base))
            .bearer_auth(self.token())
            .send()
            .await
            .map_err(|e| CmdError::new("not_running", e.to_string()))?;
        if !r.status().is_success() {
            return Err(CmdError::new(
                "failed",
                format!("{path}: daemon answered {}", r.status()),
            ));
        }
        on_open();
        let mut body = r.bytes_stream();
        let mut parser = SseParser::new();
        while let Some(chunk) = body.next().await {
            let chunk = chunk.map_err(|e| CmdError::new("failed", e.to_string()))?;
            for ev in parser.feed(&chunk) {
                if let Some(e) = parse_event(&ev.event, &ev.data) {
                    on(e);
                }
            }
        }
        Err(CmdError::new("failed", "the daemon closed the stream"))
    }

    /// Follow the reminder and review streams forever, reconnecting with backoff (the daemon
    /// may be down or restart). Events after a reconnect are new ones only (the daemon keeps
    /// missed reminders and delivers them late, once).
    pub async fn watch_events(&self, path: &str, mut on: impl FnMut(DaemonEvent) + Send) {
        let mut delay = Duration::from_secs(1);
        loop {
            let mut opened = false;
            let _ = self.read_events(path, &mut || opened = true, &mut on).await;
            if opened {
                delay = Duration::from_secs(1);
            }
            tokio::time::sleep(delay).await;
            delay = (delay * 2).min(Duration::from_secs(30));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nested_keys() {
        assert_eq!(
            nested_patch("nudges.quiet_hours.from", serde_json::json!("22:00")),
            serde_json::json!({"nudges": {"quiet_hours": {"from": "22:00"}}})
        );
    }

    #[test]
    fn late_reminder_names_the_time() {
        let r: Reminder = serde_json::from_value(serde_json::json!({
            "id": "r1", "kind": "explicit", "text": "позвонить Олегу",
            "due": "2026-12-02T10:00:00+03:00", "status": "delivered", "late": true,
            "created_at": "2026-12-01T09:00:00+03:00"
        }))
        .unwrap();
        let ev = parse_event("reminder", &serde_json::to_string(&r).unwrap()).unwrap();
        assert_eq!(
            notification_text(&ev),
            Some((
                "Напоминание".to_string(),
                "позвонить Олегу (было на 02.12 10:00)".to_string()
            ))
        );
        let ready = parse_event("review_ready", r#"{"id":"rv1","trigger":"scheduled"}"#).unwrap();
        assert_eq!(ready, DaemonEvent::ReviewReady { id: "rv1".into() });
        let cal = parse_event("calendar_changed", r#"{"days":["2026-12-02"]}"#).unwrap();
        assert_eq!(
            cal,
            DaemonEvent::CalendarChanged {
                days: vec!["2026-12-02".into()]
            }
        );
        assert_eq!(notification_text(&cal), None, "no system notification");
        let people = parse_event("people_changed", r#"{"version":7}"#).unwrap();
        assert_eq!(people, DaemonEvent::PeopleChanged { version: 7 });
        let threads = parse_event("threads_changed", r#"{"version":3,"thread_id":"t1"}"#).unwrap();
        assert_eq!(threads, DaemonEvent::ThreadsChanged { version: 3 });
        assert_eq!(notification_text(&threads), None);
        assert_eq!(notification_text(&people), None, "no system notification");
        assert!(parse_event("other", "{}").is_none());
        assert!(parse_event("reminder", "not json").is_none());
    }
}
