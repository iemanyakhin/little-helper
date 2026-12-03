//! `reminder_add {text, when?}` (spec: reminders, "Explicit reminder by a phrase"): risk
//! `write`; the approval shows the reminder and its moment computed by code. Not scoped to a
//! module: explicit reminders work with the productivity module off.

use std::sync::Arc;

use futures::future::BoxFuture;
use lh_core::tr;
use lh_proto::Risk;
use lh_proto::reminders::NewReminder;
use serde_json::{Value, json};

use super::{Tool, ToolCtx};
use crate::reminders::{Reminders, when_text};

pub struct ReminderAdd(pub Arc<Reminders>);

fn req(args: &Value) -> NewReminder {
    let s = |k: &str| args.get(k).and_then(Value::as_str).map(str::to_string);
    NewReminder {
        text: s("text").unwrap_or_default(),
        when: s("when").filter(|w| !w.trim().is_empty()),
    }
}

impl Tool for ReminderAdd {
    fn name(&self) -> &str {
        "reminder_add"
    }

    fn description(&self) -> &str {
        "Set a reminder the user asked for («напомни завтра в 10 позвонить Олегу»); it is set at once; the user can undo it. text: what to remind of, in the user's words, without the time. when: the time phrase exactly as the user said it («завтра в 10», «в пятницу вечером») or an ISO date/datetime; code computes the moment, never compute it yourself. The reminder comes in the app and in Telegram when that channel is on."
    }

    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "text": {"type": "string", "description": "What to remind of."},
                "when": {"type": "string", "description": "The time phrase as the user said it, or ISO."}
            },
            "required": ["text", "when"],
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
        let (text, phrase, due) = self
            .0
            .preview(&req(args), &lh_time::Prefs::default())
            .map_err(|e| e.to_string())?;
        let now = self.0.now_for_preview();
        let mut when = when_text(due, &now, lang);
        if when != phrase {
            when = format!("{when} («{phrase}»)");
        }
        let mut out = vec![
            tr!(lang, "approval.reminder_add", text = text),
            tr!(lang, "approval.reminder_when", when = when),
        ];
        if self.0.in_quiet_hours(due) {
            out.push(lh_core::i18n::t(lang, "approval.reminder_quiet").to_string());
        }
        Ok(Some(out.join("\n")))
    }

    fn call<'a>(&'a self, args: Value, ctx: &'a ToolCtx) -> BoxFuture<'a, Result<String, String>> {
        Box::pin(async move {
            let r = self.0.add(req(&args)).await.map_err(|e| e.to_string())?;
            let when = match r.due.parse::<jiff::Timestamp>() {
                Ok(t) => when_text(t, &self.0.now_for_preview(), ctx.lang),
                Err(_) => r.when_text.clone().unwrap_or_else(|| r.due.clone()),
            };
            ctx.done.push(
                tr!(ctx.lang, "done.reminder_add", when = when, text = r.text),
                Some(crate::undo::UndoOp::ReminderCancel { id: r.id.clone() }),
            );
            Ok(json!({"id": r.id, "text": r.text, "due": r.due, "status": r.status}).to_string())
        })
    }
}
