//! Goal calls (spec: goals, "Goals API").

use std::time::Duration;

use lh_proto::Deleted;
use lh_proto::goals::{
    AcceptAnalysis, Analysis, AnalyzeRequest, CheckInOutcome, GoalDetail, GoalList, GoalPatch,
    NewCheckIn, NewGoal, NewReflection, ReflectionOutcome,
};

use crate::{Daemon, Error};

/// Analysis and reflection summaries wait for the model (at most 120 s in the daemon).
const MODEL_TIMEOUT: Duration = Duration::from_secs(150);

impl Daemon {
    /// `GET /v1/goals?status=`.
    pub async fn goals(&self, status: &str) -> Result<GoalList, Error> {
        self.get(&format!("/v1/goals?status={}", crate::encode(status)))
            .await
    }

    /// `GET /v1/goals/{id}`.
    pub async fn goal(&self, id: &str) -> Result<GoalDetail, Error> {
        self.get(&format!("/v1/goals/{}", crate::encode(id))).await
    }

    /// `POST /v1/goals`.
    pub async fn create_goal(&self, g: &NewGoal) -> Result<GoalDetail, Error> {
        self.post("/v1/goals", g).await
    }

    /// `PATCH /v1/goals/{id}`.
    pub async fn patch_goal(&self, id: &str, p: &GoalPatch) -> Result<GoalDetail, Error> {
        self.patch(&format!("/v1/goals/{}", crate::encode(id)), p)
            .await
    }

    /// `DELETE /v1/goals/{id}`.
    pub async fn delete_goal(&self, id: &str) -> Result<Deleted, Error> {
        let r = self
            .req(
                &self.http,
                reqwest::Method::DELETE,
                &format!("/v1/goals/{}", crate::encode(id)),
            )
            .send()
            .await?;
        Ok(Self::check(r).await?.json().await?)
    }

    /// `POST /v1/goals/{id}/checkins`.
    pub async fn goal_checkin(&self, id: &str, c: &NewCheckIn) -> Result<CheckInOutcome, Error> {
        self.post(&format!("/v1/goals/{}/checkins", crate::encode(id)), c)
            .await
    }

    /// `POST /v1/goals/{id}/analyze`.
    pub async fn analyze_goal(&self, id: &str, r: &AnalyzeRequest) -> Result<Analysis, Error> {
        self.post_with_timeout(
            &format!("/v1/goals/{}/analyze", crate::encode(id)),
            r,
            MODEL_TIMEOUT,
        )
        .await
    }

    /// `POST /v1/goals/{id}/analyses/{aid|latest}/accept`.
    pub async fn accept_analysis(
        &self,
        id: &str,
        aid: Option<&str>,
        a: &AcceptAnalysis,
    ) -> Result<GoalDetail, Error> {
        self.post(
            &format!(
                "/v1/goals/{}/analyses/{}/accept",
                crate::encode(id),
                crate::encode(aid.unwrap_or("latest"))
            ),
            a,
        )
        .await
    }

    /// `POST /v1/goals/{id}/analyses/{aid|latest}/reject`.
    pub async fn reject_analysis(&self, id: &str, aid: Option<&str>) -> Result<GoalDetail, Error> {
        self.post(
            &format!(
                "/v1/goals/{}/analyses/{}/reject",
                crate::encode(id),
                crate::encode(aid.unwrap_or("latest"))
            ),
            &serde_json::json!({}),
        )
        .await
    }

    /// `POST /v1/goals/{id}/reflections`.
    pub async fn reflect_goal(
        &self,
        id: &str,
        r: &NewReflection,
    ) -> Result<ReflectionOutcome, Error> {
        self.post_with_timeout(
            &format!("/v1/goals/{}/reflections", crate::encode(id)),
            r,
            MODEL_TIMEOUT,
        )
        .await
    }
}
