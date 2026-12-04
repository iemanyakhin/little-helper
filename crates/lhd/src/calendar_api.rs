//! Calendar HTTP API (spec: calendar-read, "Calendar API", "Calendar ranges"; design §9):
//!
//! - `GET|POST /v1/calendar/accounts`, `DELETE /v1/calendar/accounts/{id}`
//! - `GET /v1/calendar/calendars[?refresh=true]`
//! - `GET /v1/calendar/events?from=&(to=|days=)[&calendar=<id>]...`
//! - `GET /v1/calendar/freebusy?from=&to=`
//! - `POST /v1/calendar/sync`
//! - `GET /v1/calendar/changes` (SSE `calendar_changed`, add-calendar-live-updates)
//! - `GET /v1/calendar/watch` (EventKit observer self-test, fix-known-issues-2026-12)

use std::convert::Infallible;
use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{Path, RawQuery, State};
use axum::http::StatusCode;
use axum::response::sse::{Event as SseEvent, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use lh_proto::ApiError;
use lh_proto::calendar::{CalendarAccountDeleted, CalendarAccountList, NewCalendarAccount};

use crate::calendar::{CalError, Calendar, MAX_RANGE_DAYS, parse_range};

pub fn routes() -> Router<Arc<Calendar>> {
    Router::new()
        .route("/v1/calendar/accounts", get(accounts).post(connect))
        .route("/v1/calendar/accounts/{id}", delete(disconnect))
        .route("/v1/calendar/calendars", get(calendars))
        .route("/v1/calendar/events", get(events))
        .route("/v1/calendar/freebusy", get(freebusy))
        .route("/v1/calendar/sync", post(sync))
        .route("/v1/calendar/changes", get(changes))
        .route("/v1/calendar/watch", get(watch))
        .route("/v1/calendar/access", get(access))
}

/// `GET /v1/calendar/access` (change fix-calendar-access): never asks.
async fn access(State(c): State<Arc<Calendar>>) -> Response {
    match c.access().await {
        Ok(v) => Json(v).into_response(),
        Err(e) => e.into_response(),
    }
}

fn error(status: StatusCode, code: &str, message: impl Into<String>) -> Response {
    (status, Json(ApiError::new(code, message))).into_response()
}

impl IntoResponse for CalError {
    fn into_response(self) -> Response {
        let m = self.to_string();
        match self {
            CalError::Invalid(_) => error(StatusCode::BAD_REQUEST, "invalid_request", m),
            CalError::Auth(_) => error(StatusCode::BAD_REQUEST, "auth_failed", m),
            CalError::PermissionDenied(_) => error(StatusCode::FORBIDDEN, "permission_denied", m),
            CalError::NotFound(_) => error(StatusCode::NOT_FOUND, "not_found", m),
            CalError::AlreadyConnected(_) => error(StatusCode::CONFLICT, "already_connected", m),
            CalError::Unsupported(_) => error(StatusCode::NOT_IMPLEMENTED, "unsupported", m),
            CalError::Unavailable(_) => error(StatusCode::BAD_GATEWAY, "unavailable", m),
            CalError::Internal(_) => {
                tracing::error!("calendar: {m}");
                error(StatusCode::INTERNAL_SERVER_ERROR, "internal", m)
            }
        }
    }
}

/// Query pairs, keeping repeated keys.
fn pairs(q: &Option<String>) -> Vec<(String, String)> {
    q.as_deref()
        .map(|q| {
            url::form_urlencoded::parse(q.as_bytes())
                .map(|(k, v)| (k.into_owned(), v.into_owned()))
                .collect()
        })
        .unwrap_or_default()
}

fn one<'a>(p: &'a [(String, String)], key: &str) -> Option<&'a str> {
    p.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
}

async fn accounts(State(c): State<Arc<Calendar>>) -> Response {
    match c.accounts().await {
        Ok(accounts) => Json(CalendarAccountList { accounts }).into_response(),
        Err(e) => e.into_response(),
    }
}

async fn connect(State(c): State<Arc<Calendar>>, b: Bytes) -> Response {
    let req: NewCalendarAccount = match serde_json::from_slice(&b) {
        Ok(r) => r,
        Err(e) => {
            return CalError::Invalid(format!("invalid body: {e}")).into_response();
        }
    };
    match c.connect(req).await {
        Ok(a) => (StatusCode::CREATED, Json(a)).into_response(),
        Err(e) => e.into_response(),
    }
}

async fn disconnect(State(c): State<Arc<Calendar>>, Path(id): Path<String>) -> Response {
    match c.disconnect(&id).await {
        Ok(()) => Json(CalendarAccountDeleted { id, deleted: true }).into_response(),
        Err(e) => e.into_response(),
    }
}

async fn calendars(State(c): State<Arc<Calendar>>, RawQuery(q): RawQuery) -> Response {
    let p = pairs(&q);
    let refresh = matches!(one(&p, "refresh"), Some("true" | "1"));
    match c.calendars(refresh).await {
        Ok(l) => Json(l).into_response(),
        Err(e) => e.into_response(),
    }
}

async fn events(State(c): State<Arc<Calendar>>, RawQuery(q): RawQuery) -> Response {
    let p = pairs(&q);
    let range = match parse_range(
        one(&p, "from"),
        one(&p, "to"),
        one(&p, "days"),
        &c.zone(),
        c.now(),
        MAX_RANGE_DAYS,
    ) {
        Ok(r) => r,
        Err(e) => return e.into_response(),
    };
    let cals: Vec<String> = p
        .iter()
        .filter(|(k, _)| k == "calendar")
        .map(|(_, v)| v.clone())
        .collect();
    let r = async {
        let g = c.events(&range, &cals, false).await?;
        c.events_view(&range, g).await
    }
    .await;
    match r {
        Ok(v) => Json(v).into_response(),
        Err(e) => e.into_response(),
    }
}

async fn freebusy(State(c): State<Arc<Calendar>>, RawQuery(q): RawQuery) -> Response {
    let p = pairs(&q);
    let range = match parse_range(
        one(&p, "from"),
        one(&p, "to"),
        one(&p, "days"),
        &c.zone(),
        c.now(),
        MAX_RANGE_DAYS,
    ) {
        Ok(r) => r,
        Err(e) => return e.into_response(),
    };
    match c.free_busy(&range).await {
        Ok(v) => Json(v).into_response(),
        Err(e) => e.into_response(),
    }
}

async fn sync(State(c): State<Arc<Calendar>>) -> Response {
    match c.sync().await {
        Ok(v) => Json(v).into_response(),
        Err(e) => e.into_response(),
    }
}

/// `calendar_changed` events from now on.
/// `GET /v1/calendar/watch` (change fix-known-issues-2026-12).
async fn watch(State(c): State<Arc<Calendar>>) -> Json<lh_proto::calendar::CalendarWatchStatus> {
    Json(c.watch_stats().status())
}

async fn changes(State(c): State<Arc<Calendar>>) -> impl IntoResponse {
    use tokio::sync::broadcast::error::RecvError;
    let rx = c.subscribe();
    let stream = futures::stream::unfold(rx, |mut rx| async move {
        loop {
            match rx.recv().await {
                Ok(ev) => {
                    let data = serde_json::to_string(&ev).expect("json");
                    let e = SseEvent::default()
                        .event(lh_proto::calendar::CALENDAR_CHANGED)
                        .data(data);
                    return Some((Ok::<_, Infallible>(e), rx));
                }
                Err(RecvError::Lagged(_)) => continue,
                Err(RecvError::Closed) => return None,
            }
        }
    });
    Sse::new(stream).keep_alive(KeepAlive::new().interval(crate::api::KEEP_ALIVE))
}
