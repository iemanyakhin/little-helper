//! `Client`: provider registry + key resolution + retries + timeouts + structured output.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, Once};
use std::time::Duration;

use futures::channel::mpsc;
use futures::future::BoxFuture;
use futures::stream::BoxStream;
use futures::{SinkExt, StreamExt};
use lh_platform::secrets::SecretStore;
use serde_json::Value;

use crate::config::{KeySource, ProviderConfig, Registry};
use crate::protocol::{Fix, HttpRequest, Protocol, StreamParser, protocol, rejected_field, siwc};
use crate::sse::SseParser;
use crate::{Answer, CatalogModel, ChatRequest, ErrorKind, Event, ModelError, Secret};

/// Connect timeout for every request.
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// Install the `ring` crypto provider for rustls once per process (reqwest is built with
/// `rustls-no-provider` to avoid compiling aws-lc-sys).
pub fn init_tls() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        // Err means another provider was installed first; that one is used then.
        let _ = rustls::crypto::ring::default_provider().install_default();
    });
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetryPolicy {
    /// Retries after the first attempt.
    pub max_retries: u32,
    /// Backoff before retry n (0-based) is `base_delay * 2^n` plus up to 25% jitter.
    pub base_delay: Duration,
    /// Upper bound for a server-requested `retry-after`.
    pub max_retry_after: Duration,
}

impl Default for RetryPolicy {
    fn default() -> Self {
        RetryPolicy {
            max_retries: 3,
            base_delay: Duration::from_secs(1),
            max_retry_after: Duration::from_secs(30),
        }
    }
}

impl RetryPolicy {
    pub fn delay(&self, attempt: u32, err: &ModelError) -> Duration {
        if let Some(ra) = err.retry_after {
            return ra.min(self.max_retry_after);
        }
        let base = self.base_delay * 2u32.saturating_pow(attempt);
        base + base.mul_f64(jitter() * 0.25)
    }
}

/// Cheap jitter in [0, 1) without a RNG dependency.
fn jitter() -> f64 {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0);
    f64::from(nanos % 1000) / 1000.0
}

/// Key status of a provider, for `lh models`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyStatus {
    Ok,
    Missing,
    NotNeeded,
    /// The store could not be read (message has no secret).
    Error(String),
}

/// `(provider id, model id)`.
type ModelKey = (String, String);

type EnvFn = dyn Fn(&str) -> Option<String> + Send + Sync;

/// Credentials obtained by an OAuth sign-in (key source `oauth:<name>`), e.g. ChatGPT.
pub trait TokenSource: Send + Sync {
    /// Sign-in state without network access.
    fn status(&self) -> KeyStatus;
    /// A usable access token, refreshed first when needed.
    fn token(&self) -> BoxFuture<'_, Result<Secret, ModelError>>;
    /// The active account's label, for display.
    fn label(&self) -> Option<String> {
        None
    }
}

#[derive(Clone)]
pub struct Client {
    registry: Arc<Registry>,
    secrets: Arc<dyn SecretStore>,
    env: Arc<EnvFn>,
    http: reqwest::Client,
    retry: RetryPolicy,
    tokens: Arc<BTreeMap<String, Arc<dyn TokenSource>>>,
    /// Per `(provider id, model)`: optional fields it rejected (reasoning, temperature, …),
    /// omitted or renamed for the life of this client (spec: model-providers, "Rejected
    /// reasoning field", "Rejected sampling parameters").
    fixes: Arc<Mutex<HashMap<ModelKey, Vec<Fix>>>>,
}

impl Client {
    pub fn new(registry: Registry, secrets: Arc<dyn SecretStore>) -> Client {
        init_tls();
        let http = reqwest::Client::builder()
            .connect_timeout(CONNECT_TIMEOUT)
            .build()
            .expect("http client");
        Client {
            registry: Arc::new(registry),
            secrets,
            env: Arc::new(|k| std::env::var(k).ok()),
            http,
            retry: RetryPolicy::default(),
            tokens: Arc::new(BTreeMap::new()),
            fixes: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// Register the token source for key source `oauth:<name>`.
    pub fn with_token_source(mut self, name: &str, src: Arc<dyn TokenSource>) -> Self {
        Arc::make_mut(&mut self.tokens).insert(name.to_string(), src);
        self
    }

    pub fn token_source(&self, name: &str) -> Option<&Arc<dyn TokenSource>> {
        self.tokens.get(name)
    }

    /// Replace the environment lookup used for `env:<VAR>` key sources.
    pub fn with_env(
        mut self,
        env: impl Fn(&str) -> Option<String> + Send + Sync + 'static,
    ) -> Self {
        self.env = Arc::new(env);
        self
    }

    pub fn with_retry(mut self, retry: RetryPolicy) -> Self {
        self.retry = retry;
        self
    }

    pub fn registry(&self) -> &Registry {
        &self.registry
    }

    fn lookup(&self, src: &KeySource) -> Result<Option<String>, String> {
        let v = match src {
            KeySource::None => return Ok(None),
            KeySource::Keychain(a) => self.secrets.get(a).map_err(|e| e.to_string())?,
            KeySource::Env(var) => (self.env)(var),
            KeySource::OAuth(n) => return Err(format!("oauth:{n} has no static key")),
        };
        Ok(v.filter(|s| !s.is_empty()))
    }

    pub fn key_status(&self, p: &ProviderConfig) -> KeyStatus {
        if let KeySource::OAuth(n) = &p.key {
            return match self.tokens.get(n) {
                Some(src) => src.status(),
                None => KeyStatus::Missing,
            };
        }
        match (&p.key, self.lookup(&p.key)) {
            (KeySource::None, _) => KeyStatus::NotNeeded,
            (_, Ok(Some(_))) => KeyStatus::Ok,
            (_, Ok(None)) => KeyStatus::Missing,
            (_, Err(e)) => KeyStatus::Error(e),
        }
    }

    /// The provider's key; `auth` error naming the source and how to set it when missing.
    pub fn resolve_key(&self, p: &ProviderConfig) -> Result<Option<Secret>, ModelError> {
        match self.lookup(&p.key) {
            Ok(Some(v)) => Ok(Some(Secret::new(v))),
            Ok(None) if p.key == KeySource::None => Ok(None),
            Ok(None) => Err(ModelError::new(
                ErrorKind::Auth,
                format!(
                    "no API key for provider `{}` in {}; {}",
                    p.id,
                    p.key,
                    p.key.hint()
                ),
            )),
            Err(e) => Err(ModelError::new(
                ErrorKind::Auth,
                format!(
                    "cannot read API key for provider `{}` from {}: {e}",
                    p.id, p.key
                ),
            )),
        }
    }

    /// The provider's credential: a static key, or an OAuth access token (refreshed if needed).
    pub async fn credential(&self, p: &ProviderConfig) -> Result<Option<Secret>, ModelError> {
        match &p.key {
            KeySource::OAuth(n) => match self.tokens.get(n) {
                Some(src) => src.token().await.map(Some),
                None => Err(ModelError::new(
                    ErrorKind::Auth,
                    format!(
                        "provider `{}` needs a sign-in ({}); {}",
                        p.id,
                        p.key,
                        p.key.hint()
                    ),
                )),
            },
            _ => self.resolve_key(p),
        }
    }

    /// Stream one chat call. Ends with exactly one `Done` or `Error` event.
    pub fn stream(&self, req: ChatRequest) -> BoxStream<'static, Event> {
        let (tx, rx) = mpsc::unbounded();
        let this = self.clone();
        tokio::spawn(async move {
            let mut tx = tx;
            this.run(req, &mut tx).await;
        });
        rx.boxed()
    }

    /// Collect a whole answer; with a response schema, `json` holds the validated value.
    pub async fn complete(&self, req: ChatRequest) -> Result<Answer, ModelError> {
        let structured = req.response_schema.is_some();
        let mut s = self.stream(req);
        let mut a = Answer::default();
        while let Some(ev) = s.next().await {
            match ev {
                Event::TextDelta(t) => a.text.push_str(&t),
                Event::ToolCall(c) => a.tool_calls.push(c),
                Event::Usage(u) => a.usage = Some(u),
                Event::Done(r) => {
                    a.stop = Some(r);
                    if structured {
                        // Validated by `run` before `Done` was sent.
                        a.json = serde_json::from_str(&a.text).ok();
                    }
                    return Ok(a);
                }
                Event::Error(e) => return Err(e),
            }
        }
        Err(ModelError::new(
            ErrorKind::Network,
            "stream closed without a result",
        ))
    }

    /// Model ids from the provider's `/models` endpoint.
    pub async fn remote_models(&self, provider: &str) -> Result<Vec<String>, ModelError> {
        Ok(self
            .catalog(provider)
            .await?
            .into_iter()
            .map(|m| m.id)
            .collect())
    }

    /// The provider's model catalog: OpenAI-compatible `data[].id`, or for ChatGPT plan usage
    /// the account's `models[]` with `visibility: "list"` (slug and display name, server order).
    /// The key is sent when available; catalogs such as OpenRouter's are public.
    pub async fn catalog(&self, provider: &str) -> Result<Vec<CatalogModel>, ModelError> {
        let p = self.registry.get(provider).ok_or_else(|| {
            ModelError::new(
                ErrorKind::InvalidRequest,
                format!("unknown provider `{provider}`"),
            )
        })?;
        let proto = protocol(p.protocol);
        let key = match &p.key {
            KeySource::OAuth(_) => self.credential(p).await?,
            k => self.lookup(k).ok().flatten().map(Secret::new),
        };
        let mut rb = self.http.get(proto.models_url(p));
        for (k, v) in &p.headers {
            rb = rb.header(k, v);
        }
        if let Some(k) = &key {
            rb = rb.header(proto.auth(k).0, sensitive(&proto.auth(k).1));
        }
        let redact = |e: ModelError| match &key {
            Some(k) => e.redact(k.expose()),
            None => e,
        };
        let resp = tokio::time::timeout(p.idle_timeout, rb.send())
            .await
            .map_err(|_| ModelError::new(ErrorKind::Timeout, "no response from /models"))?
            .map_err(|e| redact(net_error(&e)))?;
        let status = resp.status().as_u16();
        let headers = resp.headers().clone();
        let body = resp.text().await.map_err(|e| redact(net_error(&e)))?;
        if !(200..300).contains(&status) {
            return Err(redact(classify(p, proto, status, &headers, &body)));
        }
        let v: Value = serde_json::from_str(&body).map_err(|e| {
            ModelError::new(ErrorKind::Server, format!("model list is not JSON: {e}"))
        })?;
        if p.siwc {
            return Ok(siwc::parse_catalog(&v));
        }
        Ok(v["data"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|m| m["id"].as_str())
                    .map(|id| CatalogModel {
                        id: id.to_string(),
                        display_name: id.to_string(),
                    })
                    .collect()
            })
            .unwrap_or_default())
    }

    async fn run(&self, req: ChatRequest, tx: &mut mpsc::UnboundedSender<Event>) {
        let prepared = async {
            let (p, model) = self.registry.resolve(&req.model)?;
            let mut req = req.clone();
            p.generation_for(model).apply(&mut req);
            let validator = match &req.response_schema {
                Some(s) => Some(jsonschema::validator_for(s).map_err(|e| {
                    ModelError::new(
                        ErrorKind::InvalidRequest,
                        format!("invalid JSON schema: {e}"),
                    )
                })?),
                None => None,
            };
            let key = self.credential(p).await?;
            let proto = protocol(p.protocol);
            let mut http = proto.build(&req, model, p);
            if p.siwc {
                siwc::apply_policy(&mut http.body);
            }
            let pair = (p.id.clone(), model.to_string());
            // Fields this provider and model rejected before (never ones set through `extra`).
            for fix in self.remembered(&pair) {
                if !req.extra.contains_key(fix.field()) {
                    fix.apply(&mut http.body);
                }
            }
            Ok::<_, ModelError>((p.clone(), req, proto, http, key, validator, pair))
        }
        .await;
        let (p, req, proto, http, key, validator, pair) = match prepared {
            Ok(v) => v,
            Err(e) => {
                let _ = tx.send(Event::Error(e)).await;
                return;
            }
        };
        let Some(deadline) = req.deadline else {
            self.attempts(
                &req,
                &p,
                proto,
                http,
                key.as_ref(),
                validator.as_ref(),
                pair,
                tx,
            )
            .await;
            return;
        };
        let call = self.attempts(
            &req,
            &p,
            proto,
            http,
            key.as_ref(),
            validator.as_ref(),
            pair,
            tx,
        );
        if tokio::time::timeout(deadline, call).await.is_err() {
            // The call was dropped mid-way; nothing terminal was sent yet.
            let _ = tx
                .send(Event::Error(
                    ModelError::new(
                        ErrorKind::Timeout,
                        format!(
                            "no complete answer within the request deadline of {} s",
                            deadline.as_secs_f64()
                        ),
                    )
                    .no_retry(),
                ))
                .await;
        }
    }

    /// Attempts of one call: retries, and one retry per rejected optional field.
    #[allow(clippy::too_many_arguments)]
    async fn attempts(
        &self,
        req: &ChatRequest,
        p: &ProviderConfig,
        proto: &'static dyn Protocol,
        mut http: HttpRequest,
        key: Option<&Secret>,
        validator: Option<&jsonschema::Validator>,
        pair: (String, String),
        tx: &mut mpsc::UnboundedSender<Event>,
    ) {
        let mut attempt = 0;
        // Fields dropped or renamed during this call because the provider rejected them; they
        // are remembered once a request gets past validation.
        let mut pending: Vec<Fix> = Vec::new();
        loop {
            let mut out = Output {
                tx,
                emitted: false,
                text: String::new(),
                validator,
                closed: false,
                guard: Degenerate::default(),
            };
            match self.attempt(req, p, proto, &http, key, &mut out).await {
                None => {
                    self.remember(&pair, &mut pending);
                    return;
                }
                Some(err) => {
                    let err = match key {
                        Some(k) => err.redact(k.expose()),
                        None => err,
                    };
                    if !out.emitted
                        && let Some(fix) = rejected_field(&err, p.protocol, &http.body, &req.extra)
                        && !pending.contains(&fix)
                    {
                        // Retry once at once without the field: the model does not take it.
                        fix.apply(&mut http.body);
                        pending.push(fix);
                        continue;
                    }
                    if err.kind != ErrorKind::InvalidRequest {
                        // The request got past validation without the fields.
                        self.remember(&pair, &mut pending);
                    }
                    if out.emitted || !err.is_retryable() || attempt >= self.retry.max_retries {
                        out.send(Event::Error(err)).await;
                        return;
                    }
                    tokio::time::sleep(self.retry.delay(attempt, &err)).await;
                    attempt += 1;
                }
            }
        }
    }

    fn remembered(&self, pair: &(String, String)) -> Vec<Fix> {
        self.fixes
            .lock()
            .map(|s| s.get(pair).cloned().unwrap_or_default())
            .unwrap_or_default()
    }

    fn remember(&self, pair: &(String, String), pending: &mut Vec<Fix>) {
        if pending.is_empty() {
            return;
        }
        if let Ok(mut s) = self.fixes.lock() {
            let known = s.entry(pair.clone()).or_default();
            for f in pending.drain(..) {
                if !known.contains(&f) {
                    known.push(f);
                }
            }
        }
    }

    /// One HTTP attempt. Returns `Some(err)` when it failed before anything was emitted (the
    /// caller decides about retrying) or when the error still has to be sent; `None` when the
    /// stream was fully delivered (including a terminal error after events).
    async fn attempt(
        &self,
        req: &ChatRequest,
        p: &ProviderConfig,
        proto: &dyn Protocol,
        http: &HttpRequest,
        key: Option<&Secret>,
        out: &mut Output<'_, '_>,
    ) -> Option<ModelError> {
        // Headers come only from the protocol (`common_headers` sets content-type once):
        // `.json()` would add a second `content-type`, which OpenAI's ChatGPT-plan route
        // rejects with 400 "Unsupported content type".
        let body = serde_json::to_vec(&http.body).expect("request body serializes");
        let mut rb = self.http.post(&http.url).body(body);
        for (k, v) in &http.headers {
            rb = rb.header(k, v);
        }
        if let Some(k) = key {
            let (name, value) = proto.auth(k);
            rb = rb.header(name, sensitive(&value));
        }
        let idle = req.idle_timeout.unwrap_or(p.idle_timeout);
        let resp = match tokio::time::timeout(idle, rb.send()).await {
            Err(_) => return Some(idle_timeout(idle)),
            Ok(Err(e)) => return Some(net_error(&e)),
            Ok(Ok(r)) => r,
        };
        let status = resp.status().as_u16();
        if !(200..300).contains(&status) {
            let headers = resp.headers().clone();
            let body = match tokio::time::timeout(idle, resp.text()).await {
                Ok(Ok(b)) => b,
                _ => String::new(),
            };
            return Some(classify(p, proto, status, &headers, &body));
        }
        let mut parser: Box<dyn StreamParser> = proto.parser(req);
        if p.siwc {
            parser = Box::new(siwc::CompletionRequired::new(parser));
        }
        let mut sse = SseParser::new();
        let mut body = resp.bytes_stream();
        loop {
            let events = match tokio::time::timeout(idle, body.next()).await {
                Err(_) => vec![Event::Error(idle_timeout(idle))],
                Ok(Some(Err(e))) => vec![Event::Error(net_error(&e))],
                Ok(Some(Ok(bytes))) => sse
                    .feed(&bytes)
                    .iter()
                    .flat_map(|ev| parser.event(ev))
                    .collect(),
                Ok(None) => {
                    let mut evs: Vec<Event> = sse
                        .finish()
                        .iter()
                        .flat_map(|ev| parser.event(ev))
                        .collect();
                    evs.extend(parser.end());
                    evs
                }
            };
            for ev in events {
                if let Event::Error(e) = ev {
                    return Some(e);
                }
                let terminal = ev.is_terminal();
                out.send(ev).await;
                if terminal || out.closed || out.guard.tripped {
                    return None;
                }
            }
        }
    }
}

/// Where events go; validates structured answers before `Done`.
struct Output<'a, 'b> {
    tx: &'a mut mpsc::UnboundedSender<Event>,
    emitted: bool,
    text: String,
    validator: Option<&'b jsonschema::Validator>,
    closed: bool,
    guard: Degenerate,
}

impl Output<'_, '_> {
    async fn send(&mut self, ev: Event) {
        if let Event::TextDelta(t) = &ev
            && let Some(e) = self.guard.feed(t)
        {
            // Pass the text that tripped the guard on, then end the stream.
            let _ = self.tx.send(Event::TextDelta(t.clone())).await;
            self.emitted = true;
            if self.tx.send(Event::Error(e)).await.is_err() {
                self.closed = true;
            }
            return;
        }
        let ev = match (ev, self.validator) {
            (Event::TextDelta(t), Some(_)) => {
                self.text.push_str(&t);
                Event::TextDelta(t)
            }
            (Event::Done(r), Some(v)) => match check_structured(v, &self.text) {
                Ok(()) => Event::Done(r),
                Err(e) => Event::Error(e),
            },
            (ev, _) => ev,
        };
        self.emitted = true;
        if self.tx.send(ev).await.is_err() {
            self.closed = true;
        }
    }
}

/// Length of a run of one repeated short unit after which a stream is cut (spec:
/// model-providers, "Degenerate output guard").
pub const DEGENERATE_RUN: usize = 200;
/// Longest repeated unit, in characters.
const DEGENERATE_UNIT: usize = 8;

/// Watches streamed text for a model stuck repeating one short unit (`000…`, `ab ab ab …`).
#[derive(Debug, Default)]
struct Degenerate {
    /// The last `DEGENERATE_RUN + DEGENERATE_UNIT` characters.
    tail: std::collections::VecDeque<char>,
    tripped: bool,
}

impl Degenerate {
    /// Add a delta; `Some(error)` once the tail is one unit of up to 8 characters repeated over
    /// at least `DEGENERATE_RUN` characters.
    fn feed(&mut self, delta: &str) -> Option<ModelError> {
        if self.tripped {
            return None;
        }
        let cap = DEGENERATE_RUN + DEGENERATE_UNIT;
        for c in delta.chars() {
            if self.tail.len() == cap {
                self.tail.pop_front();
            }
            self.tail.push_back(c);
            if self.tail.len() == cap && self.repeats() {
                self.tripped = true;
                let unit: String = self.tail.iter().rev().take(DEGENERATE_UNIT).rev().collect();
                return Some(ModelError::new(
                    ErrorKind::DegenerateOutput,
                    format!(
                        "the model repeated the same text for over {DEGENERATE_RUN} characters (`…{}`); the stream was cut",
                        unit.escape_debug()
                    ),
                ));
            }
        }
        None
    }

    /// Whether the last `DEGENERATE_RUN` characters have a period of at most `DEGENERATE_UNIT`.
    fn repeats(&self) -> bool {
        let n = self.tail.len();
        (1..=DEGENERATE_UNIT)
            .any(|p| (n - DEGENERATE_RUN..n).all(|i| self.tail[i] == self.tail[i - p]))
    }
}

fn check_structured(v: &jsonschema::Validator, text: &str) -> Result<(), ModelError> {
    let value: Value = serde_json::from_str(text.trim())
        .map_err(|e| ModelError::invalid_output(format!("answer is not valid JSON: {e}"), text))?;
    let errors: Vec<String> = v.iter_errors(&value).map(|e| e.to_string()).collect();
    if errors.is_empty() {
        Ok(())
    } else {
        Err(ModelError::invalid_output(
            format!("answer does not match the schema: {}", errors.join("; ")),
            text,
        ))
    }
}

fn classify(
    p: &ProviderConfig,
    proto: &dyn Protocol,
    status: u16,
    headers: &reqwest::header::HeaderMap,
    body: &str,
) -> ModelError {
    if p.siwc {
        siwc::classify_http(status, headers, body)
    } else {
        proto.classify(status, headers, body)
    }
}

fn sensitive(value: &str) -> reqwest::header::HeaderValue {
    let mut v = reqwest::header::HeaderValue::from_str(value)
        .unwrap_or_else(|_| reqwest::header::HeaderValue::from_static(""));
    v.set_sensitive(true);
    v
}

fn idle_timeout(idle: Duration) -> ModelError {
    ModelError::new(
        ErrorKind::Timeout,
        format!("no data from the provider for {} s", idle.as_secs_f64()),
    )
}

fn net_error(e: &reqwest::Error) -> ModelError {
    // reqwest error text includes the URL but never headers, so no key can leak here.
    let kind = if e.is_timeout() {
        ErrorKind::Timeout
    } else {
        ErrorKind::Network
    };
    let mut msg = e.to_string();
    let mut src = std::error::Error::source(e);
    while let Some(s) = src {
        msg.push_str(": ");
        msg.push_str(&s.to_string());
        src = s.source();
    }
    ModelError::new(kind, msg)
}
