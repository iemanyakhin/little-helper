//! Live calendar updates (spec: calendar-read, "EventKit change notifications", "CalDAV change
//! polling", "Fallback refresh"; add-calendar-live-updates design §1–§5).
//!
//! One task per daemon: every [`Timing::tick`] it checks which accounts are due (CalDAV every
//! `calendar.refresh_minutes`, EventKit every `calendar.eventkit_refresh_minutes`, longer after
//! failures) and starts the EventKit observer once an EventKit account with full access exists.
//! Change notifications are debounced and re-read the EventKit accounts. Every refresh announces
//! the changed days through [`Calendar::announce`].

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;
use std::time::Duration;

use jiff::civil::Date;
use lh_platform::calendar::{Access, EventStoreError};
use tokio::sync::mpsc;

use crate::calendar::{CalError, Calendar};
use crate::store::calendar::AccountRow;

/// Longest wait after failures.
pub const MAX_BACKOFF_MIN: i64 = 60;

/// Waits of the live loop (shorter in tests).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Timing {
    /// How often due accounts are looked for.
    pub tick: Duration,
    /// Quiet time after the last change notification before reading.
    pub debounce: Duration,
    /// Longest wait after the first notification of a burst.
    pub debounce_max: Duration,
    /// Wait before the one retry of a blind EventKit read.
    pub blind_retry: Duration,
}

impl Default for Timing {
    fn default() -> Self {
        Timing {
            tick: Duration::from_secs(30),
            debounce: Duration::from_secs(2),
            debounce_max: Duration::from_secs(10),
            blind_retry: lh_calendar::eventkit::BLIND_RETRY,
        }
    }
}

impl Timing {
    /// Waits for tests: everything in tens of milliseconds.
    pub fn fast() -> Timing {
        Timing {
            tick: Duration::from_millis(20),
            debounce: Duration::from_millis(100),
            debounce_max: Duration::from_millis(500),
            blind_retry: Duration::from_millis(10),
        }
    }
}

/// What the EventKit observer has seen since the daemon started (`GET /v1/calendar/watch`,
/// `lh calendar watch --test`; change fix-known-issues-2026-12). Updated from the thread that
/// EventKit posts the notification on, so plain atomics.
#[derive(Debug, Default)]
pub struct WatchStats {
    watching: std::sync::atomic::AtomicBool,
    notifications: std::sync::atomic::AtomicU64,
    /// Microseconds since the Unix epoch of the last notification; 0 for none.
    last_us: std::sync::atomic::AtomicI64,
}

impl WatchStats {
    /// Record one change notification (logs «calendar change notification received»).
    pub fn received(&self) {
        use std::sync::atomic::Ordering;
        let n = self.notifications.fetch_add(1, Ordering::SeqCst) + 1;
        self.last_us
            .store(jiff::Timestamp::now().as_microsecond(), Ordering::SeqCst);
        tracing::info!(count = n, "calendar change notification received");
    }

    pub fn set_watching(&self, on: bool) {
        self.watching.store(on, std::sync::atomic::Ordering::SeqCst);
    }

    /// The wire form.
    pub fn status(&self) -> lh_proto::calendar::CalendarWatchStatus {
        use std::sync::atomic::Ordering;
        let last = self.last_us.load(Ordering::SeqCst);
        lh_proto::calendar::CalendarWatchStatus {
            watching: self.watching.load(Ordering::SeqCst),
            notifications: self.notifications.load(Ordering::SeqCst),
            last_notification: (last != 0)
                .then(|| jiff::Timestamp::from_microsecond(last).ok())
                .flatten()
                .map(|t| t.to_string()),
        }
    }
}

/// When an account is checked next, and how many checks failed in a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Due {
    pub next_us: i64,
    pub failures: u32,
}

/// The wait after a check: the interval, doubled per failure in a row, at most
/// [`MAX_BACKOFF_MIN`] minutes (the interval itself when it is longer).
pub fn wait_us(interval_min: u32, failures: u32) -> i64 {
    let base = i64::from(interval_min.max(1)) * 60_000_000;
    let factor = 1_i64 << failures.min(20);
    base.saturating_mul(factor)
        .min((MAX_BACKOFF_MIN * 60_000_000).max(base))
}

/// Start the live loop on the current runtime. It holds the calendar weakly and ends once the
/// daemon is gone.
pub fn spawn(cal: &Arc<Calendar>) -> tokio::task::JoinHandle<()> {
    tokio::spawn(run(Arc::downgrade(cal), cal.backends().timing))
}

async fn run(weak: std::sync::Weak<Calendar>, timing: Timing) {
    let (tx, mut rx) = mpsc::unbounded_channel::<()>();
    let mut due: HashMap<String, Due> = HashMap::new();
    let mut watching = false;
    loop {
        tokio::select! {
            _ = tokio::time::sleep(timing.tick) => {
                let Some(cal) = weak.upgrade() else { return };
                // the fallback schedule first: once the observer is up, a new account's next
                // check is already set from the clock before it (watching first left a window
                // where a clock step landed before the schedule and pushed the check out)
                poll_due(&cal, &mut due).await;
                if !watching {
                    watching = start_watch(&cal, &tx).await;
                }
            }
            Some(()) = rx.recv() => {
                debounce(&mut rx, timing).await;
                let Some(cal) = weak.upgrade() else { return };
                on_notification(&cal).await;
            }
        }
    }
}

/// Wait until `debounce` passes without another notification, at most `debounce_max`.
async fn debounce(rx: &mut mpsc::UnboundedReceiver<()>, t: Timing) {
    let until = tokio::time::Instant::now() + t.debounce_max;
    loop {
        let left = until.saturating_duration_since(tokio::time::Instant::now());
        if left.is_zero() {
            return;
        }
        match tokio::time::timeout(t.debounce.min(left), rx.recv()).await {
            Ok(Some(())) => continue,
            _ => return,
        }
    }
}

/// Observe the system store once an EventKit account exists and access is granted (reading the
/// status never asks). Returns whether no further attempt is needed.
async fn start_watch(cal: &Arc<Calendar>, tx: &mpsc::UnboundedSender<()>) -> bool {
    let has_eventkit = match cal.account_rows().await {
        Ok(v) => v.iter().any(|a| a.account.kind == "eventkit"),
        Err(_) => false,
    };
    if !has_eventkit {
        return false;
    }
    let es = cal.backends().event_store.clone();
    let tx = tx.clone();
    let stats = cal.watch_stats().clone();
    let r = tokio::task::spawn_blocking(move || {
        if es.status() != Access::FullAccess {
            return Err(EventStoreError::PermissionDenied(es.status()));
        }
        es.watch(Arc::new(move || {
            stats.received();
            let _ = tx.send(());
        }))
    })
    .await;
    match r {
        Ok(Ok(())) => {
            cal.watch_stats().set_watching(true);
            tracing::info!("calendar: watching EventKit changes");
            true
        }
        Ok(Err(EventStoreError::PermissionDenied(_))) => false,
        Ok(Err(e)) => {
            tracing::warn!(
                "calendar: no EventKit change notifications ({e}); the fallback re-read stays"
            );
            true
        }
        Err(e) => {
            tracing::warn!("calendar: EventKit observer: {e}");
            true
        }
    }
}

/// A notification burst is over: forget the EventKit accounts' windows (a failed re-read must
/// not answer from the old cache as fresh), re-read them, announce.
async fn on_notification(cal: &Arc<Calendar>) {
    let Ok(accounts) = cal.account_rows().await else {
        return;
    };
    let mut days = BTreeSet::new();
    for a in accounts.iter().filter(|a| a.account.kind == "eventkit") {
        let r = match cal.invalidate(&a.account.id).await {
            Ok(()) => cal.refresh(a, None).await,
            Err(e) => Err(e),
        };
        finish(cal, a, r, &mut days).await;
    }
    cal.announce(&days);
}

async fn finish(
    cal: &Calendar,
    a: &AccountRow,
    r: Result<BTreeSet<Date>, CalError>,
    days: &mut BTreeSet<Date>,
) -> bool {
    let ok = r.is_ok();
    let rec = r.map(|d| days.extend(d));
    if let Err(e) = &rec {
        tracing::warn!(account = %a.account.id, "calendar refresh failed: {e}");
    }
    cal.record(&a.account.id, &rec).await;
    ok
}

/// Check every due account: CalDAV by change tokens, EventKit by a full re-read (the
/// fallback for missed notifications).
async fn poll_due(cal: &Arc<Calendar>, due: &mut HashMap<String, Due>) {
    let Ok(accounts) = cal.account_rows().await else {
        return;
    };
    due.retain(|id, _| accounts.iter().any(|a| &a.account.id == id));
    let now = cal.now().as_microsecond();
    let mut days = BTreeSet::new();
    for a in &accounts {
        let interval = cal.refresh_minutes(&a.account.kind);
        let d = due.entry(a.account.id.clone()).or_insert(Due {
            next_us: now + wait_us(interval, 0),
            failures: 0,
        });
        if now < d.next_us {
            continue;
        }
        let r = if a.account.kind == "caldav" {
            cal.poll(a).await
        } else {
            cal.refresh(a, None).await
        };
        let ok = finish(cal, a, r, &mut days).await;
        d.failures = if ok { 0 } else { d.failures + 1 };
        d.next_us = now + wait_us(interval, d.failures);
        if !ok {
            tracing::info!(account = %a.account.id, failures = d.failures, "calendar: next check in {} min", (d.next_us - now) / 60_000_000);
        }
    }
    cal.announce(&days);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// calendar-read "Notification refreshes after the debounce" (the wait): one notification
    /// ends the wait after the quiet time; a steady stream ends it at `debounce_max`; queued
    /// notifications of the burst are consumed.
    #[tokio::test]
    async fn debounce_waits_for_quiet_time_at_most_max() {
        let t = Timing {
            debounce: Duration::from_millis(80),
            debounce_max: Duration::from_millis(400),
            ..Timing::fast()
        };
        // quiet: returns after about one debounce
        let (tx, mut rx) = mpsc::unbounded_channel::<()>();
        let start = std::time::Instant::now();
        debounce(&mut rx, t).await;
        let took = start.elapsed();
        assert!(took >= Duration::from_millis(75), "{took:?}");
        assert!(took < Duration::from_millis(390), "{took:?}");

        // queued burst: consumed, then one quiet time
        for _ in 0..5 {
            tx.send(()).unwrap();
        }
        debounce(&mut rx, t).await;
        assert!(rx.try_recv().is_err(), "the burst is consumed");

        // a steady stream every 20 ms: cut at debounce_max
        let sender = tx.clone();
        let feeder = tokio::spawn(async move {
            loop {
                if sender.send(()).is_err() {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        });
        let start = std::time::Instant::now();
        debounce(&mut rx, t).await;
        let took = start.elapsed();
        feeder.abort();
        assert!(took >= Duration::from_millis(390), "{took:?}");
        assert!(took < Duration::from_millis(2000), "{took:?}");
    }

    /// The self-test counters (`GET /v1/calendar/watch`).
    #[test]
    fn watch_stats_count_notifications() {
        let s = WatchStats::default();
        let st = s.status();
        assert!(!st.watching && st.notifications == 0 && st.last_notification.is_none());
        s.set_watching(true);
        s.received();
        s.received();
        let st = s.status();
        assert!(st.watching);
        assert_eq!(st.notifications, 2);
        assert!(st.last_notification.is_some());
    }

    /// calendar-read "Errors back off" (the waits).
    #[test]
    fn errors_back_off() {
        let m = 60_000_000;
        assert_eq!(wait_us(2, 0), 2 * m);
        assert_eq!(wait_us(2, 1), 4 * m);
        assert_eq!(wait_us(2, 2), 8 * m);
        assert_eq!(wait_us(2, 3), 16 * m);
        assert_eq!(wait_us(2, 10), 60 * m, "capped");
        assert_eq!(wait_us(120, 3), 120 * m, "never shorter than the interval");
    }
}
