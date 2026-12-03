//! Goal tools (spec: goals, "Goal tools"), scoped to part `goals` of the `productivity`
//! module: `goals_list` and `goal_analyze` (risk `read`; analyze only stores a proposal the
//! user accepts in the app or CLI), `goal_checkin` and `goal_reflect` (risk `write`; the
//! approval shows the change, progress computed by code).

use std::sync::Arc;

use futures::future::BoxFuture;
use lh_proto::Risk;
use lh_proto::goals::{
    AnalyzeRequest, GoalDetail, GoalSummary, NewCheckIn, NewReflection, QuestionAnswer,
};
use serde_json::{Value, json};

use super::{Tool, ToolCtx};
use crate::goals::Goals;

fn s(args: &Value, k: &str) -> Option<String> {
    args.get(k)
        .and_then(Value::as_str)
        .map(str::to_string)
        .filter(|v| !v.trim().is_empty())
}

fn goal_arg(args: &Value) -> Result<String, String> {
    s(args, "goal").ok_or_else(|| "`goal` (id or title) must not be empty".into())
}

fn summary_json(g: &GoalSummary) -> Value {
    json!({
        "id": g.goal.id,
        "title": g.goal.title,
        "status": g.goal.status,
        "framework": g.framework_title,
        "target": g.goal.target.as_ref().and_then(|t| t.value.clone()),
        "percent": g.progress.percent,
        "expected_percent": g.progress.expected_percent,
        "schedule": g.progress.schedule,
        "trend": g.progress.trend,
        "stalled": g.progress.stalled,
        "needs_next_action": g.progress.needs_next_action,
        "next_action": g.next_action.as_ref().map(|a| a.title.clone()),
        "next_reflection": g.progress.next_reflection,
        "reflection_due": g.progress.reflection_due,
        "key_results": g.key_results.iter().map(|k| json!({
            "title": k.kr.title, "kind": k.kr.kind, "current": k.kr.current,
            "target": k.kr.target, "unit": k.kr.unit, "done": k.kr.done, "percent": k.percent,
        })).collect::<Vec<_>>(),
    })
}

fn detail_json(d: &GoalDetail) -> Value {
    let mut v = summary_json(&GoalSummary {
        goal: d.goal.clone(),
        framework_title: d.framework_title.clone(),
        progress: d.progress.clone(),
        key_results: d.key_results.clone(),
        next_action: d.next_action.clone(),
    });
    v["why"] = json!(d.goal.why);
    v["if_then"] = json!(d.goal.if_then);
    v["reflection_questions"] = json!(d.reflection_questions);
    v["last_reflection"] = json!(d.reflections.first().map(|r| json!({
        "date": r.date, "summary": r.summary,
    })));
    v
}

/// `goals_list {goal?, status?}`.
pub struct GoalsList(pub Arc<Goals>);

impl Tool for GoalsList {
    fn name(&self) -> &str {
        "goals_list"
    }

    fn description(&self) -> &str {
        "List the user's goals with progress computed by code (percent, expected percent by now, on_track/behind, trend, stalled, next action, next reflection), or one goal in detail with `goal` (id or title): key results, if-then plans and the questions of its reflection. Never compute progress or dates yourself; quote these numbers."
    }

    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "goal": {"type": "string", "description": "Goal id or title for the detail."},
                "status": {"type": "string", "enum": ["active", "paused", "done", "dropped", "all"]}
            },
            "additionalProperties": false
        })
    }

    fn risk(&self) -> Risk {
        Risk::Read
    }

    fn call<'a>(&'a self, args: Value, _ctx: &'a ToolCtx) -> BoxFuture<'a, Result<String, String>> {
        Box::pin(async move {
            if let Some(key) = s(&args, "goal") {
                let g = self.0.resolve_sync(&key).map_err(|e| e.to_string())?;
                let d = self.0.detail(&g.id).await.map_err(|e| e.to_string())?;
                return Ok(detail_json(&d).to_string());
            }
            let status = s(&args, "status").unwrap_or_else(|| "active".into());
            let l = self.0.list(&status).await.map_err(|e| e.to_string())?;
            Ok(json!({"goals": l.goals.iter().map(summary_json).collect::<Vec<_>>()}).to_string())
        })
    }
}

fn checkin_req(args: &Value) -> NewCheckIn {
    NewCheckIn {
        kr: s(args, "key_result"),
        value: args.get("value").and_then(Value::as_f64),
        done: args.get("done").and_then(Value::as_bool),
        date: s(args, "date"),
        note: s(args, "note"),
    }
}

/// `goal_checkin {goal, key_result?, value?, done?, date?, note?}`.
pub struct GoalCheckin(pub Arc<Goals>);

impl Tool for GoalCheckin {
    fn name(&self) -> &str {
        "goal_checkin"
    }

    fn description(&self) -> &str {
        "Record progress on a goal (it is recorded at once; the user can undo it): the new current value of a metric key result (e.g. the longest run is now 12 km) or a milestone done. key_result: its title or id (may be omitted when the goal has one). date: when it happened, an ISO date or the user's phrase («вчера»); default today. Progress percent is computed by code."
    }

    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "goal": {"type": "string", "description": "Goal id or title."},
                "key_result": {"type": "string"},
                "value": {"type": "number", "description": "New current value of a metric."},
                "done": {"type": "boolean", "description": "Milestone done (false reopens)."},
                "date": {"type": "string"},
                "note": {"type": "string"}
            },
            "required": ["goal"],
            "additionalProperties": false
        })
    }

    fn risk(&self) -> Risk {
        Risk::Write
    }

    fn without_asking(&self, _args: &Value, _ctx: &ToolCtx) -> bool {
        true
    }

    fn prepare(&self, args: &Value) -> Result<Option<String>, String> {
        self.prepare_in(args, &ToolCtx::default())
    }

    fn prepare_in(&self, args: &Value, ctx: &ToolCtx) -> Result<Option<String>, String> {
        let goal = goal_arg(args)?;
        self.0
            .describe_checkin(&goal, &checkin_req(args), ctx.lang)
            .map(Some)
            .map_err(|e| e.to_string())
    }

    fn call<'a>(&'a self, args: Value, ctx: &'a ToolCtx) -> BoxFuture<'a, Result<String, String>> {
        Box::pin(async move {
            let g = self
                .0
                .resolve_sync(&goal_arg(&args)?)
                .map_err(|e| e.to_string())?;
            let before = self.0.detail(&g.id).await.map_err(|e| e.to_string())?;
            let o = self
                .0
                .checkin(&g.id, checkin_req(&args))
                .await
                .map_err(|e| e.to_string())?;
            let kr = before
                .key_results
                .iter()
                .find(|k| Some(&k.kr.id) == o.checkin.kr_id.as_ref())
                .map(|k| Box::new(k.kr.clone()));
            ctx.done.push(
                lh_core::tr!(ctx.lang, "done.goal_checkin", goal = g.title),
                kr.map(|before| crate::undo::UndoOp::CheckinRevert {
                    checkin_id: o.checkin.id.clone(),
                    before,
                }),
            );
            Ok(detail_json(&o.detail).to_string())
        })
    }
}

/// `goal_analyze {goal}`.
pub struct GoalAnalyze(pub Arc<Goals>);

impl Tool for GoalAnalyze {
    fn name(&self) -> &str {
        "goal_analyze"
    }

    fn description(&self) -> &str {
        "Analyse a goal with its framework (one model call): refined wording, key results or milestones, obstacles, if-then plans, checks and the first next action with a due date computed by code. Stores the proposal; nothing changes until the user accepts it on the goal page or with `lh goals accept`. Show the user the proposal and the warnings."
    }

    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {"goal": {"type": "string", "description": "Goal id or title."}},
            "required": ["goal"],
            "additionalProperties": false
        })
    }

    fn risk(&self) -> Risk {
        Risk::Read
    }

    fn call<'a>(&'a self, args: Value, _ctx: &'a ToolCtx) -> BoxFuture<'a, Result<String, String>> {
        Box::pin(async move {
            let g = self
                .0
                .resolve_sync(&goal_arg(&args)?)
                .map_err(|e| e.to_string())?;
            let a = self
                .0
                .analyze(&g.id, AnalyzeRequest::default())
                .await
                .map_err(|e| e.to_string())?;
            Ok(json!({"analysis_id": a.id, "proposal": a.proposal, "warnings": a.warnings, "accept": "the user accepts it on the goal page or with `lh goals accept`"}).to_string())
        })
    }
}

fn answers(args: &Value) -> Vec<QuestionAnswer> {
    args.get("answers")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|x| {
                    Some(QuestionAnswer {
                        question: x.get("question")?.as_str()?.to_string(),
                        answer: x.get("answer")?.as_str()?.to_string(),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// `goal_reflect {goal, answers}`.
pub struct GoalReflect(pub Arc<Goals>);

impl Tool for GoalReflect {
    fn name(&self) -> &str {
        "goal_reflect"
    }

    fn description(&self) -> &str {
        "Save a reflection on a goal (the user approves it first). First get the goal's reflection_questions with goals_list {goal}, ask them one at a time, then pass the user's own answers (their words, do not invent). Stores the answers and a short summary checked by code."
    }

    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "goal": {"type": "string", "description": "Goal id or title."},
                "answers": {"type": "array", "items": {
                    "type": "object",
                    "properties": {"question": {"type": "string"}, "answer": {"type": "string"}},
                    "required": ["question", "answer"],
                    "additionalProperties": false
                }}
            },
            "required": ["goal", "answers"],
            "additionalProperties": false
        })
    }

    fn risk(&self) -> Risk {
        Risk::Write
    }

    fn prepare(&self, args: &Value) -> Result<Option<String>, String> {
        self.prepare_in(args, &ToolCtx::default())
    }

    fn prepare_in(&self, args: &Value, ctx: &ToolCtx) -> Result<Option<String>, String> {
        let g = self
            .0
            .resolve_sync(&goal_arg(args)?)
            .map_err(|e| e.to_string())?;
        let a = answers(args);
        if a.is_empty() {
            return Err("pass the user's answers".into());
        }
        let mut out = vec![lh_core::tr!(
            ctx.lang,
            "approval.goal_reflection",
            title = g.title
        )];
        for qa in a {
            out.push(format!("— {} {}", qa.question.trim(), qa.answer.trim()));
        }
        Ok(Some(out.join("\n")))
    }

    fn call<'a>(&'a self, args: Value, _ctx: &'a ToolCtx) -> BoxFuture<'a, Result<String, String>> {
        Box::pin(async move {
            let g = self
                .0
                .resolve_sync(&goal_arg(&args)?)
                .map_err(|e| e.to_string())?;
            let o = self
                .0
                .reflect(
                    &g.id,
                    NewReflection {
                        answers: answers(&args),
                        ..NewReflection::default()
                    },
                )
                .await
                .map_err(|e| e.to_string())?;
            Ok(json!({
                "reflection": {"date": o.reflection.date, "summary": o.reflection.summary, "warnings": o.reflection.warnings},
                "next_reflection": o.detail.progress.next_reflection,
            })
            .to_string())
        })
    }
}
