//! Tauri commands of the plan (change add-gantt) and the flows (change
//! add-reflection-sankey).

use lh_proto::plan::{
    FlowObservations, FlowsView, MeetingRule, MeetingRules, Milestone, MilestonePatch,
    NewMeetingRule, NewMilestone, PlanChanged, PlanTaskChange, PlanView,
};
use tauri::State;

use crate::core::plan::FlowQuery;
use crate::core::{Core, Result};

#[tauri::command]
pub async fn plan_get(core: State<'_, Core>, scope: String, id: String) -> Result<PlanView> {
    core.plan_get(&scope, &id).await
}

#[tauri::command]
pub async fn plan_task_change(
    core: State<'_, Core>,
    id: String,
    change: PlanTaskChange,
) -> Result<PlanChanged> {
    core.plan_task_change(&id, &change).await
}

#[tauri::command]
pub async fn plan_link(
    core: State<'_, Core>,
    action: String,
    task_id: String,
    blocked_by: String,
    reason: Option<String>,
) -> Result<serde_json::Value> {
    core.plan_link(&action, &task_id, &blocked_by, reason).await
}

#[tauri::command]
pub async fn plan_milestone_add(
    core: State<'_, Core>,
    milestone: NewMilestone,
) -> Result<Milestone> {
    core.plan_milestone_add(&milestone).await
}

#[tauri::command]
pub async fn plan_milestone_change(
    core: State<'_, Core>,
    id: String,
    patch: MilestonePatch,
) -> Result<PlanChanged> {
    core.plan_milestone_change(&id, &patch).await
}

#[tauri::command]
pub async fn plan_milestone_delete(core: State<'_, Core>, id: String) -> Result<PlanChanged> {
    core.plan_milestone_delete(&id).await
}

#[tauri::command]
pub async fn plan_kr_date(
    core: State<'_, Core>,
    id: String,
    due_date: String,
) -> Result<PlanChanged> {
    core.plan_kr_date(&id, &due_date).await
}

#[tauri::command]
pub async fn flows_get(core: State<'_, Core>, query: FlowQuery) -> Result<FlowsView> {
    core.flows_get(&query).await
}

#[tauri::command]
pub async fn flows_observe(core: State<'_, Core>, query: FlowQuery) -> Result<FlowObservations> {
    core.flows_observe(&query).await
}

#[tauri::command]
pub async fn flow_rules(core: State<'_, Core>) -> Result<MeetingRules> {
    core.flow_rules().await
}

#[tauri::command]
pub async fn flow_rule_add(core: State<'_, Core>, rule: NewMeetingRule) -> Result<MeetingRule> {
    core.flow_rule_add(&rule).await
}

#[tauri::command]
pub async fn flow_rule_delete(core: State<'_, Core>, id: String) -> Result<()> {
    core.flow_rule_delete(&id).await
}
