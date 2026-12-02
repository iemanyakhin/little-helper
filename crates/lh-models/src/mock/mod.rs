//! Scripted HTTP mock server for offline tests (feature `mock`). Never used in production.
//!
//! Each incoming request takes the next [`Reply`]; when the script is exhausted the last reply
//! repeats. Every request is recorded (method, path, headers, body) for assertions.

pub mod oauth;

use std::convert::Infallible;
use std::net::SocketAddr;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::body::{Body, Bytes};
use axum::http::{HeaderMap, Method, StatusCode, Uri};
use axum::response::Response;
use futures::StreamExt;

/// What the server does with one request.
#[derive(Debug, Clone)]
pub enum Reply {
    /// `200 text/event-stream`, body sent chunk by chunk.
    Sse(Vec<String>),
    /// Any status with a JSON (or other) body and extra headers.
    Status {
        status: u16,
        headers: Vec<(String, String)>,
        body: String,
    },
    /// Send these SSE chunks, then abort the connection.
    DropAfter(Vec<String>),
    /// Send these SSE chunks, then keep the connection open without sending anything.
    StallAfter(Vec<String>),
    /// Accept the request and never answer.
    Hang,
    /// Send `head`, then `repeat` again and again every `gap`, never ending the stream (a slow
    /// or looping model).
    Trickle {
        head: Vec<String>,
        repeat: String,
        gap: Duration,
    },
}

impl Reply {
    /// SSE fixture text, one chunk per event (split after each blank line).
    pub fn sse(text: &str) -> Reply {
        Reply::Sse(split_events(text))
    }

    /// Load an SSE fixture file.
    pub fn sse_file(path: &Path) -> Reply {
        let text = std::fs::read_to_string(path)
            .unwrap_or_else(|e| panic!("fixture {}: {e}", path.display()));
        Reply::sse(&text)
    }

    pub fn status(status: u16, body: &str) -> Reply {
        Reply::Status {
            status,
            headers: vec![],
            body: body.to_string(),
        }
    }

    pub fn with_header(self, name: &str, value: &str) -> Reply {
        match self {
            Reply::Status {
                status,
                mut headers,
                body,
            } => {
                headers.push((name.to_string(), value.to_string()));
                Reply::Status {
                    status,
                    headers,
                    body,
                }
            }
            other => other,
        }
    }
}

/// Split SSE text into per-event chunks, keeping the separators.
pub fn split_events(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for line in text.split_inclusive('\n') {
        cur.push_str(line);
        if line.trim_end_matches(['\r', '\n']).is_empty() {
            out.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// One request as the server saw it.
#[derive(Debug, Clone)]
pub struct Recorded {
    pub method: String,
    pub path: String,
    pub headers: Vec<(String, String)>,
    pub body: String,
}

impl Recorded {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    pub fn json(&self) -> serde_json::Value {
        serde_json::from_str(&self.body).expect("request body is JSON")
    }
}

#[derive(Default)]
struct State {
    script: Vec<Reply>,
    next: usize,
    requests: Vec<Recorded>,
}

pub struct MockServer {
    pub addr: SocketAddr,
    state: Arc<Mutex<State>>,
}

impl MockServer {
    /// Start on a free loopback port in the current tokio runtime.
    pub async fn start(script: Vec<Reply>) -> MockServer {
        let state = Arc::new(Mutex::new(State {
            script,
            ..State::default()
        }));
        let s = state.clone();
        let app = axum::Router::new().fallback(
            move |method: Method, uri: Uri, headers: HeaderMap, body: Bytes| {
                let s = s.clone();
                async move { handle(s, method, uri, headers, body).await }
            },
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind mock");
        let addr = listener.local_addr().expect("addr");
        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        MockServer { addr, state }
    }

    /// Base URL, e.g. `http://127.0.0.1:1234`.
    pub fn url(&self) -> String {
        format!("http://{}", self.addr)
    }

    pub fn requests(&self) -> Vec<Recorded> {
        self.state.lock().expect("mock state").requests.clone()
    }
}

async fn handle(
    state: Arc<Mutex<State>>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let reply = {
        let mut s = state.lock().expect("mock state");
        s.requests.push(Recorded {
            method: method.to_string(),
            path: uri.path().to_string(),
            headers: headers
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_str().unwrap_or("").to_string()))
                .collect(),
            body: String::from_utf8_lossy(&body).to_string(),
        });
        let i = s.next.min(s.script.len().saturating_sub(1));
        s.next += 1;
        s.script.get(i).cloned()
    };
    let sse = |body: Body| {
        Response::builder()
            .status(200)
            .header("content-type", "text/event-stream")
            .body(body)
            .expect("response")
    };
    match reply {
        None => Response::builder()
            .status(StatusCode::INTERNAL_SERVER_ERROR)
            .body(Body::from("no scripted reply"))
            .expect("response"),
        Some(Reply::Sse(chunks)) => {
            let stream = futures::stream::iter(chunks).then(|c| async move {
                // A small gap so the client sees separate reads.
                tokio::time::sleep(Duration::from_millis(2)).await;
                Ok::<_, Infallible>(Bytes::from(c))
            });
            sse(Body::from_stream(stream))
        }
        Some(Reply::DropAfter(chunks)) => {
            let stream = futures::stream::iter(chunks)
                .map(|c| Ok::<_, std::io::Error>(Bytes::from(c)))
                .chain(futures::stream::once(async {
                    tokio::time::sleep(Duration::from_millis(20)).await;
                    Err(std::io::Error::other("mock: connection dropped"))
                }));
            sse(Body::from_stream(stream))
        }
        Some(Reply::StallAfter(chunks)) => {
            let stream = futures::stream::iter(chunks)
                .map(|c| Ok::<_, Infallible>(Bytes::from(c)))
                .chain(futures::stream::pending());
            sse(Body::from_stream(stream))
        }
        Some(Reply::Status {
            status,
            headers,
            body,
        }) => {
            let mut b = Response::builder()
                .status(status)
                .header("content-type", "application/json");
            for (k, v) in headers {
                b = b.header(k, v);
            }
            b.body(Body::from(body)).expect("response")
        }
        Some(Reply::Trickle { head, repeat, gap }) => {
            let tail = futures::stream::repeat(repeat).then(move |c| async move {
                tokio::time::sleep(gap).await;
                c
            });
            let stream = futures::stream::iter(head)
                .chain(tail)
                .map(|c| Ok::<_, Infallible>(Bytes::from(c)));
            sse(Body::from_stream(stream))
        }
        Some(Reply::Hang) => {
            futures::future::pending::<()>().await;
            unreachable!()
        }
    }
}
