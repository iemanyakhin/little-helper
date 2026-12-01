//! Test harness: an in-process daemon on a free loopback port with `LH_HOME`-style temp dirs and
//! a scripted fake model client the test drives event by event.
#![allow(dead_code)]

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use futures::StreamExt;
use futures::stream::BoxStream;
use lh_models::{ChatRequest, ErrorKind, Event, ModelError, StopReason, Usage};
use lh_proto::{EventKind, EventList, MessagePosted, Thread, ThreadEvent};
use tokio::sync::{Mutex, mpsc};

/// One model call seen by the fake: the request and the sender that feeds its stream.
pub struct Call {
    pub req: ChatRequest,
    pub tx: mpsc::UnboundedSender<Event>,
}

impl Call {
    /// Stream these chunks, usage, and `Done(EndTurn)`.
    pub fn answer(&self, chunks: &[&str]) {
        for c in chunks {
            self.delta(c);
        }
        let _ = self.tx.send(Event::Usage(Usage {
            input_tokens: Some(10),
            output_tokens: Some(2),
        }));
        let _ = self.tx.send(Event::Done(StopReason::EndTurn));
    }

    pub fn delta(&self, t: &str) {
        let _ = self.tx.send(Event::TextDelta(t.to_string()));
    }

    pub fn fail(&self, kind: ErrorKind, msg: &str) {
        let _ = self.tx.send(Event::Error(ModelError::new(kind, msg)));
    }

    /// `(role, text)` of every request message.
    pub fn messages(&self) -> Vec<(String, String)> {
        self.req
            .messages
            .iter()
            .map(|m| {
                let text = m
                    .parts
                    .iter()
                    .filter_map(|p| match p {
                        lh_models::Part::Text(t) => Some(t.as_str()),
                        _ => None,
                    })
                    .collect::<String>();
                (format!("{:?}", m.role).to_lowercase(), text)
            })
            .collect()
    }
}

pub struct FakeModel {
    calls: mpsc::UnboundedSender<Call>,
}

impl lhd::ModelClient for FakeModel {
    fn stream(&self, req: ChatRequest) -> BoxStream<'static, Event> {
        let (tx, rx) = mpsc::unbounded_channel();
        let _ = self.calls.send(Call { req, tx });
        futures::stream::unfold(rx, |mut rx| async move { rx.recv().await.map(|e| (e, rx)) })
            .boxed()
    }
}

pub struct Calls(Mutex<mpsc::UnboundedReceiver<Call>>);

impl Calls {
    /// The next model call (fails the test after 5 s).
    pub async fn next(&self) -> Call {
        tokio::time::timeout(Duration::from_secs(5), self.0.lock().await.recv())
            .await
            .expect("no model call within 5 s")
            .expect("model gone")
    }

    /// Whether a call is already waiting.
    pub async fn pending(&self) -> bool {
        !self.0.lock().await.is_empty()
    }
}

pub fn fake_model() -> (Arc<FakeModel>, Calls) {
    let (tx, rx) = mpsc::unbounded_channel();
    (Arc::new(FakeModel { calls: tx }), Calls(Mutex::new(rx)))
}

pub struct Harness {
    pub home: tempfile::TempDir,
    pub addr: SocketAddr,
    pub token: String,
    pub calls: Calls,
    pub http: reqwest::Client,
}

impl Harness {
    pub fn data(&self) -> PathBuf {
        self.home.path().join("data")
    }

    pub fn config(&self) -> PathBuf {
        self.home.path().join("config")
    }

    pub fn url(&self, path: &str) -> String {
        format!("http://{}{path}", self.addr)
    }

    pub fn get(&self, path: &str) -> reqwest::RequestBuilder {
        self.http.get(self.url(path)).bearer_auth(&self.token)
    }

    pub fn post(&self, path: &str) -> reqwest::RequestBuilder {
        self.http.post(self.url(path)).bearer_auth(&self.token)
    }

    pub async fn create(&self) -> Thread {
        let r = self.post("/v1/threads").send().await.unwrap();
        assert_eq!(r.status(), 201);
        r.json().await.unwrap()
    }

    pub async fn say(&self, thread: &str, text: &str, model: Option<&str>) -> u64 {
        let mut body = serde_json::json!({ "text": text });
        if let Some(m) = model {
            body["model"] = m.into();
        }
        let r = self
            .post(&format!("/v1/threads/{thread}/messages"))
            .json(&body)
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 202, "{}", r.text().await.unwrap_or_default());
        r.json::<MessagePosted>().await.unwrap().seq
    }

    pub async fn events(&self, thread: &str) -> Vec<ThreadEvent> {
        self.get(&format!("/v1/threads/{thread}/events"))
            .send()
            .await
            .unwrap()
            .json::<EventList>()
            .await
            .unwrap()
            .events
    }

    pub async fn thread(&self, id: &str) -> Thread {
        self.get(&format!("/v1/threads/{id}"))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap()
    }

    /// Poll the journal until its last event matches `pred` and the thread is idle.
    pub async fn wait_until(
        &self,
        thread: &str,
        pred: impl Fn(&EventKind) -> bool,
    ) -> Vec<ThreadEvent> {
        for _ in 0..250 {
            let evs = self.events(thread).await;
            if evs.last().is_some_and(|e| pred(&e.kind))
                && self.thread(thread).await.status == lh_proto::ThreadStatus::Idle
            {
                return evs;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!(
            "journal never reached the expected state: {:#?}",
            self.events(thread).await
        );
    }
}

pub fn types(evs: &[ThreadEvent]) -> Vec<&'static str> {
    evs.iter().map(|e| e.kind.type_name()).collect()
}

pub fn is_end(k: &EventKind) -> bool {
    matches!(
        k,
        EventKind::TurnFinished { .. }
            | EventKind::TurnFailed { .. }
            | EventKind::TurnStopped { .. }
    )
}

/// Start a daemon over a fresh temp home.
pub async fn start() -> Harness {
    let home = tempfile::tempdir().unwrap();
    start_in(home).await
}

pub async fn start_in(home: tempfile::TempDir) -> Harness {
    lh_models::init_tls();
    let (model, calls) = fake_model();
    let d = lhd::Daemon::open(lhd::Options::new(
        home.path().join("data"),
        home.path().join("config"),
        model,
    ))
    .unwrap();
    let listener = lhd::bind("127.0.0.1:0".parse().unwrap()).await.unwrap();
    let addr = listener.local_addr().unwrap();
    let token = d.token().to_string();
    tokio::spawn(lhd::serve(listener, d.router(), std::future::pending()));
    Harness {
        home,
        addr,
        token,
        calls,
        http: reqwest::Client::new(),
    }
}

/// A server-sent events reader over a reqwest response.
pub struct SseReader {
    stream: BoxStream<'static, reqwest::Result<axum::body::Bytes>>,
    parser: lh_models::sse::SseParser,
    queue: std::collections::VecDeque<lh_models::sse::SseEvent>,
}

impl SseReader {
    pub async fn open(h: &Harness, thread: &str, after: u64) -> SseReader {
        let r = h
            .get(&format!("/v1/threads/{thread}/stream?after={after}"))
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 200);
        assert!(
            r.headers()["content-type"]
                .to_str()
                .unwrap()
                .starts_with("text/event-stream")
        );
        SseReader {
            stream: r.bytes_stream().boxed(),
            parser: lh_models::sse::SseParser::new(),
            queue: Default::default(),
        }
    }

    /// Next event as `(event name, data)`; fails the test after 5 s.
    pub async fn next(&mut self) -> (String, String) {
        loop {
            if let Some(e) = self.queue.pop_front() {
                return (e.event, e.data);
            }
            let chunk = tokio::time::timeout(Duration::from_secs(5), self.stream.next())
                .await
                .expect("no SSE event within 5 s")
                .expect("SSE stream ended")
                .unwrap();
            self.queue.extend(self.parser.feed(&chunk));
        }
    }

    /// Next committed event.
    pub async fn committed(&mut self) -> ThreadEvent {
        loop {
            let (name, data) = self.next().await;
            if name != lh_proto::TEXT_DELTA {
                return serde_json::from_str(&data).unwrap();
            }
        }
    }
}
