//! Clarify tools (spec: tasks-clarify, "Agent clarify tools"), scoped to the `productivity`
//! module: `inbox_list` and `inbox_clarify` (risk `read`), `inbox_process` (risk `write`; the
//! approval shows exactly what will be created).

use lh_core::i18n::Lang;
use std::sync::Arc;

use futures::future::BoxFuture;
use lh_proto::{AcceptRequest, ClarifyEdit, PartEdit, Risk};
use serde_json::{Value, json};

use super::{Tool, ToolCtx};
use crate::clarify::{Clarify, describe};

/// The card for the model: every part.
fn card_text(s: &lh_proto::ClarifySuggestion) -> String {
    let parts = s.all_parts();
    if parts.len() == 1 {
        return describe(&parts[0].fields, false, Lang::En);
    }
    parts
        .iter()
        .enumerate()
        .map(|(i, p)| format!("Part {}:\n{}", i + 1, describe(&p.fields, false, Lang::En)))
        .collect::<Vec<_>>()
        .join("\n")
}

fn id_arg(args: &Value) -> Result<String, String> {
    let id = args.get("id").and_then(Value::as_str).unwrap_or("").trim();
    if id.is_empty() {
        return Err("`id` must not be empty".into());
    }
    Ok(id.to_string())
}

/// `inbox_list`: Inbox items with their fresh suggestions.
pub struct InboxList(pub Arc<Clarify>);

impl Tool for InboxList {
    fn name(&self) -> &str {
        "inbox_list"
    }

    fn description(&self) -> &str {
        "List the items waiting in the user's Inbox (oldest first), each with its suggestion if one was made. Use it when the user wants to go through or clarify the Inbox. Returns [{id, text, captured, suggested_due?, suggestion?}]."
    }

    fn parameters(&self) -> Value {
        json!({"type": "object", "properties": {}, "additionalProperties": false})
    }

    fn risk(&self) -> Risk {
        Risk::Read
    }

    /// Items may come from mail or messengers.
    fn untrusted_output(&self) -> bool {
        true
    }

    fn call<'a>(
        &'a self,
        _args: Value,
        _ctx: &'a ToolCtx,
    ) -> BoxFuture<'a, Result<String, String>> {
        Box::pin(async move {
            let items = self
                .0
                .inbox()
                .list(Some("inbox"))
                .await
                .map_err(|e| e.to_string())?;
            let cards = self.0.cards().await.map_err(|e| e.to_string())?;
            let out: Vec<Value> = items
                .into_iter()
                .map(|it| {
                    let s = cards
                        .iter()
                        .find(|c| c.item.id == it.id)
                        .map(|c| &c.suggestion);
                    json!({
                        "id": it.id,
                        "text": it.text,
                        "captured": it.created_at,
                        "suggested_due": it.suggested_due,
                        "suggestion": s,
                    })
                })
                .collect();
            Ok(Value::Array(out).to_string())
        })
    }
}

/// `inbox_clarify {id}`: compute and store a suggestion (a model call; no user data changes).
pub struct InboxClarify(pub Arc<Clarify>);

impl Tool for InboxClarify {
    fn name(&self) -> &str {
        "inbox_clarify"
    }

    fn description(&self) -> &str {
        "Make a suggestion for one Inbox item (split into parts when it holds several independent actions): whether it is actionable, its kind (action, project, waiting, someday, reference, trash), the next action, context, project, due date (computed by code from the item's time phrase), estimate and energy. Show the suggestion to the user and ask them to accept, change or reject it; then call inbox_process. Changes nothing by itself."
    }

    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {"id": {"type": "string", "description": "Inbox item id from inbox_list."}},
            "required": ["id"],
            "additionalProperties": false
        })
    }

    fn risk(&self) -> Risk {
        Risk::Read
    }

    fn untrusted_output(&self) -> bool {
        true
    }

    fn call<'a>(&'a self, args: Value, _ctx: &'a ToolCtx) -> BoxFuture<'a, Result<String, String>> {
        Box::pin(async move {
            let id = id_arg(&args)?;
            let card = self.0.clarify(&id).await.map_err(|e| e.to_string())?;
            Ok(json!({
                "id": card.item.id,
                "text": card.item.text,
                "suggestion": card.suggestion,
                "card": card_text(&card.suggestion),
            })
            .to_string())
        })
    }
}

/// `inbox_process {id, …edits, done?}`: accept the item's suggestion with the user's changes.
pub struct InboxProcess(pub Arc<Clarify>);

fn edit_arg(args: &Value) -> ClarifyEdit {
    let s = |k: &str| args.get(k).and_then(Value::as_str).map(str::to_string);
    ClarifyEdit {
        kind: s("kind"),
        next_action: s("next_action"),
        project: s("project"),
        context: s("context"),
        due: s("due"),
        waiting_on: s("waiting_on"),
        energy: s("energy"),
        estimate_min: args
            .get("estimate_min")
            .and_then(Value::as_u64)
            .map(|n| n.min(1440) as u32),
    }
}

fn done_arg(args: &Value) -> bool {
    args.get("done").and_then(Value::as_bool).unwrap_or(false)
}

/// Top-level edits are part 1; `parts: [{part, …edits, done}]` edits single parts.
fn request_arg(args: &Value) -> Result<AcceptRequest, String> {
    let mut parts = Vec::new();
    for p in args
        .get("parts")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let part = p
            .get("part")
            .and_then(Value::as_u64)
            .ok_or("each entry of `parts` needs `part` (1-based)")? as usize;
        parts.push(PartEdit {
            part,
            edit: edit_arg(p),
            done: done_arg(p),
            remember_rule: false,
        });
    }
    Ok(AcceptRequest {
        edit: edit_arg(args),
        done: done_arg(args),
        remember_rule: false,
        parts,
    })
}

impl Tool for InboxProcess {
    fn name(&self) -> &str {
        "inbox_process"
    }

    fn description(&self) -> &str {
        "Process one Inbox item: accept its suggestion (from inbox_clarify), with the changes the user asked for, and create the action, project, waiting item, someday item or reference, or trash it. Give only the fields the user changed; an empty string clears a field. `due` is an ISO date or a phrase like \"в пятницу\" (code computes the date; never compute it yourself). `done`: the user already did this two-minute action. A split suggestion creates all its parts at once; change one part with `parts: [{part: N, …}]` (kind trash drops it). The user approves the result first."
    }

    fn parameters(&self) -> Value {
        let s = |d: &str| json!({"type": "string", "description": d});
        let edits = json!({
            "kind": {"type": "string", "enum": lh_proto::CLARIFY_KINDS},
            "next_action": s("Next physical action, verb first."),
            "project": s("Desired outcome of the project it belongs to."),
            "context": s("e.g. @телефон"),
            "due": s("ISO date/datetime or a time phrase; empty to clear."),
            "waiting_on": s("Person, for kind waiting."),
            "energy": {"type": "string", "enum": ["low", "medium", "high", ""]},
            "estimate_min": {"type": "integer", "minimum": 0},
            "done": {"type": "boolean"}
        });
        let mut part = edits.clone();
        part["part"] =
            json!({"type": "integer", "minimum": 1, "description": "1-based part number."});
        let mut props = edits;
        props["id"] = s("Inbox item id.");
        props["parts"] = json!({
            "type": "array",
            "description": "Changes to single parts of a split suggestion (top-level fields change part 1). Kind trash drops a part.",
            "items": {"type": "object", "properties": part, "required": ["part"], "additionalProperties": false}
        });
        json!({
            "type": "object",
            "properties": props,
            "required": ["id"],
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
        let id = id_arg(args)?;
        let req = request_arg(args)?;
        self.0
            .preview(&id, &req, ctx.lang)
            .map(Some)
            .map_err(|e| e.to_string())
    }

    fn call<'a>(&'a self, args: Value, _ctx: &'a ToolCtx) -> BoxFuture<'a, Result<String, String>> {
        Box::pin(async move {
            let id = id_arg(&args)?;
            let o = self
                .0
                .accept(&id, request_arg(&args)?)
                .await
                .map_err(|e| e.to_string())?;
            let mut out = json!({
                "inbox_status": o.inbox.status,
                "item": o.item,
                "project": o.project,
            });
            if !o.items.is_empty() {
                out["items"] = json!(o.items);
                out["projects"] = json!(o.projects);
            }
            Ok(out.to_string())
        })
    }
}
