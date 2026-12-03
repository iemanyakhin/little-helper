//! `inbox_add` (spec: tasks-capture, "Agent capture tool"): risk `write`, scoped to the
//! `productivity` module; the approval shows the exact text and the suggested date.

use lh_core::tr;
use std::sync::Arc;

use futures::future::BoxFuture;
use lh_proto::Risk;
use serde_json::{Value, json};

use super::{Tool, ToolCtx};
use crate::inbox::{Capture, Inbox, MAX_TEXT_CHARS, THREAD_CHANNEL, suggest_at};

pub struct InboxAdd(pub Arc<Inbox>);

fn text_arg(args: &Value) -> Result<String, String> {
    let t = args
        .get("text")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    if t.is_empty() {
        return Err("`text` must not be empty".into());
    }
    if t.chars().count() > MAX_TEXT_CHARS {
        return Err(format!("`text` is longer than {MAX_TEXT_CHARS} characters"));
    }
    Ok(t)
}

impl Tool for InboxAdd {
    fn name(&self) -> &str {
        "inbox_add"
    }

    fn description(&self) -> &str {
        "Put one item into the user's Inbox (it runs at once; the user can undo it). Use it when the user asks to add something to their tasks, to-dos or Inbox, or to capture a thought for later. Write the item as the user said it, in the user's language, keeping any time phrase (\"купить подарок маме до пятницы\"); do not compute dates yourself: the Inbox suggests a date from the text by code. One call per item. Returns {id, text, suggested_due}."
    }

    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "text": {"type": "string", "description": "The item, as the user said it."}
            },
            "required": ["text"],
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
        let lang = ctx.lang;
        let text = text_arg(args)?;
        let mut d = tr!(lang, "approval.inbox_add", text = text);
        // Rules only, at the current time and default preferences: a preview for the card.
        let (s, _) = suggest_at(&text, &self.0.now(), &lh_time::Prefs::default());
        if let Some(s) = s
            && let Some(disp) = s.display
        {
            d.push('\n');
            d.push_str(&tr!(
                lang,
                "approval.suggested_date",
                date = disp,
                phrase = s.text
            ));
        }
        Ok(Some(d))
    }

    fn call<'a>(&'a self, args: Value, ctx: &'a ToolCtx) -> BoxFuture<'a, Result<String, String>> {
        Box::pin(async move {
            let text = text_arg(&args)?;
            let item = self
                .0
                .capture(Capture {
                    text,
                    channel: THREAD_CHANNEL.into(),
                    reference: Some(ctx.thread_id.clone()).filter(|t| !t.is_empty()),
                    attachments: Vec::new(),
                })
                .await
                .map_err(|e| e.to_string())?;
            ctx.done.push(
                tr!(ctx.lang, "done.inbox_add", text = item.text),
                Some(crate::undo::UndoOp::InboxDelete {
                    id: item.id.clone(),
                }),
            );
            Ok(json!({
                "id": item.id,
                "text": item.text,
                "suggested_due": item.suggested_due,
            })
            .to_string())
        })
    }
}
