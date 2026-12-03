//! A mock Telegram Bot API (`getMe`, `getUpdates` with long polling, `sendMessage`,
//! `editMessageText`, `editMessageReplyMarkup`, `answerCallbackQuery`, `sendChatAction`,
//! `getFile` with file downloads, multipart `sendVoice`) on a free loopback port, shared by the
//! lhd and lh-cli Telegram tests.
#![allow(dead_code)]

use std::collections::HashMap;
use std::sync::atomic::{AtomicI64, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::{Value, json};

pub const TOKEN: &str = "123456:TEST-token-never-logged";

/// One request the mock received.
#[derive(Debug, Clone)]
pub struct Req {
    pub at: Instant,
    pub method: String,
    pub body: Value,
}

pub struct MockState {
    pub token: String,
    pub username: String,
    updates: Mutex<Vec<Value>>,
    next_update: AtomicI64,
    next_message: AtomicI64,
    pub requests: Mutex<Vec<Req>>,
    /// `getUpdates` calls to fail with 500 before answering normally.
    pub fail: AtomicU32,
    /// `sendMessage` calls with MarkdownV2 to refuse as bad markup.
    pub reject_markup: AtomicU32,
    /// Files served by `getFile` and `/file/bot<token>/<path>`, by file id.
    pub files: Mutex<HashMap<String, Vec<u8>>>,
    /// File downloads served (file ids).
    pub downloads: Mutex<Vec<String>>,
    /// `sendVoice` uploads.
    pub voices: Mutex<Vec<VoiceUpload>>,
}

/// One `sendVoice` upload (multipart form).
#[derive(Debug, Clone)]
pub struct VoiceUpload {
    /// Text fields of the form.
    pub fields: HashMap<String, String>,
    /// The `voice` file and its content type.
    pub file: Vec<u8>,
    pub file_type: String,
}

/// Parse a `multipart/form-data` body: text fields and the one file part.
fn parse_multipart(content_type: &str, body: &[u8]) -> Option<VoiceUpload> {
    let boundary = content_type.split("boundary=").nth(1)?.trim_matches('"');
    let delim = format!("--{boundary}").into_bytes();
    let mut up = VoiceUpload {
        fields: HashMap::new(),
        file: vec![],
        file_type: String::new(),
    };
    let find = |hay: &[u8], needle: &[u8], from: usize| {
        hay[from..]
            .windows(needle.len())
            .position(|w| w == needle)
            .map(|p| p + from)
    };
    let mut at = find(body, &delim, 0)? + delim.len();
    while let Some(next) = find(body, &delim, at) {
        let part = &body[at..next];
        let part = part.strip_prefix(b"\r\n").unwrap_or(part);
        let part = part.strip_suffix(b"\r\n").unwrap_or(part);
        let split = find(part, b"\r\n\r\n", 0)?;
        let head = String::from_utf8_lossy(&part[..split]).to_string();
        let data = &part[split + 4..];
        let name = head.split("name=\"").nth(1)?.split('"').next()?.to_string();
        if head.contains("filename=") {
            up.file = data.to_vec();
            up.file_type = head
                .lines()
                .find_map(|l| {
                    l.strip_prefix("content-type: ")
                        .or(l.strip_prefix("Content-Type: "))
                })
                .unwrap_or("")
                .trim()
                .to_string();
        } else {
            up.fields
                .insert(name, String::from_utf8_lossy(data).to_string());
        }
        at = next + delim.len();
    }
    Some(up)
}

async fn send_voice(
    State(s): State<Arc<MockState>>,
    Path(bot): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let ct = headers
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    let Some(up) = parse_multipart(&ct, &body) else {
        return err(StatusCode::BAD_REQUEST, "Bad Request: not a multipart form");
    };
    s.requests.lock().unwrap().push(Req {
        at: Instant::now(),
        method: "sendVoice".into(),
        body: json!({
            "chat_id": up.fields.get("chat_id").and_then(|c| c.parse::<i64>().ok()),
            "fields": up.fields,
            "bytes": up.file.len(),
        }),
    });
    if bot != format!("bot{}", s.token) {
        return err(StatusCode::UNAUTHORIZED, "Unauthorized");
    }
    if up.file.is_empty() {
        return err(
            StatusCode::BAD_REQUEST,
            "Bad Request: there is no voice in the request",
        );
    }
    s.voices.lock().unwrap().push(up);
    let id = s.next_message.fetch_add(1, Ordering::SeqCst);
    Json(json!({"ok": true, "result": {"message_id": id, "voice": {"file_id": "v"}}}))
        .into_response()
}

async fn download(
    State(s): State<Arc<MockState>>,
    Path((bot, path)): Path<(String, String)>,
) -> Response {
    if bot != format!("bot{}", s.token) {
        return err(StatusCode::UNAUTHORIZED, "Unauthorized");
    }
    let id = path
        .trim_start_matches("voice/")
        .trim_end_matches(".oga")
        .to_string();
    let file = s.files.lock().unwrap().get(&id).cloned();
    match file {
        Some(b) => {
            s.downloads.lock().unwrap().push(id);
            b.into_response()
        }
        None => err(StatusCode::NOT_FOUND, "Not Found"),
    }
}

#[derive(Clone)]
pub struct Mock {
    pub url: String,
    pub state: Arc<MockState>,
}

fn err(status: StatusCode, description: &str) -> Response {
    (
        status,
        Json(json!({"ok": false, "error_code": status.as_u16(), "description": description})),
    )
        .into_response()
}

async fn handle(
    State(s): State<Arc<MockState>>,
    Path((bot, method)): Path<(String, String)>,
    body: Option<Json<Value>>,
) -> Response {
    let body = body.map(|Json(v)| v).unwrap_or(json!({}));
    s.requests.lock().unwrap().push(Req {
        at: Instant::now(),
        method: method.clone(),
        body: body.clone(),
    });
    if bot != format!("bot{}", s.token) {
        return err(StatusCode::UNAUTHORIZED, "Unauthorized");
    }
    match method.as_str() {
        "getMe" => Json(json!({"ok": true, "result": {"id": 42, "is_bot": true, "first_name": "LH", "username": s.username}})).into_response(),
        "getUpdates" => {
            if s
                .fail
                .try_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1))
                .is_ok()
            {
                return err(StatusCode::INTERNAL_SERVER_ERROR, "Internal Server Error");
            }
            let offset = body["offset"].as_i64().unwrap_or(0);
            let timeout = body["timeout"].as_u64().unwrap_or(0);
            let deadline = Instant::now() + Duration::from_secs(timeout);
            loop {
                let got: Vec<Value> = {
                    let mut u = s.updates.lock().unwrap();
                    // an offset confirms every earlier update
                    u.retain(|x| x["update_id"].as_i64().unwrap_or(0) >= offset);
                    u.clone()
                };
                if !got.is_empty() || Instant::now() >= deadline {
                    return Json(json!({"ok": true, "result": got})).into_response();
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        }
        "sendMessage" => {
            if body["parse_mode"] == "MarkdownV2"
                && s
                    .reject_markup
                    .try_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1))
                    .is_ok()
            {
                return err(
                    StatusCode::BAD_REQUEST,
                    "Bad Request: can't parse entities: character '.' is reserved",
                );
            }
            let text = body["text"].as_str().unwrap_or("");
            if text.is_empty() || text.encode_utf16().count() > 4096 {
                return err(StatusCode::BAD_REQUEST, "Bad Request: message text is empty or too long");
            }
            let id = s.next_message.fetch_add(1, Ordering::SeqCst);
            Json(json!({"ok": true, "result": {"message_id": id, "chat": {"id": body["chat_id"]}, "text": text}})).into_response()
        }
        "editMessageText" => {
            if body["parse_mode"] == "MarkdownV2"
                && s
                    .reject_markup
                    .try_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1))
                    .is_ok()
            {
                return err(
                    StatusCode::BAD_REQUEST,
                    "Bad Request: can't parse entities: character '.' is reserved",
                );
            }
            let text = body["text"].as_str().unwrap_or("");
            if text.is_empty() || text.encode_utf16().count() > 4096 {
                return err(StatusCode::BAD_REQUEST, "Bad Request: message text is empty or too long");
            }
            Json(json!({"ok": true, "result": {"message_id": body["message_id"], "text": text}})).into_response()
        }
        "getFile" => {
            let id = body["file_id"].as_str().unwrap_or("").to_string();
            match s.files.lock().unwrap().get(&id) {
                Some(b) => Json(json!({"ok": true, "result": {"file_id": id, "file_size": b.len(), "file_path": format!("voice/{id}.oga")}})).into_response(),
                None => err(StatusCode::BAD_REQUEST, "Bad Request: invalid file_id"),
            }
        }
        "editMessageReplyMarkup" => Json(json!({"ok": true, "result": true})).into_response(),
        "answerCallbackQuery" | "sendChatAction" | "setMyCommands" => Json(json!({"ok": true, "result": true})).into_response(),
        _ => err(StatusCode::NOT_FOUND, "Not Found"),
    }
}

impl Mock {
    pub async fn start(username: &str) -> Mock {
        let state = Arc::new(MockState {
            token: TOKEN.into(),
            username: username.into(),
            updates: Mutex::new(vec![]),
            next_update: AtomicI64::new(1),
            next_message: AtomicI64::new(1000),
            requests: Mutex::new(vec![]),
            fail: AtomicU32::new(0),
            reject_markup: AtomicU32::new(0),
            files: Mutex::new(HashMap::new()),
            downloads: Mutex::new(vec![]),
            voices: Mutex::new(vec![]),
        });
        let app = Router::new()
            .route("/{bot}/sendVoice", post(send_voice))
            .route("/file/{bot}/{*path}", get(download))
            .route("/{bot}/{method}", post(handle))
            .with_state(state.clone());
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
        Mock { url, state }
    }

    /// Queue a text message from a private chat (user id = chat id); its update id.
    pub fn push_text(&self, chat: i64, text: &str) -> i64 {
        let id = self.state.next_update.fetch_add(1, Ordering::SeqCst);
        self.push(json!({
            "update_id": id,
            "message": {
                "message_id": id * 10,
                "date": 0,
                "chat": {"id": chat, "type": "private", "first_name": "Owner"},
                "from": {"id": chat, "is_bot": false, "first_name": "Owner", "username": format!("user{chat}")},
                "text": text,
            }
        }));
        id
    }

    /// Queue a voice note from `chat` whose file (`audio`) the mock serves; its update id.
    pub fn push_voice(&self, chat: i64, audio: Vec<u8>, seconds: u64) -> i64 {
        let id = self.state.next_update.fetch_add(1, Ordering::SeqCst);
        let file_id = format!("voice{id}");
        let size = audio.len();
        self.state
            .files
            .lock()
            .unwrap()
            .insert(file_id.clone(), audio);
        self.push(json!({
            "update_id": id,
            "message": {
                "message_id": id * 10,
                "date": 0,
                "chat": {"id": chat, "type": "private", "first_name": "Owner"},
                "from": {"id": chat, "is_bot": false, "first_name": "Owner"},
                "voice": {"file_id": file_id, "file_unique_id": "u", "duration": seconds, "mime_type": "audio/ogg", "file_size": size},
            }
        }));
        id
    }

    /// Queue a message without text (a photo).
    pub fn push_photo(&self, chat: i64) -> i64 {
        let id = self.state.next_update.fetch_add(1, Ordering::SeqCst);
        self.push(json!({
            "update_id": id,
            "message": {
                "message_id": id * 10,
                "date": 0,
                "chat": {"id": chat, "type": "private"},
                "photo": [{"file_id": "x", "width": 1, "height": 1}],
            }
        }));
        id
    }

    /// Queue a press on an inline keyboard button of `message_id` in `chat`, by user `from`.
    pub fn push_callback(&self, chat: i64, from: i64, message_id: i64, data: &str) -> i64 {
        let id = self.state.next_update.fetch_add(1, Ordering::SeqCst);
        self.push(json!({
            "update_id": id,
            "callback_query": {
                "id": format!("cb{id}"),
                "from": {"id": from, "is_bot": false, "first_name": "Someone"},
                "chat_instance": "x",
                "message": {
                    "message_id": message_id,
                    "date": 0,
                    "chat": {"id": chat, "type": "private"},
                    "text": "approval",
                },
                "data": data,
            }
        }));
        id
    }

    /// `editMessageText` bodies for `chat`.
    pub fn edits_of(&self, chat: i64) -> Vec<Req> {
        self.calls("editMessageText")
            .into_iter()
            .filter(|r| r.body["chat_id"] == chat)
            .collect()
    }

    pub fn push(&self, update: Value) {
        self.state.updates.lock().unwrap().push(update);
    }

    /// Make the next update ids start at `n`.
    pub fn set_next_update(&self, n: i64) {
        self.state.next_update.store(n, Ordering::SeqCst);
    }

    pub fn calls(&self, method: &str) -> Vec<Req> {
        self.state
            .requests
            .lock()
            .unwrap()
            .iter()
            .filter(|r| r.method == method)
            .cloned()
            .collect()
    }

    /// `sendMessage` bodies to `chat`.
    pub fn sent_to(&self, chat: i64) -> Vec<Value> {
        self.calls("sendMessage")
            .into_iter()
            .filter(|r| r.body["chat_id"] == chat)
            .map(|r| r.body)
            .collect()
    }

    /// Wait until `chat` got at least `n` messages (at most `within`).
    pub async fn wait_sent(&self, chat: i64, n: usize, within: Duration) -> Vec<Req> {
        let end = Instant::now() + within;
        loop {
            let got: Vec<Req> = self
                .calls("sendMessage")
                .into_iter()
                .filter(|r| r.body["chat_id"] == chat)
                .collect();
            if got.len() >= n || Instant::now() >= end {
                return got;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }

    /// Wait until `getUpdates` was called at least `n` times.
    pub async fn wait_polls(&self, n: usize, within: Duration) -> Vec<Req> {
        let end = Instant::now() + within;
        loop {
            let got = self.calls("getUpdates");
            if got.len() >= n || Instant::now() >= end {
                return got;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }
}
