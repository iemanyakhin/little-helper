//! `plan_link_propose` (change add-gantt, spec: plan-gantt "Model-inferred links need
//! confirmation"): the model suggests that one task waits for another. Nothing changes in the
//! lists: the link is stored as a proposal, drawn dashed on the plan and becomes a dependency
//! only when the user confirms it. So the call runs without a card.

use std::sync::Arc;

use futures::future::BoxFuture;
use lh_proto::Risk;
use lh_proto::plan::LinkProposal;
use serde_json::{Value, json};

use super::{Tool, ToolCtx};
use crate::plans::Plans;

pub struct PlanLinkPropose(pub Arc<Plans>);

fn s(args: &Value, k: &str) -> Option<String> {
    args.get(k)
        .and_then(Value::as_str)
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

impl Tool for PlanLinkPropose {
    fn name(&self) -> &str {
        "plan_link_propose"
    }

    fn description(&self) -> &str {
        "Suggest a dependency between two task items: `task_id` cannot start before `blocked_by` is done. The suggestion is shown dashed on the plan and needs the user's confirmation; it changes nothing by itself. Use task ids from tasks_list or diagram_data, and give a short reason."
    }

    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "task_id": {"type": "string", "description": "The item that waits."},
                "blocked_by": {"type": "string", "description": "The item that must be done first."},
                "reason": {"type": "string"}
            },
            "required": ["task_id", "blocked_by"],
            "additionalProperties": false
        })
    }

    fn risk(&self) -> Risk {
        Risk::Write
    }

    fn without_asking(&self, _args: &Value, _ctx: &ToolCtx) -> bool {
        true
    }

    fn call<'a>(&'a self, args: Value, ctx: &'a ToolCtx) -> BoxFuture<'a, Result<String, String>> {
        Box::pin(async move {
            let p = LinkProposal {
                task_id: s(&args, "task_id").ok_or("task_id is required")?,
                blocked_by: s(&args, "blocked_by").ok_or("blocked_by is required")?,
                reason: s(&args, "reason"),
            };
            let saved = self.0.propose_link(p).await.map_err(|e| e.to_string())?;
            ctx.done.push(
                match ctx.lang {
                    lh_core::i18n::Lang::Ru => "Предложил зависимость — подтвердите её на плане",
                    lh_core::i18n::Lang::En => "Suggested a dependency — confirm it on the plan",
                },
                None,
            );
            Ok(json!({"proposed": saved, "status": "proposed"}).to_string())
        })
    }
}
