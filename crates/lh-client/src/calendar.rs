//! Calendar calls (spec: calendar-read, "Calendar API").

use lh_proto::calendar::{
    CalendarAccountDeleted, CalendarAccountList, CalendarEvents, CalendarList, CalendarSynced,
    ConnectedAccount, FreeBusy, NewCalendarAccount,
};

use crate::{Daemon, Error};

/// Percent-encode a query value (dates and RFC 3339 times: `+` must not become a space).
fn enc(v: &str) -> String {
    v.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b':' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// `from`/`to` query string.
fn range_query(from: Option<&str>, to: Option<&str>) -> String {
    let mut q = Vec::new();
    if let Some(f) = from {
        q.push(format!("from={}", enc(f)));
    }
    if let Some(t) = to {
        q.push(format!("to={}", enc(t)));
    }
    q.join("&")
}

impl Daemon {
    /// `GET /v1/calendar/accounts`.
    pub async fn calendar_accounts(&self) -> Result<CalendarAccountList, Error> {
        self.get("/v1/calendar/accounts").await
    }

    /// `POST /v1/calendar/accounts`. EventKit may wait for the user to answer the macOS dialog,
    /// so there is no short timeout here.
    pub async fn calendar_connect(
        &self,
        req: &NewCalendarAccount,
    ) -> Result<ConnectedAccount, Error> {
        self.post_with_timeout(
            "/v1/calendar/accounts",
            req,
            std::time::Duration::from_secs(330),
        )
        .await
    }

    /// `DELETE /v1/calendar/accounts/{id}`.
    pub async fn calendar_disconnect(&self, id: &str) -> Result<CalendarAccountDeleted, Error> {
        let r = self
            .req(
                &self.http,
                reqwest::Method::DELETE,
                &format!("/v1/calendar/accounts/{id}"),
            )
            .send()
            .await?;
        Ok(Self::check(r).await?.json().await?)
    }

    /// `GET /v1/calendar/calendars`.
    pub async fn calendars(&self, refresh: bool) -> Result<CalendarList, Error> {
        self.get(if refresh {
            "/v1/calendar/calendars?refresh=true"
        } else {
            "/v1/calendar/calendars"
        })
        .await
    }

    /// `GET /v1/calendar/events`.
    pub async fn calendar_events(
        &self,
        from: Option<&str>,
        to: Option<&str>,
    ) -> Result<CalendarEvents, Error> {
        self.get(&format!("/v1/calendar/events?{}", range_query(from, to)))
            .await
    }

    /// `GET /v1/calendar/events` for `days` days from `from` (default today).
    pub async fn calendar_events_days(
        &self,
        from: Option<&str>,
        days: u32,
    ) -> Result<CalendarEvents, Error> {
        let mut q = range_query(from, None);
        if !q.is_empty() {
            q.push('&');
        }
        q.push_str(&format!("days={days}"));
        self.get(&format!("/v1/calendar/events?{q}")).await
    }

    /// `GET /v1/calendar/freebusy`.
    pub async fn calendar_freebusy(
        &self,
        from: Option<&str>,
        to: Option<&str>,
    ) -> Result<FreeBusy, Error> {
        self.get(&format!("/v1/calendar/freebusy?{}", range_query(from, to)))
            .await
    }

    /// `GET /v1/calendar/access` (change fix-calendar-access).
    pub async fn calendar_access(&self) -> Result<lh_proto::calendar::CalendarAccess, Error> {
        self.get("/v1/calendar/access").await
    }

    /// `POST /v1/calendar/sync`.
    pub async fn calendar_sync(&self) -> Result<CalendarSynced, Error> {
        self.post("/v1/calendar/sync", &serde_json::json!({})).await
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn query_escapes_offsets() {
        assert_eq!(
            super::range_query(Some("2026-12-02T10:00:00+03:00"), Some("2026-12-03")),
            "from=2026-12-02T10:00:00%2B03:00&to=2026-12-03"
        );
    }
}
