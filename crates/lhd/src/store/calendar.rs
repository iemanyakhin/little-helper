//! Calendar accounts and the occurrence cache in `lh.db` (spec: calendar-read, "Calendar
//! cache"; migration 0007; add-calendar-read design §7).

use lh_calendar::{Event, Status, Transparency, When};
use lh_proto::calendar::{CalendarAccount, CalendarInfo};
use rusqlite::{OptionalExtension, params};

use super::{Db, Result};

/// An account row with the CalDAV home found at connect time.
#[derive(Debug, Clone, PartialEq)]
pub struct AccountRow {
    pub account: CalendarAccount,
    pub home_url: Option<String>,
}

/// A calendar row with the source's own id.
#[derive(Debug, Clone, PartialEq)]
pub struct CalendarRow {
    pub info: CalendarInfo,
    pub source_id: String,
}

/// A fetched window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Window {
    pub start_us: i64,
    pub end_us: i64,
    pub synced_us: i64,
}

const ACCOUNT_COLS: &str =
    "id, kind, name, url, username, home_url, created_at, last_sync, last_error";

fn account(r: &rusqlite::Row<'_>) -> rusqlite::Result<AccountRow> {
    Ok(AccountRow {
        account: CalendarAccount {
            id: r.get(0)?,
            kind: r.get(1)?,
            name: r.get(2)?,
            url: r.get(3)?,
            username: r.get(4)?,
            created_at: r.get(6)?,
            last_sync: r.get(7)?,
            last_error: r.get(8)?,
        },
        home_url: r.get(5)?,
    })
}

fn date(s: Option<String>) -> Option<jiff::civil::Date> {
    s.and_then(|s| s.parse().ok())
}

fn event(r: &rusqlite::Row<'_>) -> rusqlite::Result<Event> {
    let all_day: bool = r.get(5)?;
    let (s_us, e_us): (i64, i64) = (r.get(6)?, r.get(7)?);
    let ts = |us: i64| jiff::Timestamp::from_microsecond(us).unwrap_or(jiff::Timestamp::UNIX_EPOCH);
    let when = match (all_day, date(r.get(8)?), date(r.get(9)?)) {
        (true, Some(start), Some(end)) => When::AllDay { start, end },
        _ => When::Timed {
            start: ts(s_us),
            end: ts(e_us),
        },
    };
    let status: String = r.get(11)?;
    let transp: Option<String> = r.get(12)?;
    Ok(Event {
        calendar: r.get(0)?,
        uid: r.get(1)?,
        instance: r.get(2)?,
        title: r.get(3)?,
        location: r.get(4)?,
        when,
        tz: r.get(10)?,
        status: Status::parse(&status),
        transparency: transp.as_deref().and_then(Transparency::parse),
        recurring: r.get(13)?,
        attendees: attendees_from(r.get::<_, Option<String>>(14)?.as_deref()),
    })
}

/// Attendees as stored: JSON `[{"name", "email"}]` (change add-people-v0).
fn attendees_json(v: &[lh_calendar::Attendee]) -> Option<String> {
    if v.is_empty() {
        return None;
    }
    let arr: Vec<serde_json::Value> = v
        .iter()
        .map(|a| serde_json::json!({"name": a.name, "email": a.email}))
        .collect();
    Some(serde_json::Value::Array(arr).to_string())
}

fn attendees_from(s: Option<&str>) -> Vec<lh_calendar::Attendee> {
    let Some(v) = s.and_then(|s| serde_json::from_str::<Vec<serde_json::Value>>(s).ok()) else {
        return Vec::new();
    };
    let field = |x: &serde_json::Value, k: &str| {
        x.get(k)
            .and_then(|v| v.as_str())
            .map(str::to_string)
            .filter(|s| !s.is_empty())
    };
    v.iter()
        .map(|x| lh_calendar::Attendee {
            name: field(x, "name"),
            email: field(x, "email"),
        })
        .collect()
}

/// Overlap of `[start_us, end_us)` with the rows' bounds (zero-length rows count when they start
/// inside).
const OVERLAP: &str = "start_us < ?3 AND (end_us > ?2 OR (end_us = start_us AND start_us >= ?2))";

impl Db {
    pub fn insert_calendar_account(&self, a: &AccountRow) -> Result<()> {
        let x = &a.account;
        self.w().execute(
            &format!("INSERT INTO calendar_accounts ({ACCOUNT_COLS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)"),
            params![
                x.id,
                x.kind,
                x.name,
                x.url,
                x.username,
                a.home_url,
                x.created_at,
                x.last_sync,
                x.last_error
            ],
        )?;
        Ok(())
    }

    pub fn calendar_accounts(&self) -> Result<Vec<AccountRow>> {
        let c = self.r();
        let mut st = c.prepare(&format!(
            "SELECT {ACCOUNT_COLS} FROM calendar_accounts ORDER BY created_at, id"
        ))?;
        let v = st
            .query_map([], account)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(v)
    }

    pub fn calendar_account(&self, id: &str) -> Result<Option<AccountRow>> {
        Ok(self
            .r()
            .query_row(
                &format!("SELECT {ACCOUNT_COLS} FROM calendar_accounts WHERE id = ?1"),
                [id],
                account,
            )
            .optional()?)
    }

    /// Record a sync attempt: `last_sync` when it worked, `last_error` (or clear it).
    pub fn set_calendar_sync(
        &self,
        id: &str,
        last_sync: Option<&str>,
        last_error: Option<&str>,
    ) -> Result<()> {
        self.w().execute(
            "UPDATE calendar_accounts SET last_sync = COALESCE(?2, last_sync), last_error = ?3 WHERE id = ?1",
            params![id, last_sync, last_error],
        )?;
        Ok(())
    }

    /// Delete an account and everything cached for it; returns whether it existed.
    pub fn delete_calendar_account(&self, id: &str) -> Result<bool> {
        let mut c = self.w();
        let tx = c.transaction()?;
        for t in ["calendar_events", "calendar_windows", "calendar_calendars"] {
            tx.execute(&format!("DELETE FROM {t} WHERE account_id = ?1"), [id])?;
        }
        let n = tx.execute("DELETE FROM calendar_accounts WHERE id = ?1", [id])?;
        tx.commit()?;
        Ok(n > 0)
    }

    /// Replace the calendars of an account.
    pub fn replace_calendars(&self, account_id: &str, cals: &[CalendarRow]) -> Result<()> {
        let mut c = self.w();
        let tx = c.transaction()?;
        tx.execute(
            "DELETE FROM calendar_calendars WHERE account_id = ?1",
            [account_id],
        )?;
        for r in cals {
            tx.execute(
                "INSERT INTO calendar_calendars (id, account_id, source_id, name, color) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![r.info.id, account_id, r.source_id, r.info.name, r.info.color],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Calendars of one account, or of all accounts.
    pub fn calendars(&self, account_id: Option<&str>) -> Result<Vec<CalendarRow>> {
        let c = self.r();
        let mut st = c.prepare(
            "SELECT id, account_id, name, color, source_id FROM calendar_calendars \
             WHERE ?1 IS NULL OR account_id = ?1 ORDER BY account_id, name, id",
        )?;
        let v = st
            .query_map([account_id], |r| {
                Ok(CalendarRow {
                    info: CalendarInfo {
                        id: r.get(0)?,
                        account_id: r.get(1)?,
                        name: r.get(2)?,
                        color: r.get(3)?,
                    },
                    source_id: r.get(4)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(v)
    }

    /// Store a fetch of `[start_us, end_us)`: drop the account's cached occurrences overlapping
    /// it, insert `events` (with `bounds` = UTC microseconds per event), record the window and
    /// drop windows it contains. One transaction.
    pub fn store_calendar_window(
        &self,
        account_id: &str,
        start_us: i64,
        end_us: i64,
        synced_us: i64,
        events: &[(Event, i64, i64)],
    ) -> Result<()> {
        self.store_window(account_id, None, start_us, end_us, synced_us, events)
    }

    /// [`Db::store_calendar_window`] for a fetch of some calendars only (the others were
    /// checked unchanged): only their occurrences are replaced; the window is recorded for the
    /// whole account.
    pub fn store_calendar_window_of(
        &self,
        account_id: &str,
        calendars: &[String],
        start_us: i64,
        end_us: i64,
        synced_us: i64,
        events: &[(Event, i64, i64)],
    ) -> Result<()> {
        self.store_window(
            account_id,
            Some(calendars),
            start_us,
            end_us,
            synced_us,
            events,
        )
    }

    fn store_window(
        &self,
        account_id: &str,
        only: Option<&[String]>,
        start_us: i64,
        end_us: i64,
        synced_us: i64,
        events: &[(Event, i64, i64)],
    ) -> Result<()> {
        let mut c = self.w();
        let tx = c.transaction()?;
        match only {
            None => {
                tx.execute(
                    &format!("DELETE FROM calendar_events WHERE account_id = ?1 AND {OVERLAP}"),
                    params![account_id, start_us, end_us],
                )?;
            }
            Some(cals) => {
                for cal in cals {
                    tx.execute(
                        &format!(
                            "DELETE FROM calendar_events WHERE account_id = ?1 AND {OVERLAP} AND calendar_id = ?4"
                        ),
                        params![account_id, start_us, end_us, cal],
                    )?;
                }
            }
        }
        {
            let mut ins = tx.prepare(
                "INSERT INTO calendar_events (account_id, calendar_id, uid, instance, title, location, all_day, \
                 start_us, end_us, start_date, end_date, tz, status, transparency, recurring, attendees) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)",
            )?;
            for (e, s, en) in events {
                let (all_day, sd, ed) = match e.when {
                    When::AllDay { start, end } => {
                        (true, Some(start.to_string()), Some(end.to_string()))
                    }
                    When::Timed { .. } => (false, None, None),
                };
                ins.execute(params![
                    account_id,
                    e.calendar,
                    e.uid,
                    e.instance,
                    e.title,
                    e.location,
                    all_day,
                    s,
                    en,
                    sd,
                    ed,
                    e.tz,
                    e.status.as_str(),
                    e.transparency.map(|t| t.as_str()),
                    e.recurring,
                    attendees_json(&e.attendees)
                ])?;
            }
        }
        tx.execute(
            "DELETE FROM calendar_windows WHERE account_id = ?1 AND start_us >= ?2 AND end_us <= ?3",
            params![account_id, start_us, end_us],
        )?;
        tx.execute(
            "INSERT INTO calendar_windows (account_id, start_us, end_us, synced_us) VALUES (?1, ?2, ?3, ?4)",
            params![account_id, start_us, end_us, synced_us],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Cached occurrences of an account whose stored bounds overlap `[start_us, end_us)`.
    pub fn cached_events(
        &self,
        account_id: &str,
        start_us: i64,
        end_us: i64,
    ) -> Result<Vec<Event>> {
        let c = self.r();
        let mut st = c.prepare(&format!(
            "SELECT calendar_id, uid, instance, title, location, all_day, start_us, end_us, start_date, end_date, \
             tz, status, transparency, recurring, attendees FROM calendar_events WHERE account_id = ?1 AND {OVERLAP} \
             ORDER BY start_us"
        ))?;
        let v = st
            .query_map(params![account_id, start_us, end_us], event)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(v)
    }

    /// Mark every cached window of an account synced at `synced_us` (a change check found
    /// nothing changed).
    pub fn touch_calendar_windows(&self, account_id: &str, synced_us: i64) -> Result<()> {
        self.w().execute(
            "UPDATE calendar_windows SET synced_us = ?2 WHERE account_id = ?1",
            params![account_id, synced_us],
        )?;
        Ok(())
    }

    /// Forget an account's cached windows (its occurrences stay as the stale fallback), so
    /// the next read fetches.
    pub fn drop_calendar_windows(&self, account_id: &str) -> Result<()> {
        self.w().execute(
            "DELETE FROM calendar_windows WHERE account_id = ?1",
            [account_id],
        )?;
        Ok(())
    }

    pub fn calendar_windows(&self, account_id: &str) -> Result<Vec<Window>> {
        let c = self.r();
        let mut st = c.prepare(
            "SELECT start_us, end_us, synced_us FROM calendar_windows WHERE account_id = ?1",
        )?;
        let v = st
            .query_map([account_id], |r| {
                Ok(Window {
                    start_us: r.get(0)?,
                    end_us: r.get(1)?,
                    synced_us: r.get(2)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn db() -> (tempfile::TempDir, Db) {
        let d = tempfile::tempdir().unwrap();
        let db = Db::open(&d.path().join("lh.db"), Arc::new(|| 1_000_000)).unwrap();
        (d, db)
    }

    fn acc(id: &str) -> AccountRow {
        AccountRow {
            account: CalendarAccount {
                id: id.into(),
                kind: "caldav".into(),
                name: "Work".into(),
                url: Some("https://dav.example.com/".into()),
                username: Some("me".into()),
                created_at: "2026-12-01T00:00:00.000000Z".into(),
                last_sync: None,
                last_error: None,
            },
            home_url: Some("https://dav.example.com/home/".into()),
        }
    }

    fn ev(title: &str, s: i64, e: i64) -> (Event, i64, i64) {
        let ts = |us| jiff::Timestamp::from_microsecond(us).unwrap();
        (
            Event {
                calendar: "cal_1".into(),
                uid: title.into(),
                instance: s.to_string(),
                title: title.into(),
                location: None,
                when: When::Timed {
                    start: ts(s),
                    end: ts(e),
                },
                tz: None,
                status: Status::Confirmed,
                transparency: None,
                recurring: false,
                attendees: Vec::new(),
            },
            s,
            e,
        )
    }

    #[test]
    fn calendar_rows_round_trip() {
        let (_d, db) = db();
        db.insert_calendar_account(&acc("a1")).unwrap();
        db.replace_calendars(
            "a1",
            &[CalendarRow {
                info: CalendarInfo {
                    id: "cal_1".into(),
                    account_id: "a1".into(),
                    name: "Work".into(),
                    color: None,
                },
                source_id: "https://dav.example.com/home/work/".into(),
            }],
        )
        .unwrap();
        db.store_calendar_window("a1", 0, 100, 5, &[ev("x", 10, 20), ev("y", 50, 60)])
            .unwrap();
        // a second fetch of [0, 40) replaces x only
        db.store_calendar_window("a1", 0, 40, 6, &[ev("x2", 15, 25)])
            .unwrap();
        let titles: Vec<String> = db
            .cached_events("a1", 0, 100)
            .unwrap()
            .into_iter()
            .map(|e| e.title)
            .collect();
        assert_eq!(titles, ["x2", "y"]);
        assert_eq!(db.calendar_windows("a1").unwrap().len(), 2);
        assert_eq!(db.calendar_accounts().unwrap()[0], acc("a1"));
        assert!(db.delete_calendar_account("a1").unwrap());
        assert!(db.cached_events("a1", 0, 100).unwrap().is_empty());
        assert!(db.calendars(None).unwrap().is_empty());
        assert!(!db.delete_calendar_account("a1").unwrap());
    }
}
