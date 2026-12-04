//! The plan of a project or a goal (change add-gantt; daemon API `/v1/plan*`) and the flows
//! of a period (change add-reflection-sankey; `/v1/flows*`).

use lh_proto::plan::{
    FlowObservations, FlowsView, KeyResultDate, LinkProposal, LinkRequest, MeetingRule,
    MeetingRules, Milestone, MilestonePatch, NewMeetingRule, NewMilestone, PlanChanged,
    PlanTaskChange, PlanView,
};
use serde::Deserialize;

use super::{CmdError, Core, Result, path_segment};

/// `flows_get` / `flows_observe` query.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct FlowQuery {
    pub period: String,
    pub date: Option<String>,
    pub from: Option<String>,
    pub to: Option<String>,
    pub measure: String,
    pub view: String,
    pub compare: bool,
    pub goal: Option<String>,
}

impl FlowQuery {
    /// Every value is an id, a date or a word: checked like a path segment.
    fn query(&self) -> Result<String> {
        let or = |v: &str, d: &str| {
            if v.is_empty() {
                d.to_string()
            } else {
                v.to_string()
            }
        };
        let mut q = vec![
            format!("period={}", path_segment(&or(&self.period, "week"))?),
            format!("measure={}", path_segment(&or(&self.measure, "hours"))?),
            format!("view={}", path_segment(&or(&self.view, "activity"))?),
        ];
        for (k, v) in [
            ("date", &self.date),
            ("from", &self.from),
            ("to", &self.to),
            ("goal", &self.goal),
        ] {
            if let Some(v) = v.as_deref().filter(|v| !v.is_empty()) {
                q.push(format!("{k}={}", path_segment(v)?));
            }
        }
        if self.compare {
            q.push("compare=previous".into());
        }
        Ok(q.join("&"))
    }
}

impl Core {
    /// `scope`: `workspace`, `project` or `goal`.
    pub async fn plan_get(&self, scope: &str, id: &str) -> Result<PlanView> {
        if !["workspace", "project", "goal"].contains(&scope) {
            return Err(CmdError::new(
                "invalid_request",
                format!("unknown scope `{scope}`"),
            ));
        }
        Ok(self
            .daemon()
            .get(&format!("/v1/plan?{scope}={}", path_segment(id)?))
            .await?)
    }

    pub async fn plan_task_change(&self, id: &str, c: &PlanTaskChange) -> Result<PlanChanged> {
        Ok(self
            .daemon()
            .patch(&format!("/v1/plan/tasks/{}", path_segment(id)?), c)
            .await?)
    }

    /// `action`: `add`, `remove`, `confirm`, `reject` or `propose`.
    pub async fn plan_link(
        &self,
        action: &str,
        task_id: &str,
        blocked_by: &str,
        reason: Option<String>,
    ) -> Result<serde_json::Value> {
        let r = LinkRequest {
            task_id: path_segment(task_id)?.to_string(),
            blocked_by: path_segment(blocked_by)?.to_string(),
        };
        let d = self.daemon();
        match action {
            "add" => serde_json::to_value(d.post::<PlanChanged>("/v1/plan/links", &r).await?),
            "remove" => {
                serde_json::to_value(d.post::<PlanChanged>("/v1/plan/links/remove", &r).await?)
            }
            "confirm" => serde_json::to_value(
                d.post::<PlanChanged>("/v1/plan/links/proposals/confirm", &r)
                    .await?,
            ),
            "reject" => Ok(d
                .post::<serde_json::Value>("/v1/plan/links/proposals/reject", &r)
                .await?),
            "propose" => serde_json::to_value(
                d.post::<LinkProposal>(
                    "/v1/plan/links/proposals",
                    &LinkProposal {
                        task_id: r.task_id,
                        blocked_by: r.blocked_by,
                        reason,
                    },
                )
                .await?,
            ),
            other => {
                return Err(CmdError::new(
                    "invalid_request",
                    format!("unknown link action `{other}`"),
                ));
            }
        }
        .map_err(|e| CmdError::new("failed", e.to_string()))
    }

    pub async fn plan_milestone_add(&self, m: &NewMilestone) -> Result<Milestone> {
        Ok(self.daemon().post("/v1/plan/milestones", m).await?)
    }

    pub async fn plan_milestone_change(&self, id: &str, p: &MilestonePatch) -> Result<PlanChanged> {
        Ok(self
            .daemon()
            .patch(&format!("/v1/plan/milestones/{}", path_segment(id)?), p)
            .await?)
    }

    pub async fn plan_milestone_delete(&self, id: &str) -> Result<PlanChanged> {
        Ok(self
            .daemon()
            .delete(&format!("/v1/plan/milestones/{}", path_segment(id)?))
            .await?)
    }

    pub async fn plan_kr_date(&self, id: &str, due_date: &str) -> Result<PlanChanged> {
        Ok(self
            .daemon()
            .patch(
                &format!("/v1/plan/key-results/{}", path_segment(id)?),
                &KeyResultDate {
                    due_date: due_date.to_string(),
                },
            )
            .await?)
    }

    pub async fn flows_get(&self, q: &FlowQuery) -> Result<FlowsView> {
        Ok(self
            .daemon()
            .get(&format!("/v1/flows?{}", q.query()?))
            .await?)
    }

    /// The model phrases observations (or the plain text comes back).
    pub async fn flows_observe(&self, q: &FlowQuery) -> Result<FlowObservations> {
        Ok(self
            .daemon()
            .post_with_timeout(
                &format!("/v1/flows/observations?{}", q.query()?),
                &serde_json::json!({}),
                std::time::Duration::from_secs(150),
            )
            .await?)
    }

    pub async fn flow_rules(&self) -> Result<MeetingRules> {
        Ok(self.daemon().get("/v1/flows/rules").await?)
    }

    pub async fn flow_rule_add(&self, r: &NewMeetingRule) -> Result<MeetingRule> {
        Ok(self.daemon().post("/v1/flows/rules", r).await?)
    }

    pub async fn flow_rule_delete(&self, id: &str) -> Result<()> {
        Ok(self
            .daemon()
            .delete_empty(&format!("/v1/flows/rules/{}", path_segment(id)?))
            .await?)
    }
}
