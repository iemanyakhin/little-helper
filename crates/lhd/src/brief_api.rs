//! Daily brief and scheduler HTTP API (spec: daily-brief):
//!
//! - `GET /v1/briefs?date=&limit=` (newest first), `POST /v1/briefs {date?}` (build now),
//!   `GET /v1/briefs/today`, `GET /v1/briefs/{id}`, `GET /v1/briefs/events` (SSE `brief_ready`)
//! - `GET /v1/scheduler/jobs`

use std::convert::Infallible;
use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::sse::{Event as SseEvent, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use futures::Stream;
use lh_proto::ApiError;
use lh_proto::brief::{BRIEF_READY, NewBrief};
use serde::Deserialize;
use tokio::sync::broadcast::error::RecvError;

use crate::brief::{BriefError, Briefs};
use crate::scheduler::Scheduler;

/// What the routes need.
#[derive(Clone)]
pub struct BriefState {
    pub briefs: Arc<Briefs>,
    pub scheduler: Arc<Scheduler>,
}

pub fn routes() -> Router<BriefState> {
    Router::new()
        .route("/v1/briefs", get(list).post(create))
        .route("/v1/briefs/today", get(today))
        .route("/v1/briefs/events", get(events))
        .route("/v1/briefs/{id}", get(get_one))
        .route("/v1/scheduler/jobs", get(jobs))
}

impl IntoResponse for BriefError {
    fn into_response(self) -> Response {
        let status = match &self {
            BriefError::Invalid(_) => StatusCode::BAD_REQUEST,
            BriefError::NotFound(_) => StatusCode::NOT_FOUND,
            BriefError::ModuleDisabled => StatusCode::CONFLICT,
            BriefError::Internal(m) => {
                tracing::error!("brief: {m}");
                StatusCode::INTERNAL_SERVER_ERROR
            }
        };
        (status, Json(ApiError::new(self.code(), self.to_string()))).into_response()
    }
}

fn reply<T: serde::Serialize>(r: Result<T, BriefError>) -> Response {
    match r {
        Ok(v) => Json(v).into_response(),
        Err(e) => e.into_response(),
    }
}

#[derive(Deserialize)]
struct ListQuery {
    date: Option<String>,
    limit: Option<usize>,
}

async fn list(
    State(s): State<BriefState>,
    q: Result<Query<ListQuery>, axum::extract::rejection::QueryRejection>,
) -> Response {
    let Query(q) = match q {
        Ok(q) => q,
        Err(e) => return BriefError::Invalid(format!("bad query: {e}")).into_response(),
    };
    reply(s.briefs.list(q.date.as_deref(), q.limit).await)
}

async fn create(State(s): State<BriefState>, b: Bytes) -> Response {
    let req: NewBrief = if b.iter().all(u8::is_ascii_whitespace) {
        NewBrief::default()
    } else {
        match serde_json::from_slice(&b) {
            Ok(r) => r,
            Err(e) => return BriefError::Invalid(format!("invalid body: {e}")).into_response(),
        }
    };
    let date = match req.date.as_deref() {
        Some(d) => match Briefs::parse_date(d) {
            Ok(d) => Some(d),
            Err(e) => return e.into_response(),
        },
        None => None,
    };
    match s.briefs.generate(date, "manual").await {
        Ok(b) => (StatusCode::CREATED, Json(b)).into_response(),
        Err(e) => e.into_response(),
    }
}

async fn today(State(s): State<BriefState>) -> Response {
    reply(s.briefs.today().await)
}

async fn get_one(State(s): State<BriefState>, Path(id): Path<String>) -> Response {
    reply(s.briefs.get(&id).await)
}

async fn jobs(State(s): State<BriefState>) -> Response {
    reply(s.scheduler.jobs().await.map_err(BriefError::Internal))
}

async fn events(State(s): State<BriefState>) -> impl IntoResponse {
    Sse::new(follow(s.briefs)).keep_alive(KeepAlive::new().interval(crate::api::KEEP_ALIVE))
}

/// `brief_ready` events from now on.
fn follow(b: Arc<Briefs>) -> impl Stream<Item = Result<SseEvent, Infallible>> {
    let rx = b.subscribe();
    futures::stream::unfold(rx, |mut rx| async move {
        loop {
            match rx.recv().await {
                Ok(ev) => {
                    let data = serde_json::to_string(&ev).expect("json");
                    return Some((Ok(SseEvent::default().event(BRIEF_READY).data(data)), rx));
                }
                Err(RecvError::Lagged(_)) => continue,
                Err(RecvError::Closed) => return None,
            }
        }
    })
}
