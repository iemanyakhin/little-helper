//! MCP client HTTP API (change add-mcp-client; spec: mcp-client):
//!
//! - `GET /v1/mcp/servers[?workspace=]` — configured servers with state
//! - `POST /v1/mcp/servers` — add (`NewMcpServer`), then connect; 201
//! - `DELETE /v1/mcp/servers/{name}[?workspace=]` — remove from the file
//! - `GET /v1/mcp/servers/{name}/tools[?workspace=]` — connect and list tools with risk

use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get};
use axum::{Json, Router};
use lh_proto::ApiError;
use lh_proto::mcp::NewMcpServer;
use serde::Deserialize;

use crate::mcp_client::{McpClients, McpError};

pub fn routes() -> Router<Arc<McpClients>> {
    Router::new()
        .route("/v1/mcp/servers", get(list).post(add))
        .route("/v1/mcp/servers/{name}", delete(remove))
        .route("/v1/mcp/servers/{name}/tools", get(tools))
}

#[derive(Deserialize)]
struct Scope {
    workspace: Option<String>,
}

fn error(e: McpError) -> Response {
    let status = match &e {
        McpError::Invalid(_) => StatusCode::BAD_REQUEST,
        McpError::NotFound(_) => StatusCode::NOT_FOUND,
        McpError::Conflict(_) => StatusCode::CONFLICT,
        McpError::Unavailable(_) => StatusCode::BAD_GATEWAY,
        McpError::Internal(m) => {
            tracing::error!("mcp: {m}");
            StatusCode::INTERNAL_SERVER_ERROR
        }
    };
    (status, Json(ApiError::new(e.code(), e.to_string()))).into_response()
}

fn reply<T: serde::Serialize>(r: Result<T, McpError>) -> Response {
    match r {
        Ok(v) => Json(v).into_response(),
        Err(e) => error(e),
    }
}

async fn list(State(m): State<Arc<McpClients>>, Query(q): Query<Scope>) -> Response {
    reply(m.list(q.workspace.as_deref()).await)
}

async fn add(State(m): State<Arc<McpClients>>, body: Bytes) -> Response {
    let req: NewMcpServer = match serde_json::from_slice(&body) {
        Ok(r) => r,
        Err(e) => return error(McpError::Invalid(format!("invalid body: {e}"))),
    };
    match m.add(req).await {
        Ok(v) => (StatusCode::CREATED, Json(v)).into_response(),
        Err(e) => error(e),
    }
}

async fn remove(
    State(m): State<Arc<McpClients>>,
    Path(name): Path<String>,
    Query(q): Query<Scope>,
) -> Response {
    reply(m.remove(&name, q.workspace.as_deref()).await)
}

async fn tools(
    State(m): State<Arc<McpClients>>,
    Path(name): Path<String>,
    Query(q): Query<Scope>,
) -> Response {
    reply(m.tools(&name, q.workspace.as_deref()).await)
}
