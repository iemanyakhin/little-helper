//! One-shot loopback callback listener on `127.0.0.1` (path `/auth/callback`).
//!
//! A minimal HTTP/1.1 reader: the browser sends one `GET` with the OAuth result in the query.
//! Other paths (e.g. `/favicon.ico`) get 404 and the listener keeps waiting.

use std::collections::BTreeMap;

use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::{TcpListener, TcpStream};

use super::oauth::{CALLBACK_PATH, query_params};

/// Bind `127.0.0.1:<port>`; when that port is busy, any free port (only the port may vary).
pub async fn bind(port: u16) -> std::io::Result<TcpListener> {
    match TcpListener::bind(("127.0.0.1", port)).await {
        Ok(l) => Ok(l),
        Err(e) if port != 0 && e.kind() == std::io::ErrorKind::AddrInUse => {
            TcpListener::bind(("127.0.0.1", 0)).await
        }
        Err(e) => Err(e),
    }
}

/// The callback URI for a bound listener.
pub fn redirect_uri(l: &TcpListener) -> std::io::Result<String> {
    Ok(format!(
        "http://127.0.0.1:{}{CALLBACK_PATH}",
        l.local_addr()?.port()
    ))
}

/// A received callback request; answer it with [`Callback::respond`].
pub struct Callback {
    stream: TcpStream,
    pub query: BTreeMap<String, String>,
}

/// Wait for the next `GET /auth/callback` request.
pub async fn next_callback(l: &TcpListener) -> std::io::Result<Callback> {
    loop {
        let (mut stream, _) = l.accept().await?;
        let Some(target) = read_target(&mut stream).await else {
            continue;
        };
        let path = target.split('?').next().unwrap_or("");
        if path != CALLBACK_PATH {
            let _ = write_response(&mut stream, "404 Not Found", "Not found").await;
            continue;
        }
        return Ok(Callback {
            query: query_params(&target),
            stream,
        });
    }
}

/// Request target of a `GET` request, or `None` for anything unreadable.
async fn read_target(stream: &mut TcpStream) -> Option<String> {
    let mut buf = Vec::with_capacity(2048);
    let mut chunk = [0u8; 2048];
    let read = async {
        while !buf.windows(4).any(|w| w == b"\r\n\r\n") && buf.len() < 16 * 1024 {
            let n = stream.read(&mut chunk).await.ok()?;
            if n == 0 {
                break;
            }
            buf.extend_from_slice(&chunk[..n]);
        }
        Some(())
    };
    tokio::time::timeout(std::time::Duration::from_secs(10), read)
        .await
        .ok()??;
    let head = String::from_utf8_lossy(&buf);
    let line = head.lines().next()?;
    let mut it = line.split_whitespace();
    (it.next()? == "GET").then_some(())?;
    it.next().map(str::to_string)
}

async fn write_response(stream: &mut TcpStream, status: &str, text: &str) -> std::io::Result<()> {
    let body = format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>Little Helper</title></head>\
         <body style=\"font-family: system-ui, sans-serif; margin: 3em\"><h2>Little Helper</h2>\
         <p>{}</p></body></html>",
        html_escape(text)
    );
    let resp = format!(
        "HTTP/1.1 {status}\r\ncontent-type: text/html; charset=utf-8\r\ncontent-length: {}\r\n\
         cache-control: no-store\r\nconnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(resp.as_bytes()).await?;
    stream.shutdown().await
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

impl Callback {
    /// Answer the browser with a small page and close the connection.
    pub async fn respond(mut self, ok: bool, text: &str) {
        let status = if ok { "200 OK" } else { "400 Bad Request" };
        let _ = write_response(&mut self.stream, status, text).await;
    }
}
