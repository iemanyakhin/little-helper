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
                if !watching {
                    watching = start_watch(&cal, &tx).await;
                }
                poll_due(&cal, &mut due).await;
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
    let r = tokio::task::spawn_blocking(move || {
        if es.status() != Access::FullAccess {
            return Err(EventStoreError::PermissionDenied(es.status()));
        }
        es.watch(Arc::new(move || {
            let _ = tx.send(());
        }))
    })
    .await;
    match r {
        Ok(Ok(())) => {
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
