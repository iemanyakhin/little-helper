//! Plan HTTP API (change add-gantt; feature `plan`):
//!
//! - `GET /v1/plan?workspace=|project=|goal=`
//! - `PATCH /v1/plan/tasks/{id}` (new dates; the answer carries the undo id)
//! - `POST /v1/plan/links`, `POST /v1/plan/links/remove`, `POST /v1/plan/links/proposals`,
//!   `POST /v1/plan/links/proposals/confirm|reject`
//! - `POST /v1/plan/milestones`, `PATCH|DELETE /v1/plan/milestones/{id}`
//! - `PATCH /v1/plan/key-results/{id}`
//!
//! Flows API (change add-reflection-sankey; feature `flows`):
//!
//! - `GET /v1/flows?period=&date=&from=&to=&measure=&view=&compare=&goal=`
//! - `POST /v1/flows/observations` (same query)
//! - `GET|POST /v1/flows/rules`, `DELETE /v1/flows/rules/{id}`

use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{Path, RawQuery, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, patch, post};
use axum::{Json, Router};
use lh_proto::ApiError;
use lh_proto::plan::{
    KeyResultDate, LinkProposal, LinkRequest, MilestonePatch, NewMeetingRule, NewMilestone,
    PlanTaskChange,
};
use serde::de::DeserializeOwned;

use crate::plans::{FlowQuery, PlanError, Plans};

pub fn plan_routes() -> Router<Arc<Plans>> {
    Router::new()
        .route("/v1/plan", get(view))
        .route("/v1/plan/tasks/{id}", patch(change_task))
        .route("/v1/plan/links", post(add_link))
        .route("/v1/plan/links/remove", post(remove_link))
        .route("/v1/plan/links/proposals", post(propose))
        .route("/v1/plan/links/proposals/confirm", post(confirm))
        .route("/v1/plan/links/proposals/reject", post(reject))
        .route("/v1/plan/milestones", post(add_milestone))
        .route(
            "/v1/plan/milestones/{id}",
            patch(patch_milestone).delete(delete_milestone),
        )
        .route("/v1/plan/key-results/{id}", patch(kr_date))
}

pub fn flow_routes() -> Router<Arc<Plans>> {
    Router::new()
        .route("/v1/flows", get(flows))
        .route("/v1/flows/observations", post(observe))
        .route("/v1/flows/rules", get(rules).post(add_rule))
        .route("/v1/flows/rules/{id}", delete(delete_rule))
}

impl IntoResponse for PlanError {
    fn into_response(self) -> Response {
        let status = match &self {
            PlanError::Invalid(_) => StatusCode::BAD_REQUEST,
            PlanError::NotFound(_) => StatusCode::NOT_FOUND,
            PlanError::Conflict(..) | PlanError::ModuleDisabled => StatusCode::CONFLICT,
            PlanError::Internal(m) => {
                tracing::error!("plan: {m}");
                StatusCode::INTERNAL_SERVER_ERROR
            }
        };
        (status, Json(ApiError::new(self.code(), self.to_string()))).into_response()
    }
}

fn body<T: DeserializeOwned + Default>(b: &Bytes) -> Result<T, PlanError> {
    if b.iter().all(u8::is_ascii_whitespace) {
        return Ok(T::default());
    }
    serde_json::from_slice(b).map_err(|e| PlanError::Invalid(format!("invalid body: {e}")))
}

fn reply<T: serde::Serialize>(r: Result<T, PlanError>) -> Response {
    match r {
        Ok(v) => Json(v).into_response(),
        Err(e) => e.into_response(),
    }
}

fn pairs(q: &Option<String>) -> Vec<(String, String)> {
    url::form_urlencoded::parse(q.as_deref().unwrap_or("").as_bytes())
        .into_owned()
        .collect()
}

fn first(p: &[(String, String)], key: &str) -> Option<String> {
    p.iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.clone())
        .filter(|v| !v.is_empty())
}

async fn view(State(s): State<Arc<Plans>>, RawQuery(q): RawQuery) -> Response {
    let p = pairs(&q);
    let found = ["workspace", "project", "goal"]
        .iter()
        .find_map(|k| first(&p, k).map(|v| (*k, v)));
    match found {
        Some((scope, id)) => reply(s.view(scope, &id).await),
        None => PlanError::Invalid("give workspace, project or goal".into()).into_response(),
    }
}

async fn change_task(State(s): State<Arc<Plans>>, Path(id): Path<String>, b: Bytes) -> Response {
    match body::<PlanTaskChange>(&b) {
        Ok(c) => reply(s.change_task(&id, c).await),
        Err(e) => e.into_response(),
    }
}

async fn add_link(State(s): State<Arc<Plans>>, b: Bytes) -> Response {
    match body::<LinkRequest>(&b) {
        Ok(r) => reply(s.add_link(r).await),
        Err(e) => e.into_response(),
    }
}

async fn remove_link(State(s): State<Arc<Plans>>, b: Bytes) -> Response {
    match body::<LinkRequest>(&b) {
        Ok(r) => reply(s.remove_link(r).await),
        Err(e) => e.into_response(),
    }
}

async fn propose(State(s): State<Arc<Plans>>, b: Bytes) -> Response {
    match body::<LinkProposal>(&b) {
        Ok(r) => match s.propose_link(r).await {
            Ok(v) => (StatusCode::CREATED, Json(v)).into_response(),
            Err(e) => e.into_response(),
        },
        Err(e) => e.into_response(),
    }
}

async fn confirm(State(s): State<Arc<Plans>>, b: Bytes) -> Response {
    match body::<LinkRequest>(&b) {
        Ok(r) => reply(s.add_link(r).await),
        Err(e) => e.into_response(),
    }
}

async fn reject(State(s): State<Arc<Plans>>, b: Bytes) -> Response {
    match body::<LinkRequest>(&b) {
        Ok(r) => match s.reject_link(r).await {
            Ok(()) => Json(serde_json::json!({"rejected": true})).into_response(),
            Err(e) => e.into_response(),
        },
        Err(e) => e.into_response(),
    }
}

async fn add_milestone(State(s): State<Arc<Plans>>, b: Bytes) -> Response {
    match body::<NewMilestone>(&b) {
        Ok(m) => match s.add_milestone(m).await {
            Ok(v) => (StatusCode::CREATED, Json(v)).into_response(),
            Err(e) => e.into_response(),
        },
        Err(e) => e.into_response(),
    }
}

async fn patch_milestone(
    State(s): State<Arc<Plans>>,
    Path(id): Path<String>,
    b: Bytes,
) -> Response {
    match body::<MilestonePatch>(&b) {
        Ok(p) => reply(s.patch_milestone(&id, p).await),
        Err(e) => e.into_response(),
    }
}

async fn delete_milestone(State(s): State<Arc<Plans>>, Path(id): Path<String>) -> Response {
    reply(s.delete_milestone(&id).await)
}

async fn kr_date(State(s): State<Arc<Plans>>, Path(id): Path<String>, b: Bytes) -> Response {
    match body::<KeyResultDate>(&b) {
        Ok(d) => reply(s.set_kr_date(&id, d).await),
        Err(e) => e.into_response(),
    }
}

fn flow_query(q: &Option<String>) -> FlowQuery {
    let p = pairs(q);
    FlowQuery {
        period: first(&p, "period").unwrap_or_else(|| "week".into()),
        date: first(&p, "date"),
        from: first(&p, "from"),
        to: first(&p, "to"),
        measure: first(&p, "measure").unwrap_or_else(|| "hours".into()),
        view: first(&p, "view").unwrap_or_else(|| "activity".into()),
        compare: matches!(
            first(&p, "compare").as_deref(),
            Some("previous" | "true" | "1")
        ),
        goal: first(&p, "goal"),
    }
}

async fn flows(State(s): State<Arc<Plans>>, RawQuery(q): RawQuery) -> Response {
    reply(s.flows(&flow_query(&q)).await)
}

async fn observe(State(s): State<Arc<Plans>>, RawQuery(q): RawQuery) -> Response {
    reply(s.observe(&flow_query(&q)).await)
}

async fn rules(State(s): State<Arc<Plans>>) -> Response {
    reply(s.list_rules().await)
}

async fn add_rule(State(s): State<Arc<Plans>>, b: Bytes) -> Response {
    match body::<NewMeetingRule>(&b) {
        Ok(r) => match s.add_rule(r).await {
            Ok(v) => (StatusCode::CREATED, Json(v)).into_response(),
            Err(e) => e.into_response(),
        },
        Err(e) => e.into_response(),
    }
}

async fn delete_rule(State(s): State<Arc<Plans>>, Path(id): Path<String>) -> Response {
    match s.delete_rule(&id).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => e.into_response(),
    }
}
