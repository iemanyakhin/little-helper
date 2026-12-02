//! Scripted sources for tests (no network, no EventKit).

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use futures::future::BoxFuture;
use jiff::tz::TimeZone;

use crate::caldav::{CalDavFactory, Credentials, Discovered};
use crate::{CalendarInfo, CalendarSource, ChangeCheck, ChangeToken, Event, Range, SourceError};

/// A source with fixed calendars and events; it can be switched to fail.
#[derive(Default)]
pub struct FakeSource {
    pub calendars: Mutex<Vec<CalendarInfo>>,
    pub events: Mutex<Vec<Event>>,
    fail: AtomicBool,
    queries: AtomicUsize,
    /// Gives a ctag (the version) per calendar when set.
    versioned: AtomicBool,
    version: AtomicUsize,
    checks: AtomicUsize,
}

impl FakeSource {
    pub fn new(calendars: Vec<CalendarInfo>, events: Vec<Event>) -> FakeSource {
        FakeSource {
            calendars: Mutex::new(calendars),
            events: Mutex::new(events),
            ..FakeSource::default()
        }
    }

    /// Make every call fail with `unavailable` (offline server).
    pub fn set_failing(&self, fail: bool) {
        self.fail.store(fail, Ordering::SeqCst);
    }

    /// Number of event queries made.
    pub fn queries(&self) -> usize {
        self.queries.load(Ordering::SeqCst)
    }

    /// Answer change checks with a ctag (the version) instead of "always changed".
    pub fn set_versioned(&self, on: bool) {
        self.versioned.store(on, Ordering::SeqCst);
    }

    /// Change the ctag of every calendar (an edit on the server).
    pub fn bump(&self) {
        self.version.fetch_add(1, Ordering::SeqCst);
    }

    /// Number of change checks made.
    pub fn checks(&self) -> usize {
        self.checks.load(Ordering::SeqCst)
    }

    fn check(&self) -> Result<(), SourceError> {
        if self.fail.load(Ordering::SeqCst) {
            Err(SourceError::Unavailable("server unreachable (fake)".into()))
        } else {
            Ok(())
        }
    }
}

impl CalendarSource for FakeSource {
    fn kind(&self) -> &'static str {
        "caldav"
    }

    fn calendars(&self) -> BoxFuture<'_, Result<Vec<CalendarInfo>, SourceError>> {
        Box::pin(async move {
            self.check()?;
            Ok(self.calendars.lock().expect("fake").clone())
        })
    }

    fn events<'a>(
        &'a self,
        calendars: &'a [String],
        range: Range,
        zone: &'a TimeZone,
    ) -> BoxFuture<'a, Result<Vec<Event>, SourceError>> {
        Box::pin(async move {
            self.check()?;
            self.queries.fetch_add(1, Ordering::SeqCst);
            Ok(self
                .events
                .lock()
                .expect("fake")
                .iter()
                .filter(|e| calendars.is_empty() || calendars.contains(&e.calendar))
                .filter(|e| e.when.overlaps(&range, zone))
                .cloned()
                .collect())
        })
    }

    fn check_changes<'a>(
        &'a self,
        calendars: &'a [(String, Option<ChangeToken>)],
    ) -> BoxFuture<'a, Result<Vec<ChangeCheck>, SourceError>> {
        Box::pin(async move {
            self.check()?;
            self.checks.fetch_add(1, Ordering::SeqCst);
            let versioned = self.versioned.load(Ordering::SeqCst);
            let v = ChangeToken::Ctag(self.version.load(Ordering::SeqCst).to_string());
            Ok(calendars
                .iter()
                .map(|(id, known)| ChangeCheck {
                    source_id: id.clone(),
                    changed: !versioned || known.as_ref() != Some(&v),
                    token: versioned.then(|| v.clone()),
                })
                .collect())
        })
    }
}

/// A CalDAV factory that hands out one [`FakeSource`] when the password matches.
pub struct FakeCalDav {
    pub source: Arc<FakeSource>,
    pub password: String,
    /// Discoveries attempted.
    pub discoveries: AtomicUsize,
}

impl FakeCalDav {
    pub fn new(source: Arc<FakeSource>, password: &str) -> FakeCalDav {
        FakeCalDav {
            source,
            password: password.into(),
            discoveries: AtomicUsize::new(0),
        }
    }

    fn auth(&self, creds: &Credentials) -> Result<(), SourceError> {
        if creds.password == self.password {
            Ok(())
        } else {
            Err(SourceError::Auth("fake server answered 401".into()))
        }
    }
}

impl CalDavFactory for FakeCalDav {
    fn discover<'a>(
        &'a self,
        url: &'a str,
        creds: Credentials,
    ) -> BoxFuture<'a, Result<Discovered, SourceError>> {
        Box::pin(async move {
            crate::caldav::check_url(url)?;
            self.discoveries.fetch_add(1, Ordering::SeqCst);
            self.auth(&creds)?;
            Ok(Discovered {
                home: Some(format!("{}/home/", url.trim_end_matches('/'))),
                calendars: self.source.calendars().await?,
            })
        })
    }

    fn open(
        &self,
        _url: &str,
        _home: Option<&str>,
        creds: Credentials,
    ) -> Result<Arc<dyn CalendarSource>, SourceError> {
        self.auth(&creds)?;
        Ok(self.source.clone())
    }
}
