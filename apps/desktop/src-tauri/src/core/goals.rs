//! Goal commands of the Goals screens (spec: desktop-goals; daemon API: goals).

use lh_proto::goals::{
    AcceptAnalysis, Analysis, AnalyzeRequest, CheckInOutcome, GoalDetail, GoalList, NewCheckIn,
    NewGoal, NewReflection, ReflectionOutcome,
};

use super::{Core, Result, path_segment};

impl Core {
    /// Goals of a status (`active`, `all`, …) with progress computed by the daemon.
    pub async fn goals_list(&self, status: &str) -> Result<GoalList> {
        Ok(self.daemon().goals(path_segment(status)?).await?)
    }

    pub async fn goal_get(&self, id: &str) -> Result<GoalDetail> {
        Ok(self.daemon().goal(path_segment(id)?).await?)
    }

    pub async fn goal_create(&self, g: &NewGoal) -> Result<GoalDetail> {
        Ok(self.daemon().create_goal(g).await?)
    }

    pub async fn goal_checkin(&self, id: &str, c: &NewCheckIn) -> Result<CheckInOutcome> {
        Ok(self.daemon().goal_checkin(path_segment(id)?, c).await?)
    }

    /// One model call (the daemon validates the proposal).
    pub async fn goal_analyze(&self, id: &str) -> Result<Analysis> {
        Ok(self
            .daemon()
            .analyze_goal(path_segment(id)?, &AnalyzeRequest::default())
            .await?)
    }

    pub async fn goal_accept(
        &self,
        id: &str,
        analysis: Option<&str>,
        a: &AcceptAnalysis,
    ) -> Result<GoalDetail> {
        let aid = analysis.map(path_segment).transpose()?;
        Ok(self
            .daemon()
            .accept_analysis(path_segment(id)?, aid, a)
            .await?)
    }

    pub async fn goal_reject(&self, id: &str, analysis: Option<&str>) -> Result<GoalDetail> {
        let aid = analysis.map(path_segment).transpose()?;
        Ok(self
            .daemon()
            .reject_analysis(path_segment(id)?, aid)
            .await?)
    }

    pub async fn goal_reflect(&self, id: &str, r: &NewReflection) -> Result<ReflectionOutcome> {
        Ok(self.daemon().reflect_goal(path_segment(id)?, r).await?)
    }
}
