//! CalDAV client (spec: calendar-read, "CalDAV access"; design §5): discovery, calendar list,
//! `calendar-query` REPORT with a time range, Basic auth, https only (loopback excepted).
//! Objects are expanded locally by [`crate::ical`].

use std::time::Duration;

use futures::future::BoxFuture;
use jiff::tz::TimeZone;
use quick_xml::events::Event as Xml;
use reqwest::{Method, StatusCode};
use url::Url;

use crate::{CalendarInfo, CalendarSource, Event, Range, SourceError};

const PROPFIND: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<d:propfind xmlns:d="DAV:" xmlns:c="urn:ietf:params:xml:ns:caldav" xmlns:a="http://apple.com/ns/ical/">
  <d:prop>
    <d:current-user-principal/>
    <d:resourcetype/>
    <d:displayname/>
    <c:calendar-home-set/>
    <c:supported-calendar-component-set/>
    <a:calendar-color/>
  </d:prop>
</d:propfind>"#;

/// Most redirects followed for one request.
const MAX_REDIRECTS: usize = 5;

/// User name and password (an app password for iCloud, Fastmail, Nextcloud).
#[derive(Clone)]
pub struct Credentials {
    pub username: String,
    pub password: String,
}

impl std::fmt::Debug for Credentials {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Credentials")
            .field("username", &self.username)
            .field("password", &"<redacted>")
            .finish()
    }
}

/// Accept `https` URLs, and `http` only for loopback hosts.
pub fn check_url(s: &str) -> Result<Url, SourceError> {
    let u = Url::parse(s.trim())
        .map_err(|e| SourceError::Invalid(format!("invalid CalDAV URL `{s}`: {e}")))?;
    match u.scheme() {
        "https" => Ok(u),
        "http" if is_loopback(&u) => Ok(u),
        "http" => Err(SourceError::Invalid(format!(
            "refusing plain http for `{s}`: the password would travel unencrypted; use https"
        ))),
        other => Err(SourceError::Invalid(format!(
            "unsupported URL scheme `{other}`; use https"
        ))),
    }
}

fn is_loopback(u: &Url) -> bool {
    match u.host() {
        Some(url::Host::Domain(d)) => d == "localhost",
        Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
        Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
        None => false,
    }
}

/// Whether credentials may follow a redirect or an href from `from` to `to`: same host, or the
/// same parent domain over https (iCloud answers with `pNN-caldav.icloud.com`).
fn same_site(from: &Url, to: &Url) -> bool {
    if from.host_str() == to.host_str() {
        return from.scheme() == to.scheme() || to.scheme() == "https";
    }
    if to.scheme() != "https" {
        return false;
    }
    let parent = |u: &Url| -> Option<String> {
        let h = u.host_str()?;
        let parts: Vec<&str> = h.rsplitn(3, '.').collect();
        (parts.len() >= 2).then(|| format!("{}.{}", parts[1], parts[0]))
    };
    matches!((parent(from), parent(to)), (Some(a), Some(b)) if a == b)
}

/// A reqwest client without automatic redirects (they would turn PROPFIND into GET).
pub fn http_client() -> reqwest::Client {
    let _ = rustls::crypto::ring::default_provider().install_default();
    reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(30))
        .user_agent(concat!("LittleHelper/", env!("CARGO_PKG_VERSION")))
        .build()
        .expect("http client")
}

/// One `<response>` of a multistatus answer, with the properties of its 2xx propstats.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Resp {
    pub href: String,
    pub is_calendar: bool,
    pub is_collection: bool,
    pub displayname: Option<String>,
    pub color: Option<String>,
    pub components: Vec<String>,
    pub principal: Option<String>,
    pub home: Option<String>,
    pub calendar_data: Option<String>,
}

/// Parse a WebDAV multistatus body by local element names (prefixes differ between servers).
pub fn parse_multistatus(xml: &str) -> Result<Vec<Resp>, String> {
    let mut r = quick_xml::Reader::from_str(xml);
    let mut out = Vec::new();
    let mut path: Vec<String> = Vec::new();
    let mut cur: Option<Resp> = None;
    let mut stat: Resp = Resp::default();
    let mut stat_ok = true;
    let mut raw = String::new();
    let mut text = String::new();
    let flush = |raw: &mut String, text: &mut String| {
        if !raw.is_empty() {
            match quick_xml::escape::unescape(raw) {
                Ok(t) => text.push_str(&t),
                Err(_) => text.push_str(raw),
            }
            raw.clear();
        }
    };
    loop {
        let ev = r.read_event().map_err(|e| format!("bad XML: {e}"))?;
        match ev {
            Xml::Start(e) => {
                let name = e.local_name().as_ref().to_lowercase();
                match name.as_str() {
                    "response" => cur = Some(Resp::default()),
                    "propstat" => {
                        stat = Resp::default();
                        stat_ok = true;
                    }
                    _ => {}
                }
                raw.clear();
                text.clear();
                path.push(name);
            }
            Xml::Empty(e) => {
                let name = e.local_name().as_ref().to_lowercase();
                let parent = path.last().map(String::as_str).unwrap_or("");
                match (parent, name.as_str()) {
                    ("resourcetype", "calendar") => stat.is_calendar = true,
                    ("resourcetype", "collection") => stat.is_collection = true,
                    ("supported-calendar-component-set", "comp") => {
                        for a in e.attributes().flatten() {
                            if a.key.local_name().as_ref() == "name" {
                                let v = a
                                    .normalized_value(quick_xml::XmlVersion::Implicit1_0)
                                    .map_err(|e| e.to_string())?;
                                stat.components.push(v.to_uppercase());
                            }
                        }
                    }
                    _ => {}
                }
            }
            Xml::Text(t) => raw.push_str(&t.into_inner()),
            Xml::GeneralRef(g) => {
                raw.push('&');
                raw.push_str(&g.into_inner());
                raw.push(';');
            }
            Xml::CData(c) => {
                flush(&mut raw, &mut text);
                text.push_str(&c.into_inner());
            }
            Xml::End(_) => {
                flush(&mut raw, &mut text);
                let name = path.pop().unwrap_or_default();
                let parent = path.last().map(String::as_str).unwrap_or("");
                let value = std::mem::take(&mut text);
                match (parent, name.as_str()) {
                    ("response", "href") => {
                        if let Some(c) = cur.as_mut() {
                            c.href = value.trim().to_string();
                        }
                    }
                    ("current-user-principal", "href") => {
                        stat.principal = Some(value.trim().to_string())
                    }
                    ("calendar-home-set", "href") => {
                        if stat.home.is_none() {
                            stat.home = Some(value.trim().to_string())
                        }
                    }
                    ("resourcetype", "calendar") => stat.is_calendar = true,
                    ("resourcetype", "collection") => stat.is_collection = true,
                    ("prop", "displayname") => {
                        stat.displayname = Some(value.trim().to_string()).filter(|s| !s.is_empty())
                    }
                    ("prop", "calendar-color") => {
                        stat.color = Some(value.trim().to_string()).filter(|s| !s.is_empty())
                    }
                    ("prop", "calendar-data") => stat.calendar_data = Some(value),
                    ("propstat", "status") => {
                        stat_ok = value
                            .split_whitespace()
                            .nth(1)
                            .is_some_and(|c| c.starts_with('2'))
                    }
                    (_, "propstat") => {
                        if let Some(c) = cur.as_mut()
                            && stat_ok
                        {
                            let s = std::mem::take(&mut stat);
                            c.is_calendar |= s.is_calendar;
                            c.is_collection |= s.is_collection;
                            c.displayname = c.displayname.take().or(s.displayname);
                            c.color = c.color.take().or(s.color);
                            c.components.extend(s.components);
                            c.principal = c.principal.take().or(s.principal);
                            c.home = c.home.take().or(s.home);
                            c.calendar_data = c.calendar_data.take().or(s.calendar_data);
                        }
                    }
                    (_, "response") => {
                        if let Some(c) = cur.take() {
                            out.push(c);
                        }
                    }
                    _ => {}
                }
            }
            Xml::Eof => break,
            _ => {}
        }
    }
    Ok(out)
}

fn report_body(range: &Range) -> String {
    let fmt = |t: jiff::Timestamp| t.strftime("%Y%m%dT%H%M%SZ").to_string();
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<c:calendar-query xmlns:d="DAV:" xmlns:c="urn:ietf:params:xml:ns:caldav">
  <d:prop><d:getetag/><c:calendar-data/></d:prop>
  <c:filter>
    <c:comp-filter name="VCALENDAR">
      <c:comp-filter name="VEVENT">
        <c:time-range start="{}" end="{}"/>
      </c:comp-filter>
    </c:comp-filter>
  </c:filter>
</c:calendar-query>"#,
        fmt(range.start),
        fmt(range.end)
    )
}

/// What discovery found: the calendar home (if any) and the event calendars.
#[derive(Debug, Clone, PartialEq)]
pub struct Discovered {
    pub home: Option<String>,
    pub calendars: Vec<CalendarInfo>,
}

/// A CalDAV account.
pub struct CalDav {
    http: reqwest::Client,
    url: Url,
    home: Option<Url>,
    creds: Credentials,
}

enum Found {
    Home(Url),
    Single(CalendarInfo),
}

fn calendar_info(r: &Resp, url: &Url) -> CalendarInfo {
    let name = r.displayname.clone().unwrap_or_else(|| {
        url.path_segments()
            .and_then(|mut s| s.rfind(|x| !x.is_empty()))
            .unwrap_or("Calendar")
            .to_string()
    });
    CalendarInfo {
        source_id: url.to_string(),
        name,
        color: r.color.clone(),
    }
}

fn holds_events(r: &Resp) -> bool {
    r.is_calendar && (r.components.is_empty() || r.components.iter().any(|c| c == "VEVENT"))
}

impl CalDav {
    /// `url` is what the user gave; `home` the calendar home found at connect time.
    pub fn new(url: &str, home: Option<&str>, creds: Credentials) -> Result<CalDav, SourceError> {
        let url = check_url(url)?;
        let home = match home {
            Some(h) => Some(check_url(h)?),
            None => None,
        };
        Ok(CalDav {
            http: http_client(),
            url,
            home,
            creds,
        })
    }

    /// Send a WebDAV request, following redirects with the same method. Returns the status,
    /// body and the final URL (hrefs resolve against it).
    async fn request(
        &self,
        method: &str,
        url: &Url,
        depth: &str,
        body: String,
    ) -> Result<(StatusCode, String, Url), SourceError> {
        let method = Method::from_bytes(method.as_bytes()).expect("method");
        let mut url = url.clone();
        for _ in 0..=MAX_REDIRECTS {
            let mut req = self
                .http
                .request(method.clone(), url.clone())
                .header("Depth", depth)
                .header("Content-Type", "application/xml; charset=utf-8")
                .body(body.clone());
            if same_site(&self.url, &url) {
                req = req.basic_auth(&self.creds.username, Some(&self.creds.password));
            }
            let resp = req.send().await.map_err(|e| {
                SourceError::Unavailable(format!("cannot reach {}: {e}", host(&url)))
            })?;
            let status = resp.status();
            if status.is_redirection()
                && let Some(loc) = resp.headers().get(reqwest::header::LOCATION)
            {
                let loc = loc.to_str().unwrap_or_default();
                url = url
                    .join(loc)
                    .map_err(|e| SourceError::Unavailable(format!("bad redirect `{loc}`: {e}")))?;
                check_url(url.as_str())?;
                continue;
            }
            if status == StatusCode::UNAUTHORIZED || status == StatusCode::FORBIDDEN {
                return Err(SourceError::Auth(format!(
                    "{} answered {status}",
                    host(&url)
                )));
            }
            let text = resp
                .text()
                .await
                .map_err(|e| SourceError::Unavailable(format!("{}: {e}", host(&url))))?;
            return Ok((status, text, url));
        }
        Err(SourceError::Unavailable(format!(
            "too many redirects from {}",
            host(&url)
        )))
    }

    async fn propfind(
        &self,
        url: &Url,
        depth: &str,
    ) -> Result<Option<(Vec<Resp>, Url)>, SourceError> {
        let (status, body, at) = self
            .request("PROPFIND", url, depth, PROPFIND.into())
            .await?;
        if status != StatusCode::MULTI_STATUS {
            return Ok(None);
        }
        let v = parse_multistatus(&body)
            .map_err(|e| SourceError::Unavailable(format!("{}: {e}", host(&at))))?;
        Ok(Some((v, at)))
    }

    fn resolve(&self, base: &Url, href: &str) -> Result<Url, SourceError> {
        let u = base
            .join(href)
            .map_err(|e| SourceError::Unavailable(format!("bad href `{href}`: {e}")))?;
        check_url(u.as_str())
    }

    /// Where `url` leads: a calendar itself or a calendar home (through the principal).
    async fn probe(&self, url: &Url) -> Result<Option<Found>, SourceError> {
        let Some((resps, at)) = self.propfind(url, "0").await? else {
            return Ok(None);
        };
        let Some(r) = resps.into_iter().next() else {
            return Ok(None);
        };
        if r.is_calendar {
            return Ok(Some(Found::Single(calendar_info(&r, &at))));
        }
        if let Some(h) = &r.home {
            return Ok(Some(Found::Home(self.resolve(&at, h)?)));
        }
        if let Some(p) = &r.principal {
            let p = self.resolve(&at, p)?;
            if let Some((resps, pat)) = self.propfind(&p, "0").await?
                && let Some(h) = resps.into_iter().find_map(|r| r.home)
            {
                return Ok(Some(Found::Home(self.resolve(&pat, &h)?)));
            }
        }
        Ok(None)
    }

    /// Find the calendar home and the event calendars from the account URL (design §5).
    pub async fn discover(&self) -> Result<Discovered, SourceError> {
        let mut found = self.probe(&self.url).await?;
        if found.is_none() && self.url.path() != "/.well-known/caldav" {
            let wk = self.url.join("/.well-known/caldav").expect("well-known");
            found = self.probe(&wk).await?;
        }
        match found {
            Some(Found::Single(c)) => Ok(Discovered {
                home: None,
                calendars: vec![c],
            }),
            Some(Found::Home(h)) => Ok(Discovered {
                calendars: self.list(&h).await?,
                home: Some(h.to_string()),
            }),
            None => Err(SourceError::Unavailable(format!(
                "no CalDAV calendars found at {}",
                self.url
            ))),
        }
    }

    /// Event calendars in a calendar home.
    async fn list(&self, home: &Url) -> Result<Vec<CalendarInfo>, SourceError> {
        let Some((resps, at)) = self.propfind(home, "1").await? else {
            return Err(SourceError::Unavailable(format!(
                "{} did not list the calendar home",
                host(home)
            )));
        };
        let mut out = Vec::new();
        for r in resps.iter().filter(|r| holds_events(r)) {
            let u = self.resolve(&at, &r.href)?;
            out.push(calendar_info(r, &u));
        }
        Ok(out)
    }

    /// Calendar objects of one calendar with occurrences in `range`.
    pub async fn query(&self, calendar: &str, range: &Range) -> Result<Vec<String>, SourceError> {
        let url = check_url(calendar)?;
        let (status, body, at) = self
            .request("REPORT", &url, "1", report_body(range))
            .await?;
        if status != StatusCode::MULTI_STATUS {
            return Err(SourceError::Unavailable(format!(
                "{} answered {status} to the calendar query",
                host(&at)
            )));
        }
        let v = parse_multistatus(&body)
            .map_err(|e| SourceError::Unavailable(format!("{}: {e}", host(&at))))?;
        Ok(v.into_iter().filter_map(|r| r.calendar_data).collect())
    }
}

/// Builds CalDAV sources; the daemon gets one from its options so tests can script servers.
pub trait CalDavFactory: Send + Sync {
    /// Discover the calendar home and event calendars (checks the credentials).
    fn discover<'a>(
        &'a self,
        url: &'a str,
        creds: Credentials,
    ) -> BoxFuture<'a, Result<Discovered, SourceError>>;

    /// A source for a connected account.
    fn open(
        &self,
        url: &str,
        home: Option<&str>,
        creds: Credentials,
    ) -> Result<std::sync::Arc<dyn CalendarSource>, SourceError>;
}

/// The real network client.
#[derive(Debug, Default, Clone, Copy)]
pub struct Network;

impl CalDavFactory for Network {
    fn discover<'a>(
        &'a self,
        url: &'a str,
        creds: Credentials,
    ) -> BoxFuture<'a, Result<Discovered, SourceError>> {
        Box::pin(async move { CalDav::new(url, None, creds)?.discover().await })
    }

    fn open(
        &self,
        url: &str,
        home: Option<&str>,
        creds: Credentials,
    ) -> Result<std::sync::Arc<dyn CalendarSource>, SourceError> {
        Ok(std::sync::Arc::new(CalDav::new(url, home, creds)?))
    }
}

fn host(u: &Url) -> String {
    u.host_str().unwrap_or("server").to_string()
}

impl CalendarSource for CalDav {
    fn kind(&self) -> &'static str {
        "caldav"
    }

    fn calendars(&self) -> BoxFuture<'_, Result<Vec<CalendarInfo>, SourceError>> {
        Box::pin(async move {
            match &self.home {
                Some(h) => self.list(h).await,
                None => Ok(self.discover().await?.calendars),
            }
        })
    }

    fn events<'a>(
        &'a self,
        calendars: &'a [String],
        range: Range,
        zone: &'a TimeZone,
    ) -> BoxFuture<'a, Result<Vec<Event>, SourceError>> {
        Box::pin(async move {
            let ids: Vec<String> = if calendars.is_empty() {
                self.calendars()
                    .await?
                    .into_iter()
                    .map(|c| c.source_id)
                    .collect()
            } else {
                calendars.to_vec()
            };
            let mut out = Vec::new();
            for id in &ids {
                for ics in self.query(id, &range).await? {
                    out.extend(crate::ical::expand(&ics, id, &range, zone));
                }
            }
            Ok(out)
        })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use axum::body::Bytes;
    use axum::http::{HeaderMap, Method as HMethod, Uri};
    use axum::response::{IntoResponse, Response};
    use std::sync::{Arc, Mutex};

    /// What the mock server saw: method, path, Depth, Authorization, body.
    pub type Log = Arc<Mutex<Vec<(String, String, String, String, String)>>>;

    fn ms(body: &str) -> Response {
        (
            StatusCode::MULTI_STATUS,
            [("content-type", "application/xml; charset=utf-8")],
            format!(r#"<?xml version="1.0"?><d:multistatus xmlns:d="DAV:" xmlns:cal="urn:ietf:params:xml:ns:caldav" xmlns:ic="http://apple.com/ns/ical/">{body}</d:multistatus>"#),
        )
            .into_response()
    }

    pub const EVENT: &str = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VEVENT\r\nUID:dentist@example.com\r\nDTSTART;TZID=Europe/Moscow:20261202T100000\r\nDTEND;TZID=Europe/Moscow:20261202T110000\r\nSUMMARY:Стоматолог & co\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";

    /// A small CalDAV server: `/` has no principal; `/.well-known/caldav` redirects to
    /// `/dav/`, which names principal `/dav/principals/me/`, whose home `/dav/cal/me/` holds
    /// calendar `work/` and an address book.
    pub async fn mock(password: &'static str) -> (String, Log) {
        let log: Log = Arc::new(Mutex::new(Vec::new()));
        let l2 = log.clone();
        let app = axum::Router::new().fallback(
            move |m: HMethod, uri: Uri, h: HeaderMap, body: Bytes| {
                let log = l2.clone();
                async move {
                    let get = |k: &str| {
                        h.get(k)
                            .and_then(|v| v.to_str().ok())
                            .unwrap_or("")
                            .to_string()
                    };
                    let auth = get("authorization");
                    let body = String::from_utf8_lossy(&body).to_string();
                    log.lock().unwrap().push((
                        m.to_string(),
                        uri.path().to_string(),
                        get("depth"),
                        auth.clone(),
                        body.clone(),
                    ));
                    use base64_lite::encode;
                    if auth != format!("Basic {}", encode(&format!("me:{password}"))) {
                        return (StatusCode::UNAUTHORIZED, "no").into_response();
                    }
                    match (m.as_str(), uri.path()) {
                        ("PROPFIND", "/") => ms(r#"<d:response><d:href>/</d:href><d:propstat><d:prop><d:resourcetype><d:collection/></d:resourcetype></d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat><d:propstat><d:prop><d:current-user-principal/></d:prop><d:status>HTTP/1.1 404 Not Found</d:status></d:propstat></d:response>"#),
                        ("PROPFIND", "/.well-known/caldav") => (
                            StatusCode::MOVED_PERMANENTLY,
                            [("location", "/dav/")],
                        )
                            .into_response(),
                        ("PROPFIND", "/dav/") => ms(r#"<d:response><d:href>/dav/</d:href><d:propstat><d:prop><d:current-user-principal><d:href>/dav/principals/me/</d:href></d:current-user-principal></d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat></d:response>"#),
                        ("PROPFIND", "/dav/principals/me/") => ms(r#"<d:response><d:href>/dav/principals/me/</d:href><d:propstat><d:prop><cal:calendar-home-set><d:href>/dav/cal/me/</d:href></cal:calendar-home-set></d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat></d:response>"#),
                        ("PROPFIND", "/dav/cal/me/") => ms(r##"<d:response><d:href>/dav/cal/me/</d:href><d:propstat><d:prop><d:resourcetype><d:collection/></d:resourcetype></d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat></d:response>
<d:response><d:href>/dav/cal/me/work/</d:href><d:propstat><d:prop><d:resourcetype><d:collection/><cal:calendar/></d:resourcetype><d:displayname>Work</d:displayname><ic:calendar-color>#FF0000FF</ic:calendar-color><cal:supported-calendar-component-set><cal:comp name="VEVENT"/><cal:comp name="VTODO"/></cal:supported-calendar-component-set></d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat></d:response>
<d:response><d:href>/dav/cal/me/tasks/</d:href><d:propstat><d:prop><d:resourcetype><d:collection/><cal:calendar/></d:resourcetype><d:displayname>Tasks</d:displayname><cal:supported-calendar-component-set><cal:comp name="VTODO"/></cal:supported-calendar-component-set></d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat></d:response>
<d:response><d:href>/dav/cal/me/contacts/</d:href><d:propstat><d:prop><d:resourcetype><d:collection/><card:addressbook xmlns:card="urn:ietf:params:xml:ns:carddav"/></d:resourcetype></d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat></d:response>"##),
                        ("REPORT", "/dav/cal/me/work/") => ms(&format!(
                            r#"<d:response><d:href>/dav/cal/me/work/1.ics</d:href><d:propstat><d:prop><d:getetag>"1"</d:getetag><cal:calendar-data>{}</cal:calendar-data></d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat></d:response>"#,
                            EVENT.replace('&', "&amp;")
                        )),
                        _ => (StatusCode::NOT_FOUND, "").into_response(),
                    }
                }
            },
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        (format!("http://{addr}/"), log)
    }

    /// Minimal base64 for the mock's expected header.
    mod base64_lite {
        pub fn encode(s: &str) -> String {
            const T: &[u8; 64] =
                b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
            let b = s.as_bytes();
            let mut out = String::new();
            for c in b.chunks(3) {
                let n = (c[0] as u32) << 16
                    | (*c.get(1).unwrap_or(&0) as u32) << 8
                    | *c.get(2).unwrap_or(&0) as u32;
                for i in 0..4 {
                    if i <= c.len() {
                        out.push(T[(n >> (18 - 6 * i) & 63) as usize] as char);
                    } else {
                        out.push('=');
                    }
                }
            }
            out
        }
    }

    fn creds(p: &str) -> Credentials {
        Credentials {
            username: "me".into(),
            password: p.into(),
        }
    }

    #[tokio::test]
    async fn discovery_through_well_known() {
        let (url, _) = mock("pw").await;
        let dav = CalDav::new(&url, None, creds("pw")).unwrap();
        let d = dav.discover().await.unwrap();
        assert_eq!(
            d.home.as_deref(),
            Some(format!("{url}dav/cal/me/").as_str())
        );
        assert_eq!(d.calendars.len(), 1, "{d:?}");
        assert_eq!(d.calendars[0].name, "Work");
        assert_eq!(d.calendars[0].source_id, format!("{url}dav/cal/me/work/"));
        assert_eq!(d.calendars[0].color.as_deref(), Some("#FF0000FF"));
    }

    #[tokio::test]
    async fn time_range_query() {
        let (url, log) = mock("pw").await;
        let dav = CalDav::new(&url, Some(&format!("{url}dav/cal/me/")), creds("pw")).unwrap();
        let zone = TimeZone::get("Europe/Moscow").unwrap();
        let day = Range::new(
            "2026-12-01T21:00:00Z".parse().unwrap(),
            "2026-12-02T21:00:00Z".parse().unwrap(),
        );
        let v = dav.events(&[], day, &zone).await.unwrap();
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].title, "Стоматолог & co");
        assert_eq!(
            v[0].when.bounds(&zone).0.to_string(),
            "2026-12-02T07:00:00Z"
        );
        let log = log.lock().unwrap();
        let report = log.iter().find(|r| r.0 == "REPORT").expect("a REPORT");
        assert_eq!(report.1, "/dav/cal/me/work/");
        assert_eq!(report.2, "1");
        assert!(
            report
                .4
                .contains(r#"<c:time-range start="20261201T210000Z" end="20261202T210000Z"/>"#),
            "{}",
            report.4
        );
    }

    #[tokio::test]
    async fn wrong_password() {
        let (url, _) = mock("pw").await;
        let dav = CalDav::new(&url, None, creds("bad")).unwrap();
        let e = dav.discover().await.unwrap_err();
        assert_eq!(e.code(), "auth_failed");
        assert!(!e.to_string().contains("bad"));
    }

    #[test]
    fn plain_http_refused() {
        let e = check_url("http://caldav.example.com/").unwrap_err();
        assert_eq!(e.code(), "invalid_request");
        assert!(check_url("https://caldav.example.com/").is_ok());
        assert!(check_url("http://127.0.0.1:8080/").is_ok());
        assert!(check_url("http://localhost/").is_ok());
    }

    #[test]
    fn credentials_follow_only_the_same_site() {
        let a = Url::parse("https://caldav.icloud.com/").unwrap();
        assert!(same_site(
            &a,
            &Url::parse("https://p42-caldav.icloud.com/x").unwrap()
        ));
        assert!(!same_site(
            &a,
            &Url::parse("https://evil.example.com/").unwrap()
        ));
        assert!(!same_site(
            &a,
            &Url::parse("http://p42-caldav.icloud.com/").unwrap()
        ));
    }

    #[test]
    fn debug_hides_the_password() {
        assert!(!format!("{:?}", creds("hunter2")).contains("hunter2"));
    }

    #[test]
    fn multistatus_with_cdata_and_entities() {
        let xml = r#"<?xml version="1.0"?><multistatus xmlns="DAV:"><response><href>/a/1.ics</href><propstat><prop><C:calendar-data xmlns:C="urn:ietf:params:xml:ns:caldav"><![CDATA[BEGIN:VCALENDAR
SUMMARY:A & B
END:VCALENDAR]]></C:calendar-data><displayname>R&amp;D</displayname></prop><status>HTTP/1.1 200 OK</status></propstat></response></multistatus>"#;
        let v = parse_multistatus(xml).unwrap();
        assert_eq!(v[0].href, "/a/1.ics");
        assert!(v[0].calendar_data.as_deref().unwrap().contains("A & B"));
        assert_eq!(v[0].displayname.as_deref(), Some("R&D"));
    }
}
