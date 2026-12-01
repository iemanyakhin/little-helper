//! Local API authentication (spec: daemon-auth; design §7).
//!
//! A random bearer token in `<data>/api-token` (0600), required on every route except
//! `GET /v1/health`; requests with a browser `Origin` outside the allow-list are rejected first.

use std::path::Path;
use std::sync::Arc;

use axum::Json;
use axum::extract::{Request, State};
use axum::http::{HeaderMap, Method, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use lh_proto::ApiError;
use ring::rand::SecureRandom;

/// Token entropy in bytes (rendered as hex, twice as many characters).
pub const TOKEN_BYTES: usize = 32;

/// Origins allowed to call the API: only the desktop app's webview.
pub const ALLOWED_ORIGINS: &[&str] = &["tauri://localhost"];

fn generate() -> anyhow::Result<String> {
    let mut b = [0u8; TOKEN_BYTES];
    ring::rand::SystemRandom::new()
        .fill(&mut b)
        .map_err(|_| anyhow::anyhow!("no system randomness for the API token"))?;
    Ok(b.iter().map(|x| format!("{x:02x}")).collect())
}

fn valid(t: &str) -> bool {
    t.len() >= TOKEN_BYTES * 2 && t.bytes().all(|c| c.is_ascii_hexdigit())
}

/// Load the token from `<data_dir>/api-token`, creating it on first start.
pub fn load_or_create(data_dir: &Path) -> anyhow::Result<String> {
    let path = data_dir.join(lh_proto::API_TOKEN_FILE);
    match std::fs::read_to_string(&path) {
        Ok(t) if valid(t.trim()) => {
            lh_platform::fs::make_private(&path)
                .map_err(|e| anyhow::anyhow!("cannot restrict {}: {e}", path.display()))?;
            return Ok(t.trim().to_string());
        }
        Ok(_) => tracing::warn!(path = %path.display(), "API token file is invalid; replacing it"),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => anyhow::bail!("cannot read {}: {e}", path.display()),
    }
    let t = generate()?;
    lh_platform::fs::write_private(&path, t.as_bytes())
        .map_err(|e| anyhow::anyhow!("cannot write {}: {e}", path.display()))?;
    Ok(t)
}

/// Equality whose time does not depend on where the inputs differ.
pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn deny(status: StatusCode, code: &str, message: &str) -> Response {
    (status, Json(ApiError::new(code, message))).into_response()
}

fn bearer(headers: &HeaderMap) -> Option<&str> {
    let v = headers.get(header::AUTHORIZATION)?.to_str().ok()?;
    let (scheme, token) = v.split_once(' ')?;
    scheme.eq_ignore_ascii_case("bearer").then(|| token.trim())
}

/// Axum middleware: origin check, then bearer token (health exempt).
pub async fn middleware(State(token): State<Arc<str>>, req: Request, next: Next) -> Response {
    if let Some(origin) = req.headers().get(header::ORIGIN) {
        let ok = origin.to_str().is_ok_and(|o| ALLOWED_ORIGINS.contains(&o));
        if !ok {
            return deny(
                StatusCode::FORBIDDEN,
                "forbidden_origin",
                "requests from this origin are not allowed",
            );
        }
    }
    let open = req.method() == Method::GET && req.uri().path() == "/v1/health";
    if !open {
        let ok =
            bearer(req.headers()).is_some_and(|t| constant_time_eq(t.as_bytes(), token.as_bytes()));
        if !ok {
            return deny(
                StatusCode::UNAUTHORIZED,
                "unauthorized",
                "missing or wrong API token (Authorization: Bearer <token from the api-token file>)",
            );
        }
    }
    next.run(req).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_created_once_and_reused() {
        let t = tempfile::tempdir().unwrap();
        let a = load_or_create(t.path()).unwrap();
        assert_eq!(a.len(), TOKEN_BYTES * 2);
        assert_eq!(load_or_create(t.path()).unwrap(), a);
    }

    #[test]
    fn invalid_token_file_is_replaced() {
        let t = tempfile::tempdir().unwrap();
        std::fs::write(t.path().join(lh_proto::API_TOKEN_FILE), "short").unwrap();
        assert!(valid(&load_or_create(t.path()).unwrap()));
    }

    #[test]
    fn constant_time_compare() {
        assert!(constant_time_eq(b"abc", b"abc"));
        assert!(!constant_time_eq(b"abc", b"abd"));
        assert!(!constant_time_eq(b"abc", b"ab"));
    }

    #[test]
    fn bearer_parsing() {
        let mut h = HeaderMap::new();
        h.insert(header::AUTHORIZATION, "Bearer xyz".parse().unwrap());
        assert_eq!(bearer(&h), Some("xyz"));
        h.insert(header::AUTHORIZATION, "Basic xyz".parse().unwrap());
        assert_eq!(bearer(&h), None);
    }
}
