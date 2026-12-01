//! Insights HTTP API (spec: daemon-insights; agent-loop "Revoking a thread-wide approval"):
//!
//! - `GET /v1/usage?days=` — tokens and cost per model and per local day
//! - `GET /v1/activity?limit=` — recent turns of all threads
//! - `GET /v1/permissions` — tools with their approval rule, thread-wide approvals in force
//! - `POST /v1/threads/{id}/grants/{tool}/revoke` — revoke an `allow_thread`

use std::sync::Arc;

use axum::extract::rejection::QueryRejection;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use lh_proto::{ApiError, GrantRevoked};
use serde::Deserialize;

use crate::insights::{self, ACTIVITY_DEFAULT, USAGE_DAYS_DEFAULT, USAGE_DAYS_MAX};
use crate::threads::Threads;

pub fn routes() -> Router<Arc<Threads>> {
    Router::new()
        .route("/v1/usage", get(usage))
        .route("/v1/activity", get(activity))
        .route("/v1/permissions", get(permissions))
        .route("/v1/threads/{id}/grants/{tool}/revoke", post(revoke))
}

fn bad(m: impl Into<String>) -> Response {
    (
        StatusCode::BAD_REQUEST,
        Json(ApiError::new("invalid_request", m)),
    )
        .into_response()
}

#[derive(Deserialize)]
struct UsageQuery {
    days: Option<u32>,
}

async fn usage(
    State(t): State<Arc<Threads>>,
    q: Result<Query<UsageQuery>, QueryRejection>,
) -> Response {
    let days = match q {
        Ok(Query(q)) => q.days.unwrap_or(USAGE_DAYS_DEFAULT),
        Err(e) => return bad(e.body_text()),
    };
    if !(1..=USAGE_DAYS_MAX).contains(&days) {
        return bad(format!("`days` must be between 1 and {USAGE_DAYS_MAX}"));
    }
    match insights::usage(&t, days).await {
        Ok(r) => Json(r).into_response(),
        Err(e) => e.into_response(),
    }
}

#[derive(Deserialize)]
struct ActivityQuery {
    limit: Option<usize>,
}

async fn activity(
    State(t): State<Arc<Threads>>,
    q: Result<Query<ActivityQuery>, QueryRejection>,
) -> Response {
    let limit = match q {
        Ok(Query(q)) => q.limit.unwrap_or(ACTIVITY_DEFAULT),
        Err(e) => return bad(e.body_text()),
    };
    match insights::activity(&t, limit).await {
        Ok(r) => Json(r).into_response(),
        Err(e) => e.into_response(),
    }
}

async fn permissions(State(t): State<Arc<Threads>>) -> Response {
    match insights::permissions(&t).await {
        Ok(r) => Json(r).into_response(),
        Err(e) => e.into_response(),
    }
}

async fn revoke(
    State(t): State<Arc<Threads>>,
    Path((id, tool)): Path<(String, String)>,
) -> Response {
    match t.revoke_grant(&id, &tool).await {
        Ok(ev) => Json(GrantRevoked {
            thread_id: id,
            tool,
            seq: ev.seq,
        })
        .into_response(),
        Err(e) => e.into_response(),
    }
}
