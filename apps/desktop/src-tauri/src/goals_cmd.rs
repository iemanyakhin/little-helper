//! Tauri commands of the Goals screens (spec: desktop-goals).

use lh_proto::goals::{
    AcceptAnalysis, Analysis, CheckInOutcome, GoalDetail, GoalList, NewCheckIn, NewGoal,
    NewReflection, ReflectionOutcome,
};
use tauri::State;

use crate::core::{Core, Result};

#[tauri::command]
pub async fn goals_list(core: State<'_, Core>, status: Option<String>) -> Result<GoalList> {
    core.goals_list(status.as_deref().unwrap_or("active")).await
}

#[tauri::command]
pub async fn goal_get(core: State<'_, Core>, id: String) -> Result<GoalDetail> {
    core.goal_get(&id).await
}

#[tauri::command]
pub async fn goal_create(core: State<'_, Core>, goal: NewGoal) -> Result<GoalDetail> {
    core.goal_create(&goal).await
}

#[tauri::command]
pub async fn goal_checkin(
    core: State<'_, Core>,
    id: String,
    checkin: NewCheckIn,
) -> Result<CheckInOutcome> {
    core.goal_checkin(&id, &checkin).await
}

#[tauri::command]
pub async fn goal_analyze(core: State<'_, Core>, id: String) -> Result<Analysis> {
    core.goal_analyze(&id).await
}

#[tauri::command]
pub async fn goal_accept(
    core: State<'_, Core>,
    id: String,
    analysis: Option<String>,
    accept: Option<AcceptAnalysis>,
) -> Result<GoalDetail> {
    core.goal_accept(&id, analysis.as_deref(), &accept.unwrap_or_default())
        .await
}

#[tauri::command]
pub async fn goal_reject(
    core: State<'_, Core>,
    id: String,
    analysis: Option<String>,
) -> Result<GoalDetail> {
    core.goal_reject(&id, analysis.as_deref()).await
}

#[tauri::command]
pub async fn goal_reflect(
    core: State<'_, Core>,
    id: String,
    reflection: NewReflection,
) -> Result<ReflectionOutcome> {
    core.goal_reflect(&id, &reflection).await
}
