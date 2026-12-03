//! Client of the Little Helper daemon API, shared by `lh` and the desktop app
//! (add-desktop-shell design §2): token discovery, typed requests, the thread event stream with
//! resume, and service installation.

mod brief;
mod calendar;
mod goals;
mod secrets;
pub mod service;
mod telegram;
pub mod threads;
pub mod voice;

use std::fmt;
use std::path::Path;
use std::time::Duration;

use futures::stream::BoxStream;
use futures::{Stream, StreamExt};
use lh_proto::sse::SseParser;
use lh_proto::{
    ApiError, ApprovalResolved, CreateThread, Decision, EventList, Health, MessagePosted,
    ModelList, ModuleList, PostMessage, ResolveApproval, SettingsPatch, SettingsView, Stopped,
    TEXT_DELTA, TextDelta, Thread, ThreadEvent, ThreadList,
};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

/// Install the `ring` crypto provider for rustls once per process (reqwest is built with
/// `rustls-no-provider`); a provider installed earlier by someone else is kept.
pub fn init_tls() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let _ = rustls::crypto::ring::default_provider().install_default();
    });
}

/// The API token: `LH_API_TOKEN` (given as `env`), else the `api-token` file in `data_dir`.
pub fn token_from(env: Option<String>, data_dir: &Path) -> Option<String> {
    if let Some(t) = env.map(|t| t.trim().to_string()).filter(|t| !t.is_empty()) {
        return Some(t);
    }
    std::fs::read_to_string(data_dir.join(lh_proto::API_TOKEN_FILE))
        .ok()
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
}

/// Why a request failed.
#[derive(Debug, Clone, PartialEq)]
pub enum Error {
    /// Nothing listens at the daemon address.
    NotRunning,
    /// The daemon answered with an API error body.
    Api(ApiError),
    Other(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::NotRunning => write!(f, "the daemon is not running"),
            // an unknown route means the running service is older than this client
            Error::Api(e) if lh_proto::compat::is_unknown_route(e) => write!(
                f,
                "[{}] {}: the service is older than this client; update it with `{}`",
                e.error.code,
                e.error.message,
                lh_proto::compat::UPDATE_COMMAND
            ),
            Error::Api(e) => write!(f, "[{}] {}", e.error.code, e.error.message),
            Error::Other(m) => write!(f, "{m}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<reqwest::Error> for Error {
    fn from(e: reqwest::Error) -> Self {
        if e.is_connect() {
            Error::NotRunning
        } else {
            Error::Other(e.to_string())
        }
    }
}

/// One item of a thread stream: a committed journal event or an ephemeral text delta.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
// Events dominate the stream, so boxing them would only add an allocation per item.
#[allow(clippy::large_enum_variant)]
pub enum StreamItem {
    Event(ThreadEvent),
    Delta(TextDelta),
    /// The connection broke; [`Daemon::follow`] reconnects after this (not sent by `stream`).
    Reconnecting {
        error: String,
    },
}

/// A daemon at `base` (e.g. `http://127.0.0.1:38470`). The token is never printed by `Debug`.
#[derive(Clone)]
pub struct Daemon {
    base: String,
    token: Option<String>,
    http: reqwest::Client,
    stream_http: reqwest::Client,
}

impl fmt::Debug for Daemon {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Daemon")
            .field("base", &self.base)
            .field("token", &self.token.as_ref().map(|_| "<redacted>"))
            .finish()
    }
}

impl Daemon {
    pub fn new(base: &str, token: Option<String>) -> Daemon {
        init_tls();
        Daemon {
            base: base.trim_end_matches('/').to_string(),
            token,
            http: reqwest::Client::builder()
                .connect_timeout(Duration::from_secs(2))
                .timeout(Duration::from_secs(30))
                .build()
                .expect("http client"),
            // no total timeout: an answer may stream for minutes (keep-alives arrive every 15 s)
            stream_http: reqwest::Client::builder()
                .connect_timeout(Duration::from_secs(2))
                .read_timeout(Duration::from_secs(60))
                .build()
                .expect("http client"),
        }
    }

    /// A daemon at `base` with the token from `LH_API_TOKEN` or the current data directory.
    pub fn from_env(base: &str) -> Daemon {
        let data = lh_platform::paths::current().data;
        Daemon::new(
            base,
            token_from(std::env::var(lh_proto::API_TOKEN_ENV).ok(), &data),
        )
    }

    pub fn base(&self) -> &str {
        &self.base
    }

    pub fn has_token(&self) -> bool {
        self.token.is_some()
    }

    /// Replace the token (e.g. after the service created it on first start).
    pub fn set_token(&mut self, token: Option<String>) {
        self.token = token;
    }

    fn req(&self, c: &reqwest::Client, m: reqwest::Method, path: &str) -> reqwest::RequestBuilder {
        let r = c.request(m, format!("{}{path}", self.base));
        match &self.token {
            Some(t) => r.bearer_auth(t),
            None => r,
        }
    }

    async fn check(r: reqwest::Response) -> Result<reqwest::Response, Error> {
        if r.status().is_success() {
            return Ok(r);
        }
        let status = r.status();
        let text = r.text().await.unwrap_or_default();
        Err(match serde_json::from_str::<ApiError>(&text) {
            Ok(e) => Error::Api(e),
            Err(_) => Error::Other(format!("daemon answered {status}: {text}")),
        })
    }

    pub async fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T, Error> {
        let r = self
            .req(&self.http, reqwest::Method::GET, path)
            .send()
            .await?;
        Ok(Self::check(r).await?.json().await?)
    }

    pub async fn post<T: DeserializeOwned>(
        &self,
        path: &str,
        body: &impl Serialize,
    ) -> Result<T, Error> {
        self.send(reqwest::Method::POST, path, body).await
    }

    pub async fn patch<T: DeserializeOwned>(
        &self,
        path: &str,
        body: &impl Serialize,
    ) -> Result<T, Error> {
        self.send(reqwest::Method::PATCH, path, body).await
    }

    pub async fn put<T: DeserializeOwned>(
        &self,
        path: &str,
        body: &impl Serialize,
    ) -> Result<T, Error> {
        self.send(reqwest::Method::PUT, path, body).await
    }

    pub async fn delete<T: DeserializeOwned>(&self, path: &str) -> Result<T, Error> {
        let r = self
            .req(&self.http, reqwest::Method::DELETE, path)
            .send()
            .await?;
        Ok(Self::check(r).await?.json().await?)
    }

    /// A `DELETE` answered with `204 No Content`.
    pub async fn delete_empty(&self, path: &str) -> Result<(), Error> {
        let r = self
            .req(&self.http, reqwest::Method::DELETE, path)
            .send()
            .await?;
        Self::check(r).await?;
        Ok(())
    }

    /// `post` with its own total timeout (for slow operations such as a restore that clones).
    pub async fn post_with_timeout<T: DeserializeOwned>(
        &self,
        path: &str,
        body: &impl Serialize,
        timeout: Duration,
    ) -> Result<T, Error> {
        let r = self
            .req(&self.http, reqwest::Method::POST, path)
            .timeout(timeout)
            .json(body)
            .send()
            .await?;
        Ok(Self::check(r).await?.json().await?)
    }

    async fn send<T: DeserializeOwned>(
        &self,
        m: reqwest::Method,
        path: &str,
        body: &impl Serialize,
    ) -> Result<T, Error> {
        let r = self.req(&self.http, m, path).json(body).send().await?;
        Ok(Self::check(r).await?.json().await?)
    }

    pub async fn health(&self) -> Result<Health, Error> {
        self.get("/v1/health").await
    }

    pub async fn threads(&self) -> Result<Vec<Thread>, Error> {
        Ok(self.get::<ThreadList>("/v1/threads").await?.threads)
    }

    pub async fn create_thread(&self, title: Option<String>) -> Result<Thread, Error> {
        self.post("/v1/threads", &CreateThread { title }).await
    }

    pub async fn thread(&self, id: &str) -> Result<Thread, Error> {
        self.get(&format!("/v1/threads/{id}")).await
    }

    pub async fn events(&self, id: &str, after: u64) -> Result<Vec<ThreadEvent>, Error> {
        Ok(self
            .get::<EventList>(&format!("/v1/threads/{id}/events?after={after}"))
            .await?
            .events)
    }

    pub async fn post_message(
        &self,
        id: &str,
        text: &str,
        model: Option<String>,
    ) -> Result<MessagePosted, Error> {
        self.post(
            &format!("/v1/threads/{id}/messages"),
            &PostMessage {
                text: text.to_string(),
                model,
                ..PostMessage::default()
            },
        )
        .await
    }

    /// `POST /v1/threads/{id}/messages` with a tool hint and context references (spec:
    /// composer-context).
    pub async fn post_message_full(
        &self,
        id: &str,
        msg: &PostMessage,
    ) -> Result<MessagePosted, Error> {
        self.post(&format!("/v1/threads/{id}/messages"), msg).await
    }

    /// `PATCH /v1/threads/{id}` (project, model).
    pub async fn patch_thread(
        &self,
        id: &str,
        patch: &lh_proto::ThreadPatch,
    ) -> Result<Thread, Error> {
        self.patch(&format!("/v1/threads/{id}"), patch).await
    }

    /// `GET /v1/composer/commands`.
    pub async fn composer_commands(&self) -> Result<lh_proto::ComposerCommands, Error> {
        self.get("/v1/composer/commands").await
    }

    /// `GET /v1/composer/context?q=&model=&thread=`.
    pub async fn composer_context(
        &self,
        q: &str,
        model: Option<&str>,
        thread: Option<&str>,
    ) -> Result<lh_proto::ContextSearch, Error> {
        let mut url = reqwest::Url::parse("http://x/v1/composer/context").expect("static url");
        {
            let mut qp = url.query_pairs_mut();
            qp.append_pair("q", q);
            if let Some(m) = model {
                qp.append_pair("model", m);
            }
            if let Some(t) = thread {
                qp.append_pair("thread", t);
            }
        }
        let path = format!("{}?{}", url.path(), url.query().unwrap_or(""));
        self.get(&path).await
    }

    pub async fn stop(&self, id: &str) -> Result<Stopped, Error> {
        self.post(&format!("/v1/threads/{id}/stop"), &serde_json::json!({}))
            .await
    }

    pub async fn approve(
        &self,
        id: &str,
        call_id: &str,
        decision: Decision,
    ) -> Result<ApprovalResolved, Error> {
        self.post(
            &format!("/v1/threads/{id}/approvals/{call_id}"),
            &ResolveApproval { decision },
        )
        .await
    }

    pub async fn models(&self) -> Result<ModelList, Error> {
        self.get("/v1/models").await
    }

    pub async fn settings(&self) -> Result<SettingsView, Error> {
        self.get("/v1/settings").await
    }

    pub async fn set_default_model(&self, model: &str) -> Result<SettingsView, Error> {
        self.patch(
            "/v1/settings",
            &SettingsPatch {
                default_model: Some(model.to_string()),
            },
        )
        .await
    }

    /// `PATCH /v1/settings` with a JSON merge patch of the settings document.
    pub async fn patch_settings(&self, patch: &serde_json::Value) -> Result<SettingsView, Error> {
        self.patch("/v1/settings", patch).await
    }

    /// `GET /v1/modules`.
    pub async fn modules(&self) -> Result<ModuleList, Error> {
        self.get("/v1/modules").await
    }

    /// `POST /v1/inbox` (spec: tasks-capture). Large attachments get a longer timeout.
    pub async fn capture(
        &self,
        item: &lh_proto::NewInboxItem,
    ) -> Result<lh_proto::InboxItem, Error> {
        self.post_with_timeout("/v1/inbox", item, Duration::from_secs(120))
            .await
    }

    /// `GET /v1/inbox?status=` (`inbox`, `processed`, `trashed` or `all`).
    pub async fn inbox(&self, status: &str) -> Result<lh_proto::InboxList, Error> {
        self.get(&format!("/v1/inbox?status={status}")).await
    }

    /// `GET /v1/inbox/{id}`.
    pub async fn inbox_item(&self, id: &str) -> Result<lh_proto::InboxItem, Error> {
        self.get(&format!("/v1/inbox/{id}")).await
    }

    /// `DELETE /v1/inbox/{id}`.
    pub async fn delete_inbox_item(&self, id: &str) -> Result<lh_proto::InboxDeleted, Error> {
        let r = self
            .req(
                &self.http,
                reqwest::Method::DELETE,
                &format!("/v1/inbox/{id}"),
            )
            .send()
            .await?;
        Ok(Self::check(r).await?.json().await?)
    }

    /// `POST /v1/inbox/{id}/clarify` (spec: tasks-clarify): a model call and a date fallback.
    pub async fn clarify(&self, id: &str) -> Result<lh_proto::ClarifyCard, Error> {
        self.post_with_timeout(
            &format!("/v1/inbox/{id}/clarify"),
            &serde_json::json!({}),
            Duration::from_secs(150),
        )
        .await
    }

    /// `POST /v1/inbox/clarify`: one model call per item, sequentially.
    pub async fn clarify_batch(
        &self,
        req: &lh_proto::BatchClarifyRequest,
    ) -> Result<lh_proto::ClarifyBatch, Error> {
        self.post_with_timeout("/v1/inbox/clarify", req, Duration::from_secs(60 * 60))
            .await
    }

    /// `POST /v1/inbox/{id}/accept`.
    pub async fn accept_card(
        &self,
        id: &str,
        req: &lh_proto::AcceptRequest,
    ) -> Result<lh_proto::ClarifyOutcome, Error> {
        self.post(&format!("/v1/inbox/{id}/accept"), req).await
    }

    /// `POST /v1/inbox/accept`.
    pub async fn accept_cards(
        &self,
        req: &lh_proto::BatchAcceptRequest,
    ) -> Result<lh_proto::AcceptBatch, Error> {
        self.post("/v1/inbox/accept", req).await
    }

    /// `POST /v1/inbox/{id}/reject`.
    pub async fn reject_card(&self, id: &str) -> Result<lh_proto::Rejected, Error> {
        self.post(&format!("/v1/inbox/{id}/reject"), &serde_json::json!({}))
            .await
    }

    /// `POST /v1/inbox/{id}/reject` `{"part": N}`: only part N of a split card.
    pub async fn reject_part(&self, id: &str, part: usize) -> Result<lh_proto::Rejected, Error> {
        self.post(
            &format!("/v1/inbox/{id}/reject"),
            &lh_proto::RejectRequest { part: Some(part) },
        )
        .await
    }

    /// `GET /v1/inbox/suggestions`.
    pub async fn cards(&self) -> Result<lh_proto::CardList, Error> {
        self.get("/v1/inbox/suggestions").await
    }

    /// `GET /v1/tasks?status=` (`next`, `waiting`, …, or `all`).
    pub async fn tasks(&self, status: &str) -> Result<lh_proto::TaskList, Error> {
        self.get(&format!("/v1/tasks?status={status}")).await
    }

    /// `GET /v1/projects?status=` (`active`, …, or `all`).
    pub async fn projects(&self, status: &str) -> Result<lh_proto::ProjectList, Error> {
        self.get(&format!("/v1/projects?status={status}")).await
    }

    /// `GET /v1/now` (spec: tasks-lists): ranked next actions for the filters.
    pub async fn what_now(
        &self,
        contexts: &[String],
        time: Option<&str>,
        energy: Option<&str>,
        limit: Option<usize>,
    ) -> Result<lh_proto::NowAnswer, Error> {
        let mut q: Vec<(&str, String)> = contexts.iter().map(|c| ("context", c.clone())).collect();
        if let Some(t) = time {
            q.push(("time", t.to_string()));
        }
        if let Some(e) = energy {
            q.push(("energy", e.to_string()));
        }
        if let Some(l) = limit {
            q.push(("limit", l.to_string()));
        }
        self.get(&format!("/v1/now{}", query(&q))).await
    }

    /// `GET /v1/lists/next`.
    pub async fn next_actions(&self, deferred: bool) -> Result<lh_proto::NextList, Error> {
        self.get(&format!("/v1/lists/next?deferred={deferred}"))
            .await
    }

    /// `GET /v1/lists/projects?status=`.
    pub async fn project_rows(&self, status: &str) -> Result<lh_proto::ProjectRows, Error> {
        self.get(&format!(
            "/v1/lists/projects{}",
            query(&[("status", status.to_string())])
        ))
        .await
    }

    /// `GET /v1/lists/waiting`.
    pub async fn waiting(&self) -> Result<lh_proto::WaitingList, Error> {
        self.get("/v1/lists/waiting").await
    }

    /// `GET /v1/lists/someday`.
    pub async fn someday(&self) -> Result<lh_proto::SomedayList, Error> {
        self.get("/v1/lists/someday").await
    }

    /// `POST /v1/tasks/{id}/complete`.
    pub async fn complete_task(&self, id: &str) -> Result<lh_proto::Completed, Error> {
        self.post(
            &format!("/v1/tasks/{}/complete", encode(id)),
            &serde_json::json!({}),
        )
        .await
    }

    /// `POST /v1/tasks`.
    pub async fn create_task(&self, req: &lh_proto::NewTask) -> Result<lh_proto::TaskItem, Error> {
        self.post("/v1/tasks", req).await
    }

    /// `POST /v1/projects`.
    pub async fn create_project(
        &self,
        req: &lh_proto::NewProject,
    ) -> Result<lh_proto::ProjectDetail, Error> {
        self.post("/v1/projects", req).await
    }

    /// One connection to `/v1/threads/{id}/stream?after=`: committed events after `after`, then
    /// live events and deltas. Ends with an error item when the connection breaks.
    pub async fn stream(
        &self,
        id: &str,
        after: u64,
    ) -> Result<impl Stream<Item = Result<StreamItem, Error>> + Send + 'static, Error> {
        let r = self
            .req(
                &self.stream_http,
                reqwest::Method::GET,
                &format!("/v1/threads/{id}/stream?after={after}"),
            )
            .send()
            .await?;
        let body = Self::check(r).await?.bytes_stream();
        let state = (
            body,
            SseParser::new(),
            std::collections::VecDeque::new(),
            false,
        );
        Ok(futures::stream::unfold(
            state,
            |(mut body, mut parser, mut queue, done)| async move {
                loop {
                    if let Some(item) = queue.pop_front() {
                        return Some((Ok(item), (body, parser, queue, done)));
                    }
                    if done {
                        return None;
                    }
                    match body.next().await {
                        Some(Ok(chunk)) => {
                            for ev in parser.feed(&chunk) {
                                if let Some(item) = parse_item(&ev.event, &ev.data) {
                                    queue.push_back(item);
                                }
                            }
                        }
                        Some(Err(e)) => {
                            let err = Error::Other(format!("stream broken: {e}"));
                            return Some((Err(err), (body, parser, queue, true)));
                        }
                        None => {
                            let err = Error::Other("the daemon closed the stream".into());
                            return Some((Err(err), (body, parser, queue, true)));
                        }
                    }
                }
            },
        ))
    }

    /// Follow a thread forever: like [`Daemon::stream`], but when the connection breaks (e.g. the
    /// daemon restarts) it yields [`StreamItem::Reconnecting`] and reconnects with backoff from
    /// the last committed seq, so no event is lost or repeated. Ends when the thread is gone.
    pub fn follow(&self, id: &str, after: u64) -> BoxStream<'static, StreamItem> {
        follow_with(self.clone(), id.to_string(), after, Backoff::default())
    }

    /// [`Daemon::follow`] that returns once the first connection is open: the daemon has
    /// subscribed this client to the thread, so every later event and delta reaches it (a new
    /// thread is followed before its first message is sent). Fails when that first connection
    /// fails (daemon down, unknown thread).
    pub async fn follow_connected(
        &self,
        id: &str,
        after: u64,
    ) -> Result<BoxStream<'static, StreamItem>, Error> {
        let first = self.stream(id, after).await?.boxed();
        Ok(follow_from(
            self.clone(),
            id.to_string(),
            after,
            Backoff::default(),
            Some(first),
        ))
    }
}

type Connection = BoxStream<'static, Result<StreamItem, Error>>;

/// Reconnect delays of [`Daemon::follow`].
#[derive(Debug, Clone, Copy)]
pub struct Backoff {
    pub first: Duration,
    pub max: Duration,
}

impl Default for Backoff {
    fn default() -> Self {
        Backoff {
            first: Duration::from_millis(250),
            max: Duration::from_secs(5),
        }
    }
}

/// [`Daemon::follow`] with explicit delays.
pub fn follow_with(
    d: Daemon,
    id: String,
    after: u64,
    backoff: Backoff,
) -> BoxStream<'static, StreamItem> {
    follow_from(d, id, after, backoff, None)
}

/// [`follow_with`] that reads `first` (already connected after `after`) before reconnecting.
fn follow_from(
    d: Daemon,
    id: String,
    after: u64,
    backoff: Backoff,
    mut first: Option<Connection>,
) -> BoxStream<'static, StreamItem> {
    let (tx, rx) = futures::channel::mpsc::channel::<StreamItem>(64);
    tokio::spawn(async move {
        use futures::SinkExt;
        let mut tx = tx;
        let mut last = after;
        let mut delay = backoff.first;
        loop {
            let conn = match first.take() {
                Some(s) => Ok(s),
                None => d.stream(&id, last).await.map(|s| s.boxed()),
            };
            let err = match conn {
                Ok(s) => {
                    let mut s = std::pin::pin!(s);
                    let mut err = None;
                    while let Some(item) = s.next().await {
                        match item {
                            Ok(item) => {
                                if let StreamItem::Event(e) = &item {
                                    if e.seq <= last {
                                        continue; // never repeat
                                    }
                                    last = e.seq;
                                }
                                delay = backoff.first;
                                if tx.send(item).await.is_err() {
                                    return; // consumer gone
                                }
                            }
                            Err(e) => {
                                err = Some(e);
                                break;
                            }
                        }
                    }
                    err.unwrap_or_else(|| Error::Other("stream ended".into()))
                }
                Err(Error::Api(e)) if e.error.code == "not_found" => return,
                Err(e) => e,
            };
            let msg = StreamItem::Reconnecting {
                error: err.to_string(),
            };
            if tx.send(msg).await.is_err() {
                return;
            }
            tokio::time::sleep(delay).await;
            delay = (delay * 2).min(backoff.max);
        }
    });
    rx.boxed()
}

/// Parse one SSE event of the thread stream (unknown or malformed events are skipped).
pub fn parse_item(name: &str, data: &str) -> Option<StreamItem> {
    if name == TEXT_DELTA {
        serde_json::from_str::<TextDelta>(data)
            .ok()
            .map(StreamItem::Delta)
    } else {
        serde_json::from_str::<ThreadEvent>(data)
            .ok()
            .map(StreamItem::Event)
    }
}

/// Percent-encode a query or path value (RFC 3986 unreserved characters kept).
pub fn encode(v: &str) -> String {
    let mut out = String::new();
    for b in v.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// `?k=v&…` (empty for no pairs).
fn query(pairs: &[(&str, String)]) -> String {
    if pairs.is_empty() {
        return String::new();
    }
    let parts: Vec<String> = pairs
        .iter()
        .map(|(k, v)| format!("{k}={}", encode(v)))
        .collect();
    format!("?{}", parts.join("&"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn env_token_overrides_file() {
        let t = tempfile::tempdir().unwrap();
        std::fs::write(t.path().join(lh_proto::API_TOKEN_FILE), "fromfile\n").unwrap();
        assert_eq!(token_from(None, t.path()).as_deref(), Some("fromfile"));
        assert_eq!(
            token_from(Some("fromenv".into()), t.path()).as_deref(),
            Some("fromenv")
        );
        assert_eq!(
            token_from(Some(String::new()), t.path()).as_deref(),
            Some("fromfile")
        );
        let empty = tempfile::tempdir().unwrap();
        assert_eq!(token_from(None, empty.path()), None);
    }

    /// add-api-compat-check: an unknown route from the daemon tells how to update the service.
    #[test]
    fn unknown_route_suggests_service_update() {
        let e = Error::Api(ApiError::new("not_found", lh_proto::compat::UNKNOWN_ROUTE));
        assert!(e.to_string().contains("lh service update"), "{e}");
        let e = Error::Api(ApiError::new("not_found", "no such goal"));
        assert_eq!(e.to_string(), "[not_found] no such goal");
    }

    #[test]
    fn debug_hides_token() {
        let d = Daemon::new("http://127.0.0.1:1/", Some("s3cret-token".into()));
        let s = format!("{d:?}");
        assert!(!s.contains("s3cret"), "{s}");
        assert_eq!(d.base(), "http://127.0.0.1:1");
    }
}
