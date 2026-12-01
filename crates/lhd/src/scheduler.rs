//! The scheduler (spec: daily-brief, "Scheduler"; add-daily-brief design §2–§4).
//!
//! Jobs come from the module registry; their planned runs live in `lh.db` (`scheduler_jobs`),
//! so a restart or a sleeping Mac does not lose them. Every tick compares the wall clock with
//! the stored next run: a run missed while the Mac slept or the daemon was stopped is done
//! once, late, if it is still the same local day and before the quiet hours start; otherwise
//! it is skipped. Times are computed by code in the user's zone (jiff), so DST changes move
//! nothing: a local time that does not exist runs at the first moment after the gap, a local
//! time that occurs twice runs once.

use std::sync::Arc;
use std::time::Duration;

use jiff::civil::{Date, Time};
use jiff::tz::TimeZone;
use jiff::{Timestamp, ZonedDateTime};
use lh_proto::brief::{JobInfo, JobList};
use tokio::sync::Mutex;

use crate::brief::Briefs;
use crate::modules::ModuleRegistry;
use crate::settings::{NudgeSettings, SettingsFile, Weekday};
use crate::store::Store;
use crate::store::brief::JobRow;
use crate::temporal::TimeCtx;

/// How often the background loop looks at the clock. Short enough that a wake from sleep is
/// noticed within this time even when the monotonic timer did not run during sleep.
pub const TICK: Duration = Duration::from_secs(30);

/// A run this late after its planned time still counts as on time.
pub const GRACE_US: i64 = 5 * 60 * 1_000_000;

/// How a job is held back by the reminder settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// The morning brief: runs every day, also on quiet days, never inside quiet hours, does
    /// not count against the daily reminder limit.
    Brief,
    /// A reminder: not on quiet days, not inside quiet hours, at most `daily_limit` a day;
    /// held-back reminders go to the next brief ([`admit_reminder`]).
    Reminder,
}

/// A job the scheduler runs.
#[derive(Debug, Clone, Copy)]
pub struct JobDef {
    pub id: &'static str,
    pub module: &'static str,
    pub part: Option<&'static str>,
    pub kind: Kind,
}

/// Jobs with an implementation. The registry declares more (`weekly_review`, `goal_nudges`);
/// they join here when they are built.
pub const JOBS: &[JobDef] = &[JobDef {
    id: "morning_brief",
    module: "productivity",
    part: None,
    kind: Kind::Brief,
}];

/// `HH:MM`.
pub fn parse_hhmm(s: &str) -> Option<Time> {
    let (h, m) = s.trim().split_once(':')?;
    Time::new(h.parse().ok()?, m.parse().ok()?, 0, 0).ok()
}

/// Whether a local time is inside `[from, to)`; the interval may cross midnight.
pub fn in_quiet(t: Time, from: Time, to: Time) -> bool {
    if from == to {
        false
    } else if from < to {
        t >= from && t < to
    } else {
        t >= from || t < to
    }
}

fn quiet(n: &NudgeSettings) -> (Time, Time) {
    (
        parse_hhmm(&n.quiet_hours.from).unwrap_or(Time::constant(21, 0, 0, 0)),
        parse_hhmm(&n.quiet_hours.to).unwrap_or(Time::constant(9, 0, 0, 0)),
    )
}

/// Local time of the morning brief: `modules.productivity.brief_time`, else the end of the
/// quiet hours; a time inside the quiet hours moves to their end.
pub fn brief_time(s: &SettingsFile) -> Time {
    let (from, to) = quiet(&s.nudges);
    let t = s
        .modules
        .productivity
        .brief_time
        .as_deref()
        .and_then(parse_hhmm)
        .unwrap_or(to);
    if in_quiet(t, from, to) { to } else { t }
}

/// The instant of a local date and time. A time in a DST gap gives the instant after the gap,
/// a time that occurs twice gives the first one.
pub fn at(d: Date, t: Time, zone: &TimeZone) -> Timestamp {
    zone.to_ambiguous_timestamp(d.to_datetime(t))
        .compatible()
        .unwrap_or(Timestamp::MAX)
}

fn date_of(ts: Timestamp, zone: &TimeZone) -> Date {
    ts.to_zoned_datetime(zone.clone()).date()
}

/// The first daily occurrence strictly after `after`.
pub fn next_after(after: Timestamp, t: Time, zone: &TimeZone) -> Timestamp {
    let d = date_of(after, zone);
    let c = at(d, t, zone);
    if c > after {
        c
    } else {
        at(d.tomorrow().unwrap_or(d), t, zone)
    }
}

/// The last daily occurrence at or before `now`.
pub fn latest_at_or_before(now: Timestamp, t: Time, zone: &TimeZone) -> Timestamp {
    let d = date_of(now, zone);
    let c = at(d, t, zone);
    if c <= now {
        c
    } else {
        at(d.yesterday().unwrap_or(d), t, zone)
    }
}

/// What to do with a job at `now`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    /// Not due yet.
    Wait,
    /// Run now for the occurrence at this instant (on time or late the same day).
    Run(Timestamp),
    /// The occurrence at this instant was missed too long ago; skip it.
    Skip(Timestamp),
}

/// The missed-run policy: a due job runs for its latest occurrence when that is within
/// [`GRACE_US`], or on the same local day before `cutoff` (the start of the quiet hours);
/// older or later ones are skipped. Several missed days give at most one run.
pub fn decide(
    next_run: Timestamp,
    now: Timestamp,
    t: Time,
    zone: &TimeZone,
    cutoff: Time,
) -> Decision {
    if now < next_run {
        return Decision::Wait;
    }
    let occ = latest_at_or_before(now, t, zone);
    if now.as_microsecond() - occ.as_microsecond() <= GRACE_US {
        return Decision::Run(occ);
    }
    let z = now.to_zoned_datetime(zone.clone());
    let cutoff = if cutoff > t { cutoff } else { Time::MAX };
    if z.date() == date_of(occ, zone) && z.time() < cutoff {
        Decision::Run(occ)
    } else {
        Decision::Skip(occ)
    }
}

fn weekday(w: jiff::civil::Weekday) -> Weekday {
    use jiff::civil::Weekday as J;
    match w {
        J::Monday => Weekday::Mon,
        J::Tuesday => Weekday::Tue,
        J::Wednesday => Weekday::Wed,
        J::Thursday => Weekday::Thu,
        J::Friday => Weekday::Fri,
        J::Saturday => Weekday::Sat,
        J::Sunday => Weekday::Sun,
    }
}

/// Whether the day is a quiet day (`nudges.quiet_days`): only the brief.
pub fn is_quiet_day(d: Date, n: &NudgeSettings) -> bool {
    n.quiet_days.contains(&weekday(d.weekday()))
}

/// Where a reminder goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Admit {
    Now,
    /// Held back by a quiet day, the quiet hours or the daily limit: shown in the next brief.
    ToBrief,
}

/// Quiet days, quiet hours and the daily limit for a reminder at `now`, `sent_today` reminders
/// having gone out already (concept §5.15).
pub fn admit_reminder(now: &ZonedDateTime, n: &NudgeSettings, sent_today: u32) -> Admit {
    let (from, to) = quiet(n);
    if is_quiet_day(now.date(), n) || in_quiet(now.time(), from, to) || sent_today >= n.daily_limit
    {
        Admit::ToBrief
    } else {
        Admit::Now
    }
}

/// Runs the jobs of [`JOBS`].
pub struct Scheduler {
    store: Store,
    time: Arc<TimeCtx>,
    modules: Arc<ModuleRegistry>,
    briefs: Arc<Briefs>,
    /// One tick at a time.
    busy: Mutex<()>,
}

fn ts(us: i64) -> Timestamp {
    Timestamp::from_microsecond(us).unwrap_or(Timestamp::UNIX_EPOCH)
}

fn wire(us: i64, zone: &TimeZone) -> String {
    ts(us)
        .to_zoned_datetime(zone.clone())
        .strftime("%Y-%m-%dT%H:%M:%S%:z")
        .to_string()
}

impl Scheduler {
    pub fn new(
        store: Store,
        time: Arc<TimeCtx>,
        modules: Arc<ModuleRegistry>,
        briefs: Arc<Briefs>,
    ) -> Scheduler {
        Scheduler {
            store,
            time,
            modules,
            briefs,
            busy: Mutex::new(()),
        }
    }

    /// Local time, zone and schedule key of a job under the current settings.
    fn schedule(&self, def: &JobDef, s: &SettingsFile) -> (Time, TimeZone, String) {
        let zone = self.time.zone();
        let t = match def.kind {
            Kind::Brief | Kind::Reminder => brief_time(s),
        };
        let key = format!(
            "daily {} {}",
            t.strftime("%H:%M"),
            zone.iana_name().unwrap_or("UTC")
        );
        (t, zone, key)
    }

    fn active(&self, def: &JobDef, s: &SettingsFile) -> bool {
        self.modules.active(s).allows(def.module, def.part)
    }

    /// Look at every job once: plan new ones, re-plan after a schedule change, run or skip due
    /// ones. Returns `(job id, status)` for each job that came due.
    pub async fn tick(&self) -> Vec<(String, String)> {
        let _one = self.busy.lock().await;
        let mut out = Vec::new();
        for def in JOBS {
            match self.tick_job(def).await {
                Ok(Some(status)) => out.push((def.id.to_string(), status)),
                Ok(None) => {}
                Err(e) => tracing::warn!(job = def.id, "scheduler: {e}"),
            }
        }
        out
    }

    async fn tick_job(&self, def: &JobDef) -> Result<Option<String>, String> {
        let s = self.time.settings.current();
        let (t, zone, key) = self.schedule(def, &s);
        let now = ts((self.time.clock)());
        let id = def.id.to_string();
        let row = self
            .store
            .call(move |db| db.job(&id))
            .await
            .map_err(|e| e.to_string())?;
        let mut row = match row {
            Some(r) if r.schedule == key => r,
            other => {
                // New job or a changed time or zone: plan from now on, keep the history.
                let mut r = other.unwrap_or(JobRow {
                    id: def.id.to_string(),
                    schedule: String::new(),
                    next_run_us: 0,
                    last_run_us: None,
                    last_status: None,
                    last_error: None,
                });
                r.schedule = key;
                r.next_run_us = next_after(now, t, &zone).as_microsecond();
                self.put(r).await?;
                return Ok(None);
            }
        };
        let (from, _) = quiet(&s.nudges);
        let status = match decide(ts(row.next_run_us), now, t, &zone, from) {
            Decision::Wait => return Ok(None),
            Decision::Skip(occ) => {
                tracing::info!(job = def.id, missed = %occ, "scheduler: missed run skipped");
                row.last_error = None;
                "skipped_missed"
            }
            Decision::Run(_) if !self.active(def, &s) => {
                row.last_error = None;
                "skipped_off"
            }
            Decision::Run(occ) => match self.run(def, date_of(occ, &zone)).await {
                Ok(()) => {
                    row.last_error = None;
                    "ran"
                }
                Err(e) => {
                    tracing::warn!(job = def.id, "scheduled run failed: {e}");
                    row.last_error = Some(e);
                    "failed"
                }
            },
        };
        row.last_run_us = Some(now.as_microsecond());
        row.last_status = Some(status.to_string());
        row.next_run_us = next_after(now, t, &zone).as_microsecond();
        self.put(row).await?;
        Ok(Some(status.to_string()))
    }

    async fn put(&self, r: JobRow) -> Result<(), String> {
        self.store
            .call(move |db| db.put_job(&r))
            .await
            .map_err(|e| e.to_string())
    }

    async fn run(&self, def: &JobDef, day: Date) -> Result<(), String> {
        match def.id {
            "morning_brief" => self
                .briefs
                .generate(Some(day), "scheduled")
                .await
                .map(|_| ())
                .map_err(|e| e.to_string()),
            other => Err(format!("no implementation for job {other}")),
        }
    }

    /// `GET /v1/scheduler/jobs`.
    pub async fn jobs(&self) -> Result<JobList, String> {
        let s = self.time.settings.current();
        let mut jobs = Vec::new();
        for def in JOBS {
            let (_, zone, key) = self.schedule(def, &s);
            let id = def.id.to_string();
            let row = self
                .store
                .call(move |db| db.job(&id))
                .await
                .map_err(|e| e.to_string())?;
            jobs.push(JobInfo {
                id: def.id.into(),
                module: def.module.into(),
                part: def.part.map(str::to_string),
                active: self.active(def, &s),
                schedule: key.clone(),
                next_run: row
                    .as_ref()
                    .filter(|r| r.schedule == key)
                    .map(|r| wire(r.next_run_us, &zone)),
                last_run: row
                    .as_ref()
                    .and_then(|r| r.last_run_us)
                    .map(|us| wire(us, &zone)),
                last_status: row.as_ref().and_then(|r| r.last_status.clone()),
                last_error: row.and_then(|r| r.last_error),
            });
        }
        Ok(JobList { jobs })
    }

    /// Tick now and then every [`TICK`] (needs a Tokio runtime).
    pub fn spawn(self: &Arc<Self>) {
        let me = self.clone();
        tokio::spawn(async move {
            loop {
                me.tick().await;
                tokio::time::sleep(TICK).await;
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    fn hm(h: i8, m: i8) -> Time {
        Time::constant(h, m, 0, 0)
    }

    fn t(s: &str) -> Timestamp {
        s.parse().unwrap()
    }

    fn moscow() -> TimeZone {
        TimeZone::get("Europe/Moscow").unwrap()
    }

    #[test]
    fn quiet_interval_crosses_midnight() {
        let (f, to) = (hm(21, 0), hm(9, 0));
        assert!(in_quiet(hm(23, 0), f, to));
        assert!(in_quiet(hm(8, 59), f, to));
        assert!(!in_quiet(hm(9, 0), f, to));
        assert!(!in_quiet(hm(20, 59), f, to));
        assert!(in_quiet(hm(13, 0), hm(12, 0), hm(14, 0)));
        assert!(!in_quiet(hm(13, 0), hm(12, 0), hm(12, 0)));
    }

    #[test]
    fn brief_time_defaults_to_end_of_quiet_hours() {
        let mut s = SettingsFile::default();
        assert_eq!(brief_time(&s), hm(9, 0));
        s.modules.productivity.brief_time = Some("08:00".into());
        assert_eq!(
            brief_time(&s),
            hm(9, 0),
            "inside quiet hours: moved to their end"
        );
        s.modules.productivity.brief_time = Some("09:30".into());
        assert_eq!(brief_time(&s), hm(9, 30));
        s.nudges.quiet_hours.to = "07:00".into();
        s.modules.productivity.brief_time = Some("08:00".into());
        assert_eq!(brief_time(&s), hm(8, 0));
    }

    #[test]
    fn next_run_in_the_users_zone() {
        let z = moscow();
        // 2026-12-01 08:00 Moscow = 05:00Z.
        assert_eq!(
            next_after(t("2026-12-01T05:00:00Z"), hm(9, 0), &z),
            t("2026-12-01T06:00:00Z")
        );
        assert_eq!(
            next_after(t("2026-12-01T06:00:00Z"), hm(9, 0), &z),
            t("2026-12-02T06:00:00Z")
        );
    }

    #[test]
    fn dst_gap_runs_after_the_gap() {
        // 2026-03-29 02:00 → 03:00 in Berlin: 02:30 does not exist.
        let z = TimeZone::get("Europe/Berlin").unwrap();
        let next = next_after(t("2026-03-28T22:00:00Z"), hm(2, 30), &z);
        assert_eq!(next, t("2026-03-29T01:30:00Z"), "03:30 CEST");
        // Normal 09:00 the day after the switch is 07:00Z (CEST).
        assert_eq!(
            next_after(t("2026-03-29T12:00:00Z"), hm(9, 0), &z),
            t("2026-03-30T07:00:00Z")
        );
    }

    #[test]
    fn dst_fold_runs_once() {
        // 2026-10-25 03:00 CEST → 02:00 CET in Berlin: 02:30 happens twice.
        let z = TimeZone::get("Europe/Berlin").unwrap();
        let first = next_after(t("2026-10-24T22:00:00Z"), hm(2, 30), &z);
        assert_eq!(first, t("2026-10-25T00:30:00Z"), "the first 02:30 (CEST)");
        let second = next_after(first, hm(2, 30), &z);
        assert_eq!(
            second,
            t("2026-10-26T01:30:00Z"),
            "next day, not the second 02:30"
        );
    }

    #[test]
    fn missed_run_policy() {
        let z = moscow();
        let nine = t("2026-12-01T06:00:00Z");
        let cutoff = hm(21, 0);
        // Not yet.
        assert_eq!(
            decide(nine, t("2026-12-01T05:59:00Z"), hm(9, 0), &z, cutoff),
            Decision::Wait
        );
        // On time and within grace.
        assert_eq!(
            decide(nine, t("2026-12-01T06:03:00Z"), hm(9, 0), &z, cutoff),
            Decision::Run(nine)
        );
        // Woke at 14:00 the same day: late run.
        assert_eq!(
            decide(nine, t("2026-12-01T11:00:00Z"), hm(9, 0), &z, cutoff),
            Decision::Run(nine)
        );
        // Woke at 22:00: inside quiet hours, skipped.
        assert_eq!(
            decide(nine, t("2026-12-01T19:00:00Z"), hm(9, 0), &z, cutoff),
            Decision::Skip(nine)
        );
        // Asleep three days, woke at 10:00 on the 4th: one run, for the 4th.
        assert_eq!(
            decide(nine, t("2026-12-04T07:00:00Z"), hm(9, 0), &z, cutoff),
            Decision::Run(t("2026-12-04T06:00:00Z"))
        );
        // Woke at 08:00 on the 4th: the 3rd is skipped, the 4th is still ahead.
        assert_eq!(
            decide(nine, t("2026-12-04T05:00:00Z"), hm(9, 0), &z, cutoff),
            Decision::Skip(t("2026-12-03T06:00:00Z"))
        );
    }

    #[test]
    fn reminders_respect_quiet_days_hours_and_limit() {
        let n = NudgeSettings::default();
        let at = |s: &str| -> ZonedDateTime { s.parse().unwrap() };
        // Tuesday 12:00.
        let tue = at("2026-12-01T12:00:00+03:00[Europe/Moscow]");
        assert_eq!(admit_reminder(&tue, &n, 0), Admit::Now);
        assert_eq!(admit_reminder(&tue, &n, 3), Admit::ToBrief, "limit 3");
        let night = at("2026-12-01T22:00:00+03:00[Europe/Moscow]");
        assert_eq!(admit_reminder(&night, &n, 0), Admit::ToBrief);
        let sat = at("2026-12-05T12:00:00+03:00[Europe/Moscow]");
        assert_eq!(admit_reminder(&sat, &n, 0), Admit::ToBrief);
        assert!(is_quiet_day(date(2026, 12, 6), &n));
        assert!(!is_quiet_day(date(2026, 12, 7), &n));
    }
}
