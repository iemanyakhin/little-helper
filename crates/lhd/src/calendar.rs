//! Calendar reading in the daemon (spec: calendar-read; add-calendar-read design §1, §7–§9):
//! accounts with secrets, the occurrence cache with a freshness from settings, free/busy, sync
//! and the changed-days announcements (add-calendar-live-updates; the background refresh is in
//! [`crate::calendar_live`]). Sources come from [`Backends`]; only `lhd`'s `main` gives the
//! real EventKit store.

use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Mutex};

use jiff::civil::{Date, DateTime};
use jiff::tz::TimeZone;
use jiff::{Span, Timestamp};
use lh_calendar::caldav::{CalDavFactory, Credentials};
use lh_calendar::eventkit::EventKitSource;
use lh_calendar::{CalendarSource, ChangeToken, Event, Range, SourceError, When, day_start};
use lh_platform::calendar::{Access, EventStore};
use lh_platform::secrets::SecretStore;
use lh_proto::calendar::{
    BusyInterval, CalendarAccount, CalendarChanged, CalendarEvent, CalendarEvents, CalendarInfo,
    CalendarIssue, CalendarList, CalendarSynced, ConnectedAccount, FreeBusy, NewCalendarAccount,
};

pub use crate::calendar_live::Timing;
use crate::store::Store;
use crate::store::calendar::{AccountRow, CalendarRow};
use crate::temporal::TimeCtx;

/// The calendar belongs to the productivity module (design §1).
pub const MODULE: &str = "productivity";
/// Longest range over the API.
pub const MAX_RANGE_DAYS: i64 = 92;
/// Days `POST /v1/calendar/sync` refreshes from today on.
pub const SYNC_DAYS: i64 = 14;

/// Where calendar data comes from.
#[derive(Clone)]
pub struct Backends {
    pub event_store: Arc<dyn EventStore>,
    pub secrets: Arc<dyn SecretStore>,
    pub caldav: Arc<dyn CalDavFactory>,
    /// Debounce, poll tick and blind-store retry waits (shorter in tests).
    pub timing: Timing,
}

impl Backends {
    /// No EventKit, an in-memory secret store, the network CalDAV client: safe for tests and
    /// the default of [`crate::Options::new`].
    pub fn offline() -> Backends {
        Backends {
            event_store: Arc::new(lh_platform::calendar::Unsupported),
            secrets: Arc::new(lh_platform::secrets::MemoryStore::new()),
            caldav: Arc::new(lh_calendar::caldav::Network),
            timing: Timing::default(),
        }
    }

    /// The real system: EventKit (macOS) and the given secret store.
    pub fn system(secrets: Arc<dyn SecretStore>) -> Backends {
        Backends {
            event_store: lh_platform::calendar::system(),
            secrets,
            caldav: Arc::new(lh_calendar::caldav::Network),
            timing: Timing::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum CalError {
    Invalid(String),
    Auth(String),
    PermissionDenied(String),
    NotFound(String),
    AlreadyConnected(String),
    Unsupported(String),
    Unavailable(String),
    Internal(String),
}

impl std::fmt::Display for CalError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CalError::Invalid(m)
            | CalError::Auth(m)
            | CalError::PermissionDenied(m)
            | CalError::NotFound(m)
            | CalError::AlreadyConnected(m)
            | CalError::Unsupported(m)
            | CalError::Unavailable(m)
            | CalError::Internal(m) => write!(f, "{m}"),
        }
    }
}

impl From<SourceError> for CalError {
    fn from(e: SourceError) -> CalError {
        let m = e.to_string();
        match e {
            SourceError::Auth(_) => CalError::Auth(m),
            SourceError::PermissionDenied(_) => CalError::PermissionDenied(m),
            SourceError::Unsupported(_) => CalError::Unsupported(m),
            SourceError::Unavailable(_) => CalError::Unavailable(m),
            SourceError::Invalid(_) => CalError::Invalid(m),
        }
    }
}

impl From<crate::store::StoreError> for CalError {
    fn from(e: crate::store::StoreError) -> CalError {
        CalError::Internal(e.to_string())
    }
}

/// Secret store account of a CalDAV password.
pub fn secret_key(account_id: &str) -> String {
    format!("calendar:{account_id}")
}

/// Stable id of a calendar: `cal_` + 16 hex characters of SHA-256(account, source id).
pub fn calendar_id(account_id: &str, source_id: &str) -> String {
    let d = ring::digest::digest(
        &ring::digest::SHA256,
        format!("{account_id}\n{source_id}").as_bytes(),
    );
    let hex: String = d.as_ref()[..8].iter().map(|b| format!("{b:02x}")).collect();
    format!("cal_{hex}")
}

/// Parse a `from`/`to` pair (design §9): a date (`to` inclusive), a date-time without offset (in
/// `zone`) or an RFC 3339 instant. Missing `from`: today. Missing `to`: `days` whole days from
/// `from`'s day, else the end of `from`'s day.
pub fn parse_range(
    from: Option<&str>,
    to: Option<&str>,
    days: Option<&str>,
    zone: &TimeZone,
    now: Timestamp,
    max_days: i64,
) -> Result<Range, CalError> {
    enum P {
        Day(Date),
        At(Timestamp),
    }
    let parse = |s: &str, what: &str| -> Result<P, CalError> {
        let s = s.trim();
        // `Date` parsing also accepts a date-time (dropping the time): only bare dates here.
        if !s.contains(['T', 't', ' '])
            && let Ok(d) = s.parse::<Date>()
        {
            return Ok(P::Day(d));
        }
        if let Ok(t) = s.parse::<Timestamp>() {
            return Ok(P::At(t));
        }
        if let Ok(dt) = s.parse::<DateTime>()
            && let Ok(z) = dt.to_zoned_datetime(zone.clone())
        {
            return Ok(P::At(z.timestamp()));
        }
        Err(CalError::Invalid(format!(
            "`{what}` must be a date (2026-12-02) or a date-time (2026-12-02T10:00:00+03:00), got `{s}`"
        )))
    };
    let next_day = |d: Date| d.checked_add(Span::new().days(1)).unwrap_or(d);
    let from = match from.filter(|s| !s.trim().is_empty()) {
        Some(s) => parse(s, "from")?,
        None => P::Day(now.to_zoned_datetime(zone.clone()).date()),
    };
    let start = match &from {
        P::Day(d) => day_start(*d, zone),
        P::At(t) => *t,
    };
    let end = match to.filter(|s| !s.trim().is_empty()) {
        Some(s) => match parse(s, "to")? {
            P::Day(d) => day_start(next_day(d), zone),
            P::At(t) => t,
        },
        None => {
            let d = match from {
                P::Day(d) => d,
                P::At(t) => t.to_zoned_datetime(zone.clone()).date(),
            };
            let n = match days.map(str::trim).filter(|s| !s.is_empty()) {
                Some(s) => match s.parse::<i64>() {
                    Ok(n) if (1..=max_days).contains(&n) => n,
                    _ => {
                        return Err(CalError::Invalid(format!(
                            "`days` must be a whole number from 1 to {max_days}, got `{s}`"
                        )));
                    }
                },
                None => 1,
            };
            day_start(d.checked_add(Span::new().days(n)).unwrap_or(d), zone)
        }
    };
    if end <= start {
        return Err(CalError::Invalid(
            "the range is empty: `to` must be after `from`".into(),
        ));
    }
    let days = (end.as_second() - start.as_second()) as f64 / 86_400.0;
    if days > max_days as f64 + 0.05 {
        return Err(CalError::Invalid(format!(
            "the range is {days:.0} days long; at most {max_days} days at once"
        )));
    }
    Ok(Range::new(start, end))
}

/// `[start, end)` widened to whole days in `zone`.
fn whole_days(r: &Range, zone: &TimeZone) -> Range {
    let s = r.start.to_zoned_datetime(zone.clone()).date();
    let e = r.end.to_zoned_datetime(zone.clone());
    let mut ed = e.date();
    if day_start(ed, zone) < r.end {
        ed = ed.checked_add(Span::new().days(1)).unwrap_or(ed);
    }
    Range::new(day_start(s, zone), day_start(ed, zone))
}

fn us(t: Timestamp) -> i64 {
    t.as_microsecond()
}

/// RFC 3339 with the zone's offset.
pub fn wire_time(t: Timestamp, zone: &TimeZone) -> String {
    t.to_zoned_datetime(zone.clone())
        .strftime("%Y-%m-%dT%H:%M:%S%:z")
        .to_string()
}

/// One occurrence with its account, for answers.
#[derive(Debug, Clone)]
pub struct Found {
    pub account_id: String,
    pub event: Event,
}

/// Events (or free/busy) with what went wrong on the way.
#[derive(Debug, Clone, Default)]
pub struct Gathered {
    pub events: Vec<Found>,
    pub stale: bool,
    pub issues: Vec<CalendarIssue>,
}

pub struct Calendar {
    store: Store,
    time: Arc<TimeCtx>,
    backends: Backends,
    changes: tokio::sync::broadcast::Sender<CalendarChanged>,
    /// Last change token per (account, calendar source id); in memory, so the first poll
    /// after a start re-fetches (design §4).
    tokens: Mutex<HashMap<(String, String), ChangeToken>>,
    /// EventKit observer state and notification count.
    watch: Arc<crate::calendar_live::WatchStats>,
}

impl Calendar {
    pub fn new(store: Store, time: Arc<TimeCtx>, backends: Backends) -> Calendar {
        Calendar {
            store,
            time,
            backends,
            changes: tokio::sync::broadcast::channel(16).0,
            tokens: Mutex::new(HashMap::new()),
            watch: Arc::default(),
        }
    }

    /// EventKit change notifications seen so far (`GET /v1/calendar/watch`).
    pub fn watch_stats(&self) -> &Arc<crate::calendar_live::WatchStats> {
        &self.watch
    }

    pub fn backends(&self) -> &Backends {
        &self.backends
    }

    /// `calendar_changed` announcements from now on.
    pub fn subscribe(&self) -> tokio::sync::broadcast::Receiver<CalendarChanged> {
        self.changes.subscribe()
    }

    /// Announce changed days (nothing when there are none).
    pub fn announce(&self, days: &BTreeSet<Date>) {
        if days.is_empty() {
            return;
        }
        let days: Vec<String> = days.iter().map(|d| d.to_string()).collect();
        tracing::info!(days = ?days, "calendar changed");
        let _ = self.changes.send(CalendarChanged { days });
    }

    /// Minutes a fetch of an account of `kind` stays fresh (settings `calendar.*`).
    pub fn refresh_minutes(&self, kind: &str) -> u32 {
        let c = self.time.settings.current().calendar;
        if kind == "eventkit" {
            c.eventkit_refresh_minutes
        } else {
            c.refresh_minutes
        }
        .max(1)
    }

    pub async fn account_rows(&self) -> Result<Vec<AccountRow>, CalError> {
        Ok(self.store.call(|db| db.calendar_accounts()).await?)
    }

    pub fn zone(&self) -> TimeZone {
        self.time.zone()
    }

    pub fn now(&self) -> Timestamp {
        self.time.now().timestamp()
    }

    pub fn zone_name(&self) -> String {
        self.zone().iana_name().unwrap_or("UTC").to_string()
    }

    pub async fn accounts(&self) -> Result<Vec<CalendarAccount>, CalError> {
        Ok(self
            .store
            .call(|db| db.calendar_accounts())
            .await?
            .into_iter()
            .map(|a| a.account)
            .collect())
    }

    async fn secret(&self, key: String) -> Result<Option<String>, CalError> {
        let s = self.backends.secrets.clone();
        tokio::task::spawn_blocking(move || s.get(&key))
            .await
            .map_err(|e| CalError::Internal(e.to_string()))?
            .map_err(|e| CalError::Internal(format!("secret store: {e}")))
    }

    /// The source of an account. CalDAV reads its password from the secret store.
    async fn source(&self, a: &AccountRow) -> Result<Arc<dyn CalendarSource>, CalError> {
        match a.account.kind.as_str() {
            "eventkit" => Ok(Arc::new(
                EventKitSource::new(self.backends.event_store.clone())
                    .with_blind_retry(self.backends.timing.blind_retry),
            )),
            "caldav" => {
                let password = self
                    .secret(secret_key(&a.account.id))
                    .await?
                    .ok_or_else(|| {
                        CalError::Auth(format!(
                            "the password of calendar account {} is missing; connect it again",
                            a.account.id
                        ))
                    })?;
                let creds = Credentials {
                    username: a.account.username.clone().unwrap_or_default(),
                    password,
                };
                Ok(self.backends.caldav.open(
                    a.account.url.as_deref().unwrap_or_default(),
                    a.home_url.as_deref(),
                    creds,
                )?)
            }
            k => Err(CalError::Internal(format!("unknown calendar kind `{k}`"))),
        }
    }

    fn rows(account_id: &str, cals: Vec<lh_calendar::CalendarInfo>) -> Vec<CalendarRow> {
        cals.into_iter()
            .map(|c| CalendarRow {
                info: CalendarInfo {
                    id: calendar_id(account_id, &c.source_id),
                    account_id: account_id.to_string(),
                    name: c.name,
                    color: c.color,
                },
                source_id: c.source_id,
            })
            .collect()
    }

    /// Connect an account (design §4, §5). EventKit asks the system only here and only when
    /// access was never decided.
    pub async fn connect(&self, req: NewCalendarAccount) -> Result<ConnectedAccount, CalError> {
        let id = uuid::Uuid::now_v7().to_string();
        let created_at = self.store.db().stamp();
        let (row, cals, secret) = match req.kind.as_str() {
            "eventkit" => {
                let es = self.backends.event_store.clone();
                if !es.supported() {
                    return Err(CalError::Unsupported(
                        "EventKit is only available on macOS; use CalDAV here: lh calendar connect caldav --url URL --user NAME".into(),
                    ));
                }
                let existing = self
                    .store
                    .call(|db| db.calendar_accounts())
                    .await?
                    .into_iter()
                    .find(|a| a.account.kind == "eventkit");
                let (before, access) = tokio::task::spawn_blocking(move || {
                    let before = es.status();
                    let after = match before {
                        Access::NotDetermined => es.request_access(),
                        a => Ok(a),
                    };
                    after.map(|a| (before, a))
                })
                .await
                .map_err(|e| CalError::Internal(e.to_string()))?
                .map_err(lh_calendar::eventkit::map_error)?;
                if access != Access::FullAccess {
                    return Err(CalError::PermissionDenied(
                        lh_platform::calendar::access_hint(access),
                    ));
                }
                if let Some(a) = existing {
                    if before == Access::FullAccess {
                        return Err(CalError::AlreadyConnected(
                            "the macOS calendars are already connected".into(),
                        ));
                    }
                    // Access was undecided for this lhd (a new binary path: macOS keys the
                    // permission of a bare executable by its path) and the user just allowed
                    // it: keep the account and its calendars, read them again now
                    // (fix-calendar-access).
                    return self.reauthorized(a).await;
                }
                let src = EventKitSource::new(self.backends.event_store.clone());
                let cals = src.calendars().await?;
                let row = AccountRow {
                    account: CalendarAccount {
                        id: id.clone(),
                        kind: "eventkit".into(),
                        name: req.name.clone().unwrap_or_else(|| "macOS Calendar".into()),
                        url: None,
                        username: None,
                        created_at,
                        last_sync: None,
                        last_error: None,
                    },
                    home_url: None,
                };
                (row, cals, None)
            }
            "caldav" => {
                let url = req
                    .url
                    .clone()
                    .filter(|s| !s.trim().is_empty())
                    .ok_or_else(|| CalError::Invalid("`url` is required for CalDAV".into()))?;
                let url = lh_calendar::caldav::check_url(&url)?.to_string();
                let username = req
                    .username
                    .clone()
                    .filter(|s| !s.trim().is_empty())
                    .ok_or_else(|| CalError::Invalid("`username` is required for CalDAV".into()))?;
                let password = req
                    .password
                    .clone()
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| CalError::Invalid("`password` is required for CalDAV".into()))?;
                let creds = Credentials {
                    username: username.clone(),
                    password: password.clone(),
                };
                let d = self.backends.caldav.discover(&url, creds).await?;
                let name = req.name.clone().unwrap_or_else(|| {
                    url::Url::parse(&url)
                        .ok()
                        .and_then(|u| u.host_str().map(str::to_string))
                        .unwrap_or_else(|| "CalDAV".into())
                });
                let row = AccountRow {
                    account: CalendarAccount {
                        id: id.clone(),
                        kind: "caldav".into(),
                        name,
                        url: Some(url),
                        username: Some(username),
                        created_at,
                        last_sync: None,
                        last_error: None,
                    },
                    home_url: d.home,
                };
                (row, d.calendars, Some(password))
            }
            k => {
                return Err(CalError::Invalid(format!(
                    "unknown calendar kind `{k}`; use `eventkit` or `caldav`"
                )));
            }
        };
        if let Some(p) = secret {
            let s = self.backends.secrets.clone();
            let key = secret_key(&id);
            tokio::task::spawn_blocking(move || s.set(&key, &p))
                .await
                .map_err(|e| CalError::Internal(e.to_string()))?
                .map_err(|e| CalError::Internal(format!("cannot store the password: {e}")))?;
        }
        let rows = Self::rows(&id, cals);
        let (r2, rows2) = (row.clone(), rows.clone());
        self.store
            .call(move |db| {
                db.insert_calendar_account(&r2)?;
                db.replace_calendars(&r2.account.id, &rows2)
            })
            .await?;
        tracing::info!(account = %id, kind = %row.account.kind, calendars = rows.len(), "calendar account connected");
        Ok(ConnectedAccount {
            account: row.account,
            calendars: rows.into_iter().map(|r| r.info).collect(),
        })
    }

    /// The system calendar permission (`GET /v1/calendar/access`); never shows a dialog.
    pub async fn access(&self) -> Result<lh_proto::calendar::CalendarAccess, CalError> {
        let eventkit_connected = self
            .store
            .call(|db| db.calendar_accounts())
            .await?
            .iter()
            .any(|a| a.account.kind == "eventkit");
        let es = self.backends.event_store.clone();
        let (supported, access) = tokio::task::spawn_blocking(move || {
            let s = es.supported();
            (s, if s { es.status() } else { Access::Restricted })
        })
        .await
        .map_err(|e| CalError::Internal(e.to_string()))?;
        Ok(lh_proto::calendar::CalendarAccess {
            supported,
            access: access.as_str().into(),
            eventkit_connected,
            hint: if supported {
                lh_platform::calendar::access_hint(access)
            } else {
                "EventKit is only available on macOS".into()
            },
        })
    }

    /// An existing EventKit account after access was granted again: refresh its calendars,
    /// drop the stale cache, clear the recorded error.
    async fn reauthorized(&self, a: AccountRow) -> Result<ConnectedAccount, CalError> {
        let r = self.refresh_calendars(&a).await;
        self.record(&a.account.id, &r).await;
        r?;
        self.invalidate(&a.account.id).await?;
        let id = a.account.id.clone();
        let account = self
            .store
            .call(move |db| db.calendar_account(&id))
            .await?
            .map(|r| r.account)
            .unwrap_or(a.account);
        let id = account.id.clone();
        let calendars = self
            .store
            .call(move |db| db.calendars(Some(&id)))
            .await?
            .into_iter()
            .map(|r| r.info)
            .collect();
        tracing::info!(account = %account.id, "calendar access granted again; account kept");
        Ok(ConnectedAccount { account, calendars })
    }

    /// Forget an account: its cache and its password.
    pub async fn disconnect(&self, id: &str) -> Result<(), CalError> {
        let id2 = id.to_string();
        let Some(a) = self.store.call(move |db| db.calendar_account(&id2)).await? else {
            return Err(CalError::NotFound(format!(
                "calendar account {id} not found"
            )));
        };
        if a.account.kind == "caldav" {
            let s = self.backends.secrets.clone();
            let key = secret_key(id);
            let r = tokio::task::spawn_blocking(move || s.delete(&key))
                .await
                .map_err(|e| CalError::Internal(e.to_string()))?;
            if let Err(e) = r {
                tracing::warn!(account = %id, "cannot delete the calendar password: {e}");
            }
        }
        let id2 = id.to_string();
        self.store
            .call(move |db| db.delete_calendar_account(&id2))
            .await?;
        Ok(())
    }

    fn issue(account_id: &str, e: &CalError) -> CalendarIssue {
        let code = match e {
            CalError::Auth(_) => "auth_failed",
            CalError::PermissionDenied(_) => "permission_denied",
            CalError::Unsupported(_) => "unsupported",
            CalError::Invalid(_) => "invalid_request",
            CalError::NotFound(_) => "not_found",
            CalError::AlreadyConnected(_) => "already_connected",
            CalError::Unavailable(_) | CalError::Internal(_) => "unavailable",
        };
        CalendarIssue {
            account_id: account_id.to_string(),
            code: code.into(),
            message: e.to_string(),
        }
    }

    pub(crate) async fn record(&self, account_id: &str, result: &Result<(), CalError>) {
        let id = account_id.to_string();
        let stamp = self.store.db().stamp();
        let (ok, err) = match result {
            Ok(()) => (Some(stamp), None),
            Err(e) => (None, Some(e.to_string())),
        };
        let r = self
            .store
            .call(move |db| db.set_calendar_sync(&id, ok.as_deref(), err.as_deref()))
            .await;
        if let Err(e) = r {
            tracing::warn!("calendar: cannot record a sync: {e}");
        }
    }

    /// Calendars of every account; `refresh` re-reads them from the sources first.
    pub async fn calendars(&self, refresh: bool) -> Result<CalendarList, CalError> {
        let mut issues = Vec::new();
        if refresh {
            for a in self.store.call(|db| db.calendar_accounts()).await? {
                let r = self.refresh_calendars(&a).await;
                if let Err(e) = &r {
                    issues.push(Self::issue(&a.account.id, e));
                }
                self.record(&a.account.id, &r).await;
            }
        }
        let calendars = self
            .store
            .call(|db| db.calendars(None))
            .await?
            .into_iter()
            .map(|r| r.info)
            .collect();
        Ok(CalendarList { calendars, issues })
    }

    async fn refresh_calendars(&self, a: &AccountRow) -> Result<(), CalError> {
        let src = self.source(a).await?;
        let cals = src.calendars().await?;
        let rows = Self::rows(&a.account.id, cals);
        let id = a.account.id.clone();
        self.store
            .call(move |db| db.replace_calendars(&id, &rows))
            .await?;
        Ok(())
    }

    /// Fetch `range` (whole days) of one account into the cache.
    async fn fetch(&self, a: &AccountRow, range: &Range, zone: &TimeZone) -> Result<(), CalError> {
        self.fetch_of(a, range, zone, None).await
    }

    /// [`Calendar::fetch`] of some calendars only (`source_id`s; all when `None`).
    async fn fetch_of(
        &self,
        a: &AccountRow,
        range: &Range,
        zone: &TimeZone,
        only: Option<&[String]>,
    ) -> Result<(), CalError> {
        let id = a.account.id.clone();
        let cals = self.store.call(move |db| db.calendars(Some(&id))).await?;
        if cals.is_empty() {
            return Ok(());
        }
        let window = whole_days(range, zone);
        let src = self.source(a).await?;
        let ids: Vec<String> = cals
            .iter()
            .map(|c| c.source_id.clone())
            .filter(|s| only.is_none_or(|o| o.contains(s)))
            .collect();
        let only_ids: Option<Vec<String>> = only.map(|_| {
            cals.iter()
                .filter(|c| ids.contains(&c.source_id))
                .map(|c| c.info.id.clone())
                .collect()
        });
        let found = src.events(&ids, window, zone).await?;
        let rows: Vec<(Event, i64, i64)> = found
            .into_iter()
            .filter_map(|mut e| {
                let c = cals.iter().find(|c| c.source_id == e.calendar)?;
                e.calendar = c.info.id.clone();
                let (s, en) = e.when.bounds(zone);
                Some((e, us(s), us(en)))
            })
            .collect();
        tracing::debug!(account = %a.account.id, calendars = ids.len(), events = rows.len(), "calendar fetched");
        let id = a.account.id.clone();
        let now = us(self.now());
        self.store
            .call(move |db| match &only_ids {
                None => db.store_calendar_window(&id, us(window.start), us(window.end), now, &rows),
                Some(o) => db.store_calendar_window_of(
                    &id,
                    o,
                    us(window.start),
                    us(window.end),
                    now,
                    &rows,
                ),
            })
            .await?;
        Ok(())
    }

    /// Whether a window younger than `fresh_us` covers `r` (`fresh_us: None`: of any age).
    fn fresh(
        windows: &[crate::store::calendar::Window],
        r: &Range,
        now_us: i64,
        fresh_us: Option<i64>,
    ) -> bool {
        windows.iter().any(|w| {
            w.start_us <= us(r.start)
                && w.end_us >= us(r.end)
                && fresh_us.is_none_or(|f| now_us - w.synced_us < f)
        })
    }

    /// Today plus [`SYNC_DAYS`] days, the range refreshes re-read.
    pub fn sync_range(&self) -> Range {
        let zone = self.zone();
        let today = self.now().to_zoned_datetime(zone.clone()).date();
        let end = today
            .checked_add(Span::new().days(SYNC_DAYS))
            .unwrap_or(today);
        Range::new(day_start(today, &zone), day_start(end, &zone))
    }

    async fn snapshot(&self, account_id: &str, r: &Range) -> Result<Vec<Event>, CalError> {
        let (id, s, e) = (account_id.to_string(), us(r.start), us(r.end));
        Ok(self
            .store
            .call(move |db| db.cached_events(&id, s, e))
            .await?)
    }

    /// Re-read [`Calendar::sync_range`] of one account (only the calendars `only`, by
    /// `source_id`, when given) and return the days whose occurrences changed.
    pub async fn refresh(
        &self,
        a: &AccountRow,
        only: Option<&[String]>,
    ) -> Result<BTreeSet<Date>, CalError> {
        let zone = self.zone();
        let range = whole_days(&self.sync_range(), &zone);
        let before = self.snapshot(&a.account.id, &range).await?;
        self.fetch_of(a, &range, &zone, only).await?;
        let after = self.snapshot(&a.account.id, &range).await?;
        Ok(changed_days(&before, &after, &range, &zone))
    }

    /// Forget an account's cached windows, so the next read fetches.
    pub async fn invalidate(&self, account_id: &str) -> Result<(), CalError> {
        let id = account_id.to_string();
        Ok(self
            .store
            .call(move |db| db.drop_calendar_windows(&id))
            .await?)
    }

    /// One CalDAV poll (design §4): check change tokens, re-fetch only changed calendars,
    /// else mark the cache fresh. Returns the changed days.
    pub async fn poll(&self, a: &AccountRow) -> Result<BTreeSet<Date>, CalError> {
        let id = a.account.id.clone();
        let cals = self.store.call(move |db| db.calendars(Some(&id))).await?;
        if cals.is_empty() {
            return Ok(BTreeSet::new());
        }
        let src = self.source(a).await?;
        let known: Vec<(String, Option<ChangeToken>)> = {
            let t = self.tokens.lock().expect("tokens");
            cals.iter()
                .map(|c| {
                    let k = (a.account.id.clone(), c.source_id.clone());
                    (c.source_id.clone(), t.get(&k).cloned())
                })
                .collect()
        };
        let checks = src.check_changes(&known).await?;
        let changed: Vec<String> = checks
            .iter()
            .filter(|c| c.changed)
            .map(|c| c.source_id.clone())
            .collect();
        let id = a.account.id.clone();
        let windows = self.store.call(move |db| db.calendar_windows(&id)).await?;
        let zone = self.zone();
        let covered = Self::fresh(&windows, &whole_days(&self.sync_range(), &zone), 0, None);
        let now = us(self.now());
        let days = if changed.is_empty() && covered {
            let id = a.account.id.clone();
            self.store
                .call(move |db| db.touch_calendar_windows(&id, now))
                .await?;
            BTreeSet::new()
        } else {
            // other windows may hold old copies of the changed calendars
            self.invalidate(&a.account.id).await?;
            let only = (covered && changed.len() < cals.len()).then_some(changed.as_slice());
            self.refresh(a, only).await?
        };
        let mut t = self.tokens.lock().expect("tokens");
        for c in checks {
            let k = (a.account.id.clone(), c.source_id);
            match c.token {
                Some(tok) => t.insert(k, tok),
                None => t.remove(&k),
            };
        }
        Ok(days)
    }

    /// Occurrences overlapping `range` from every account (or only `calendars`, by id), from
    /// the cache when it is fresh, else fetched; a failing source gives its cached data,
    /// `stale` and an issue.
    pub async fn events(
        &self,
        range: &Range,
        calendars: &[String],
        force: bool,
    ) -> Result<Gathered, CalError> {
        let zone = self.zone();
        let now_us = us(self.now());
        let mut g = Gathered::default();
        for a in self.store.call(|db| db.calendar_accounts()).await? {
            let id = a.account.id.clone();
            let windows = self.store.call(move |db| db.calendar_windows(&id)).await?;
            let fresh_us = i64::from(self.refresh_minutes(&a.account.kind)) * 60 * 1_000_000;
            if force || !Self::fresh(&windows, range, now_us, Some(fresh_us)) {
                let r = self.fetch(&a, range, &zone).await;
                if let Err(e) = &r {
                    tracing::warn!(account = %a.account.id, "calendar fetch failed: {e}");
                    g.stale = true;
                    g.issues.push(Self::issue(&a.account.id, e));
                }
                self.record(&a.account.id, &r).await;
            }
            // Stored bounds of all-day events depend on the zone at sync time: read a day
            // more on each side and filter exactly here.
            let (s, e) = (
                us(range.start) - 86_400_000_000,
                us(range.end) + 86_400_000_000,
            );
            let id = a.account.id.clone();
            let cached = self
                .store
                .call(move |db| db.cached_events(&id, s, e))
                .await?;
            g.events.extend(
                cached
                    .into_iter()
                    .filter(|e| e.when.overlaps(range, &zone))
                    .filter(|e| calendars.is_empty() || calendars.contains(&e.calendar))
                    .map(|event| Found {
                        account_id: a.account.id.clone(),
                        event,
                    }),
            );
        }
        g.events.sort_by_key(|f| {
            let (s, _) = f.event.when.bounds(&zone);
            let day = s.to_zoned_datetime(zone.clone()).date();
            (
                day,
                matches!(f.event.when, When::Timed { .. }),
                s,
                f.event.title.clone(),
            )
        });
        Ok(g)
    }

    /// Wire form of gathered events.
    pub async fn events_view(
        &self,
        range: &Range,
        g: Gathered,
    ) -> Result<CalendarEvents, CalError> {
        let zone = self.zone();
        let names: Vec<CalendarRow> = self.store.call(|db| db.calendars(None)).await?;
        let events = g
            .events
            .into_iter()
            .map(|f| {
                let e = f.event;
                let busy = e.busy();
                let (start, end, all_day) = match e.when {
                    When::Timed { start, end } => {
                        (wire_time(start, &zone), wire_time(end, &zone), false)
                    }
                    When::AllDay { start, end } => {
                        let last = end
                            .checked_sub(Span::new().days(1))
                            .unwrap_or(end)
                            .max(start);
                        (start.to_string(), last.to_string(), true)
                    }
                };
                CalendarEvent {
                    calendar: names
                        .iter()
                        .find(|c| c.info.id == e.calendar)
                        .map(|c| c.info.name.clone())
                        .unwrap_or_default(),
                    calendar_id: e.calendar,
                    account_id: f.account_id,
                    uid: e.uid,
                    instance: e.instance,
                    title: e.title,
                    location: e.location,
                    start,
                    end,
                    all_day,
                    tz: e.tz,
                    status: e.status.as_str().into(),
                    busy,
                    recurring: e.recurring,
                    attendees: e
                        .attendees
                        .into_iter()
                        .map(|a| lh_proto::calendar::Attendee {
                            name: a.name,
                            email: a.email,
                        })
                        .collect(),
                }
            })
            .collect();
        Ok(CalendarEvents {
            zone: self.zone_name(),
            from: wire_time(range.start, &zone),
            to: wire_time(range.end, &zone),
            events,
            stale: g.stale,
            issues: g.issues,
        })
    }

    pub async fn free_busy(&self, range: &Range) -> Result<FreeBusy, CalError> {
        let zone = self.zone();
        let g = self.events(range, &[], false).await?;
        let evs: Vec<Event> = g.events.into_iter().map(|f| f.event).collect();
        let busy = lh_calendar::free_busy(&evs, range, &zone)
            .into_iter()
            .map(|r| BusyInterval {
                start: wire_time(r.start, &zone),
                end: wire_time(r.end, &zone),
            })
            .collect();
        Ok(FreeBusy {
            zone: self.zone_name(),
            from: wire_time(range.start, &zone),
            to: wire_time(range.end, &zone),
            busy,
            stale: g.stale,
            issues: g.issues,
        })
    }

    /// Re-read calendars and today plus [`SYNC_DAYS`] days for every account; changed days
    /// are announced.
    pub async fn sync(&self) -> Result<CalendarSynced, CalError> {
        let mut issues = Vec::new();
        let mut days = BTreeSet::new();
        for a in self.store.call(|db| db.calendar_accounts()).await? {
            let mut r = self.refresh_calendars(&a).await;
            if r.is_ok() {
                r = self.refresh(&a, None).await.map(|d| days.extend(d));
            }
            if let Err(e) = &r {
                issues.push(Self::issue(&a.account.id, e));
            }
            self.record(&a.account.id, &r).await;
        }
        self.announce(&days);
        Ok(CalendarSynced {
            accounts: self.accounts().await?,
            issues,
        })
    }

    /// Whether any account is connected.
    pub async fn connected(&self) -> Result<bool, CalError> {
        Ok(!self
            .store
            .call(|db| db.calendar_accounts())
            .await?
            .is_empty())
    }
}

/// Days of `range` (in `zone`) on which `before` and `after` differ: an occurrence added,
/// removed or changed in any field marks every day it covers.
pub fn changed_days(
    before: &[Event],
    after: &[Event],
    range: &Range,
    zone: &TimeZone,
) -> BTreeSet<Date> {
    let key = |e: &Event| format!("{e:?}");
    let a: BTreeSet<String> = before.iter().map(key).collect();
    let b: BTreeSet<String> = after.iter().map(key).collect();
    let first = range.start.to_zoned_datetime(zone.clone()).date();
    let last = range
        .end
        .checked_sub(Span::new().microseconds(1))
        .unwrap_or(range.end)
        .to_zoned_datetime(zone.clone())
        .date();
    let mut out = BTreeSet::new();
    for e in before
        .iter()
        .filter(|e| !b.contains(&key(e)))
        .chain(after.iter().filter(|e| !a.contains(&key(e))))
    {
        let (s, en) = e.when.bounds(zone);
        let mut d = s.to_zoned_datetime(zone.clone()).date().max(first);
        let end = en
            .checked_sub(Span::new().microseconds(1))
            .unwrap_or(en)
            .max(s)
            .to_zoned_datetime(zone.clone())
            .date()
            .min(last);
        while d <= end {
            out.insert(d);
            match d.tomorrow() {
                Ok(n) => d = n,
                Err(_) => break,
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ts(s: &str) -> Timestamp {
        s.parse().unwrap()
    }

    #[test]
    fn ranges() {
        let z = TimeZone::get("Europe/Moscow").unwrap();
        let now = ts("2026-12-01T09:00:00Z");
        let r = parse_range(None, None, None, &z, now, 92).unwrap();
        assert_eq!(r.start, ts("2026-11-30T21:00:00Z"));
        assert_eq!(r.end, ts("2026-12-01T21:00:00Z"));
        let r = parse_range(Some("2026-12-02"), Some("2026-12-03"), None, &z, now, 92).unwrap();
        assert_eq!(r.start, ts("2026-12-01T21:00:00Z"));
        assert_eq!(r.end, ts("2026-12-03T21:00:00Z"));
        let r = parse_range(
            Some("2026-12-02T10:00"),
            Some("2026-12-02T12:00:00+03:00"),
            None,
            &z,
            now,
            92,
        )
        .unwrap();
        assert_eq!(r.start, ts("2026-12-02T07:00:00Z"));
        assert_eq!(r.end, ts("2026-12-02T09:00:00Z"));
        assert!(parse_range(Some("2026-12-03"), Some("2026-12-02"), None, &z, now, 92).is_err());
        assert!(parse_range(Some("завтра"), None, None, &z, now, 92).is_err());
        let r = parse_range(Some("2026-12-02"), None, Some("7"), &z, now, 92).unwrap();
        assert_eq!(r.end, ts("2026-12-08T21:00:00Z"));
        assert!(parse_range(None, None, Some("0"), &z, now, 92).is_err());
    }

    #[test]
    fn range_too_long() {
        let z = TimeZone::UTC;
        let now = ts("2026-12-01T09:00:00Z");
        let e = parse_range(
            Some("2026-01-01"),
            Some("2026-12-31"),
            None,
            &z,
            now,
            MAX_RANGE_DAYS,
        )
        .unwrap_err();
        assert!(matches!(e, CalError::Invalid(_)));
        assert!(
            parse_range(
                Some("2026-01-01"),
                Some("2026-04-02"),
                None,
                &z,
                now,
                MAX_RANGE_DAYS
            )
            .is_ok()
        );
    }

    #[test]
    fn calendar_ids_are_stable() {
        assert_eq!(calendar_id("a", "x"), calendar_id("a", "x"));
        assert_ne!(calendar_id("a", "x"), calendar_id("b", "x"));
        assert_eq!(calendar_id("a", "x").len(), 20);
    }

    #[test]
    fn whole_days_widen() {
        let z = TimeZone::UTC;
        let r = whole_days(
            &Range::new(ts("2026-12-02T10:00:00Z"), ts("2026-12-02T12:00:00Z")),
            &z,
        );
        assert_eq!(r.start, ts("2026-12-02T00:00:00Z"));
        assert_eq!(r.end, ts("2026-12-03T00:00:00Z"));
    }
}
