//! People HTTP API (change add-people-v0; spec: people, "People API"):
//!
//! - `GET|POST /v1/people`, `GET /v1/people/resolve`, `GET /v1/people/changes` (SSE)
//! - `GET|PATCH /v1/people/{ref}`, `POST /v1/people/{id}/aliases|merge|split|notes`
//! - `POST /v1/people/interactions`, `DELETE /v1/people/interactions/{id}`
//! - `POST /v1/people/capture`, `GET /v1/people/proposals`,
//!   `POST /v1/people/proposals/{id}/accept|reject`
//! - `POST /v1/people/{ref}/prepare` (change people-ux-p1)
//! - `DELETE /v1/people/{ref}[?now=true]`, `POST /v1/people/{id}/restore`,
//!   `GET /v1/people/deleted` (change people-delete)
//! - `GET /v1/people/meetings[?date=YYYY-MM-DD]` (change today-meeting-prep)

use std::collections::HashMap;
use std::convert::Infallible;
use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::sse::{Event as SseEvent, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use futures::Stream;
use lh_memory::Source;
use lh_proto::people::{
    AcceptProposal, AliasChange, CaptureRequest, MergeRequest, NewInteraction, NewPerson,
    PEOPLE_CHANGED, PeopleChanged, PersonNote, PersonPatch, ProposalList,
};
use lh_proto::{ApiError, Deleted};
use serde::de::DeserializeOwned;

use crate::people::{People, PeopleError};

pub fn routes() -> Router<Arc<People>> {
    Router::new()
        .route("/v1/people", get(list).post(create))
        .route("/v1/people/resolve", get(resolve))
        .route("/v1/people/changes", get(changes))
        .route("/v1/people/capture", post(capture))
        .route("/v1/people/proposals", get(proposals))
        .route("/v1/people/proposals/{id}/accept", post(accept))
        .route("/v1/people/proposals/{id}/reject", post(reject))
        .route("/v1/people/interactions", post(add_interaction))
        .route("/v1/people/interactions/{id}", delete(delete_interaction))
        .route("/v1/people/deleted", get(deleted))
        .route("/v1/people/meetings", get(meetings))
        .route(
            "/v1/people/{id}",
            get(detail).patch(patch).delete(delete_person),
        )
        .route("/v1/people/{id}/restore", post(restore))
        .route("/v1/people/{id}/aliases", post(aliases))
        .route("/v1/people/{id}/merge", post(merge))
        .route("/v1/people/{id}/split", post(split))
        .route("/v1/people/{id}/notes", post(note))
        .route("/v1/people/{id}/prepare", post(prepare))
}

impl IntoResponse for PeopleError {
    fn into_response(self) -> Response {
        let (status, code) = match &self {
            PeopleError::Invalid(_) => (StatusCode::BAD_REQUEST, "invalid"),
            PeopleError::NotFound(_) => (StatusCode::NOT_FOUND, "not_found"),
            PeopleError::Ambiguous(..) => (StatusCode::CONFLICT, "ambiguous"),
            PeopleError::Internal(m) => {
                tracing::error!("people: {m}");
                (StatusCode::INTERNAL_SERVER_ERROR, "internal")
            }
        };
        (status, Json(ApiError::new(code, self.to_string()))).into_response()
    }
}

/// An empty body counts as `{}`.
fn body<T: DeserializeOwned + Default>(b: &Bytes) -> Result<T, PeopleError> {
    if b.iter().all(u8::is_ascii_whitespace) {
        return Ok(T::default());
    }
    serde_json::from_slice(b).map_err(|e| PeopleError::Invalid(format!("invalid body: {e}")))
}

fn reply<T: serde::Serialize>(r: Result<T, PeopleError>) -> Response {
    match r {
        Ok(v) => Json(v).into_response(),
        Err(e) => e.into_response(),
    }
}

async fn list(State(p): State<Arc<People>>, Query(q): Query<HashMap<String, String>>) -> Response {
    reply(
        p.list(
            q.get("kind").map(String::as_str),
            q.get("q").map(String::as_str),
        )
        .await,
    )
}

async fn create(State(p): State<Arc<People>>, b: Bytes) -> Response {
    match body::<NewPerson>(&b) {
        Ok(req) => reply(p.create(req).await),
        Err(e) => e.into_response(),
    }
}

async fn resolve(
    State(p): State<Arc<People>>,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    let Some(name) = q.get("name").filter(|n| !n.trim().is_empty()) else {
        return PeopleError::Invalid("`name` is required".into()).into_response();
    };
    reply(p.resolve(name, q.get("kind").map(String::as_str)).await)
}

async fn detail(State(p): State<Arc<People>>, Path(id): Path<String>) -> Response {
    reply(p.detail(&id).await)
}

async fn delete_person(
    State(p): State<Arc<People>>,
    Path(id): Path<String>,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    let now = match q.get("now").map(String::as_str) {
        None | Some("false") | Some("0") => false,
        Some("true") | Some("1") => true,
        Some(v) => {
            return PeopleError::Invalid(format!("`now` is true or false, not `{v}`"))
                .into_response();
        }
    };
    reply(p.delete(&id, now).await)
}

async fn restore(State(p): State<Arc<People>>, Path(id): Path<String>) -> Response {
    reply(p.restore(&id).await)
}

async fn meetings(
    State(p): State<Arc<People>>,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    reply(p.meetings_of_day(q.get("date").map(String::as_str)).await)
}

async fn deleted(State(p): State<Arc<People>>) -> Response {
    reply(p.deleted().await)
}

async fn prepare(State(p): State<Arc<People>>, Path(id): Path<String>) -> Response {
    reply(p.prepare(&id).await)
}

async fn patch(State(p): State<Arc<People>>, Path(id): Path<String>, b: Bytes) -> Response {
    match body::<PersonPatch>(&b) {
        Ok(req) => reply(p.patch(&id, req).await),
        Err(e) => e.into_response(),
    }
}

async fn aliases(State(p): State<Arc<People>>, Path(id): Path<String>, b: Bytes) -> Response {
    match body::<AliasChange>(&b) {
        Ok(req) => reply(p.aliases(&id, req).await),
        Err(e) => e.into_response(),
    }
}

async fn merge(State(p): State<Arc<People>>, Path(id): Path<String>, b: Bytes) -> Response {
    match body::<MergeRequest>(&b) {
        Ok(req) if !req.from.trim().is_empty() => reply(p.merge(&id, &req.from).await),
        Ok(_) => PeopleError::Invalid("`from` is required".into()).into_response(),
        Err(e) => e.into_response(),
    }
}

async fn split(State(p): State<Arc<People>>, Path(id): Path<String>) -> Response {
    reply(p.split(&id).await)
}

async fn note(State(p): State<Arc<People>>, Path(id): Path<String>, b: Bytes) -> Response {
    match body::<PersonNote>(&b) {
        Ok(req) => reply(p.note(&id, &req.text, req.private, Source::Manual).await),
        Err(e) => e.into_response(),
    }
}

async fn add_interaction(State(p): State<Arc<People>>, b: Bytes) -> Response {
    match body::<NewInteraction>(&b) {
        Ok(req) => reply(p.add_interaction(req).await),
        Err(e) => e.into_response(),
    }
}

async fn delete_interaction(State(p): State<Arc<People>>, Path(id): Path<String>) -> Response {
    reply(
        p.delete_interaction(&id)
            .await
            .map(|()| Deleted { id: id.clone() }),
    )
}

async fn capture(State(p): State<Arc<People>>, b: Bytes) -> Response {
    match body::<CaptureRequest>(&b) {
        Ok(req) => reply(p.capture(&req.text, req.source).await),
        Err(e) => e.into_response(),
    }
}

async fn proposals(State(p): State<Arc<People>>) -> Response {
    reply(
        p.proposals()
            .await
            .map(|proposals| ProposalList { proposals }),
    )
}

async fn accept(State(p): State<Arc<People>>, Path(id): Path<String>, b: Bytes) -> Response {
    match body::<AcceptProposal>(&b) {
        Ok(req) => reply(p.accept(&id, req).await),
        Err(e) => e.into_response(),
    }
}

async fn reject(State(p): State<Arc<People>>, Path(id): Path<String>) -> Response {
    reply(p.reject(&id).await.map(|()| Deleted { id: id.clone() }))
}

async fn changes(State(p): State<Arc<People>>) -> impl IntoResponse {
    Sse::new(follow(p)).keep_alive(KeepAlive::new().interval(crate::api::KEEP_ALIVE))
}

/// `people_changed` from now on (no resume: clients re-read after reconnecting).
fn follow(p: Arc<People>) -> impl Stream<Item = Result<SseEvent, Infallible>> {
    let rx = p.subscribe();
    futures::stream::unfold(rx, |mut rx| async move {
        rx.changed().await.ok()?;
        let version = *rx.borrow_and_update();
        let data = serde_json::to_string(&PeopleChanged { version }).expect("json");
        Some((Ok(SseEvent::default().event(PEOPLE_CHANGED).data(data)), rx))
    })
}
