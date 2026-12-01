//! Hearth daemon library: HTTP API router and server startup (spec: daemon-health).

use std::net::SocketAddr;
use std::time::Instant;

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use hearth_proto::{API_VERSION, ApiError, Health};
use tokio::net::TcpListener;

#[derive(Clone)]
struct AppState {
    started: Instant,
}

/// Build the HTTP router.
pub fn router() -> Router {
    Router::new()
        .route("/v1/health", get(health))
        .fallback(not_found)
        .with_state(AppState {
            started: Instant::now(),
        })
}

async fn health(State(s): State<AppState>) -> Json<Health> {
    Json(Health {
        status: "ok".into(),
        version: hearth_core::VERSION.into(),
        api: API_VERSION,
        os: hearth_core::os_name().into(),
        uptime_s: s.started.elapsed().as_secs(),
    })
}

async fn not_found() -> Response {
    (
        StatusCode::NOT_FOUND,
        Json(ApiError::new("not_found", "unknown route")),
    )
        .into_response()
}

/// Parse and validate the listen address. Only loopback is allowed until remote access has auth.
pub fn parse_listen(s: &str) -> anyhow::Result<SocketAddr> {
    let addr: SocketAddr = s
        .parse()
        .map_err(|e| anyhow::anyhow!("invalid listen address '{s}': {e} (expected ip:port)"))?;
    if !addr.ip().is_loopback() {
        anyhow::bail!(
            "refusing to listen on {addr}: remote access requires authentication, \
             which is not available yet; use 127.0.0.1"
        );
    }
    Ok(addr)
}

/// Bind the listener, with an error that names the address.
pub async fn bind(addr: SocketAddr) -> anyhow::Result<TcpListener> {
    TcpListener::bind(addr)
        .await
        .map_err(|e| anyhow::anyhow!("cannot listen on {addr}: {e}"))
}

/// Serve the API on an already bound listener until `shutdown` resolves.
pub async fn serve(
    listener: TcpListener,
    shutdown: impl std::future::Future<Output = ()> + Send + 'static,
) -> anyhow::Result<()> {
    axum::serve(listener, router())
        .with_graceful_shutdown(shutdown)
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loopback_accepted() {
        assert!(parse_listen("127.0.0.1:38470").is_ok());
        assert!(parse_listen("[::1]:38470").is_ok());
    }

    #[test]
    fn non_loopback_refused() {
        let e = parse_listen("0.0.0.0:38470").unwrap_err().to_string();
        assert!(e.contains("authentication"), "{e}");
    }

    #[test]
    fn garbage_refused() {
        assert!(parse_listen("localhost").is_err());
    }
}
