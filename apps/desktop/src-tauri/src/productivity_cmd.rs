//! Tauri commands of the weekly review, reminders and the settings sections, and the daemon
//! event watchers (add-tasks-weekly-review §4, add-reminders §5).

use lh_proto::reminders::{GoalNudges, Reminder};
use lh_proto::review::{Review, ReviewList};
use lh_proto::telegram::{TelegramPairing, TelegramStatus};
use lh_proto::{BackupDone, BackupStatus, SettingsView};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_notification::NotificationExt;

use crate::MAIN;
use crate::core::productivity::{DaemonEvent, notification_text};
use crate::core::{Core, Result};

/// Event to the main window: a delivered reminder (payload: the reminder).
pub const REMINDER: &str = "reminder";
/// Event to the main window: a scheduled weekly review is ready (payload: its id).
pub const REVIEW_READY: &str = "review-ready";
/// Event to the main window: the calendar changed (payload: the days, `YYYY-MM-DD`).
pub const CALENDAR_CHANGED: &str = "calendar-changed";
/// Event to the main window: people changed (payload: the version; add-people-v0).
pub const PEOPLE_CHANGED: &str = "people-changed";
/// Event to the main window: the thread list changed (payload: the version;
/// add-chat-organization).
pub const THREADS_CHANGED: &str = "threads-changed";

#[tauri::command]
pub async fn review_current(core: State<'_, Core>) -> Result<Option<Review>> {
    core.review_current().await
}

#[tauri::command]
pub async fn review_start(core: State<'_, Core>, fresh: Option<bool>) -> Result<Review> {
    core.review_start(fresh.unwrap_or(false)).await
}

#[tauri::command]
pub async fn review_get(core: State<'_, Core>, id: String) -> Result<Review> {
    core.review_get(&id).await
}

#[tauri::command]
pub async fn reviews_list(core: State<'_, Core>) -> Result<ReviewList> {
    core.reviews_list().await
}

#[tauri::command]
pub async fn review_accept(
    core: State<'_, Core>,
    id: String,
    proposal: String,
    title: Option<String>,
    date: Option<String>,
) -> Result<Review> {
    core.review_accept(&id, &proposal, title, date).await
}

#[tauri::command]
pub async fn review_skip(core: State<'_, Core>, id: String, proposal: String) -> Result<Review> {
    core.review_skip(&id, &proposal).await
}

#[tauri::command]
pub async fn review_step_done(core: State<'_, Core>, id: String, step: String) -> Result<Review> {
    core.review_step_done(&id, &step).await
}

#[tauri::command]
pub async fn review_complete(core: State<'_, Core>, id: String) -> Result<Review> {
    core.review_complete(&id).await
}

#[tauri::command]
pub async fn reminders_list(
    core: State<'_, Core>,
    status: Option<String>,
    limit: Option<usize>,
) -> Result<Vec<Reminder>> {
    core.reminders_list(status, limit.unwrap_or(50)).await
}

#[tauri::command]
pub async fn reminder_add(
    core: State<'_, Core>,
    text: String,
    when: Option<String>,
) -> Result<Reminder> {
    core.reminder_add(&text, when).await
}

#[tauri::command]
pub async fn reminder_cancel(core: State<'_, Core>, id: String) -> Result<Reminder> {
    core.reminder_cancel(&id).await
}

#[tauri::command]
pub async fn goal_nudges(core: State<'_, Core>, id: String) -> Result<GoalNudges> {
    core.goal_nudges(&id).await
}

#[tauri::command]
pub async fn set_goal_nudges(
    core: State<'_, Core>,
    id: String,
    nudges: GoalNudges,
) -> Result<GoalNudges> {
    core.set_goal_nudges(&id, &nudges).await
}

#[tauri::command]
pub async fn set_setting(
    core: State<'_, Core>,
    key: String,
    value: serde_json::Value,
) -> Result<SettingsView> {
    core.set_setting(&key, value).await
}

#[tauri::command]
pub async fn telegram_status(core: State<'_, Core>) -> Result<TelegramStatus> {
    core.telegram_status().await
}

#[tauri::command]
pub async fn telegram_pair(core: State<'_, Core>) -> Result<TelegramPairing> {
    core.telegram_pair().await
}

#[tauri::command]
pub async fn backup_status(core: State<'_, Core>) -> Result<BackupStatus> {
    core.backup_status().await
}

#[tauri::command]
pub async fn backup_now(core: State<'_, Core>) -> Result<BackupDone> {
    core.backup_now().await
}

/// Follow `/v1/reminders/events`, `/v1/reviews/events`, `/v1/calendar/changes` and
/// `/v1/people/changes` for the app's lifetime: each event goes to the main window (toast,
/// lists, Today's calendar, «Люди») and, except calendar and people changes, to a system
/// notification.
pub fn spawn_watchers(app: &AppHandle) {
    for path in [
        "/v1/reminders/events",
        "/v1/reviews/events",
        "/v1/calendar/changes",
        "/v1/people/changes",
        "/v1/threads/changes",
    ] {
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            let core = app.state::<Core>();
            core.watch_events(path, |ev| deliver(&app, &ev)).await;
        });
    }
}

fn deliver(app: &AppHandle, ev: &DaemonEvent) {
    if let Some((title, body)) = notification_text(ev)
        && let Err(e) = app.notification().builder().title(title).body(body).show()
    {
        eprintln!("lh-desktop: notification failed: {e}");
    }
    let _ = match ev {
        DaemonEvent::Reminder(r) => app.emit_to(MAIN, REMINDER, r),
        DaemonEvent::ReviewReady { id } => app.emit_to(MAIN, REVIEW_READY, id),
        DaemonEvent::CalendarChanged { days } => app.emit_to(MAIN, CALENDAR_CHANGED, days),
        DaemonEvent::PeopleChanged { version } => app.emit_to(MAIN, PEOPLE_CHANGED, version),
        DaemonEvent::ThreadsChanged { version } => app.emit_to(MAIN, THREADS_CHANGED, version),
    };
}
