//! People tools for the model (change add-people-v0; spec: people, "People tools"):
//! `people_search` and `person_show` (risk `read`; private persons and private details only for
//! local models), `interaction_add` (risk `write`: the user approves the exact record).

use std::sync::Arc;

use futures::future::BoxFuture;
use lh_memory::people::{Directory, EntityKind, Resolution, fold_name};
use lh_proto::Risk;
use lh_proto::people::{InteractionSource, NewInteraction};
use serde_json::{Value, json};

use super::{Tool, ToolCtx};
use crate::people::People;

fn s(args: &Value, k: &str) -> Option<String> {
    args.get(k)
        .and_then(Value::as_str)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// `people_search {query?}`.
pub struct PeopleSearch(pub Arc<People>);

impl Tool for PeopleSearch {
    fn name(&self) -> &str {
        "people_search"
    }

    fn description(&self) -> &str {
        "Find people (and organizations, topics) the user knows by a name, alias or email part. Returns id, name, other names, last contact date and days since it (computed by code), open waiting items. Private people are returned only to local models. Use person_show for one person's facts and history."
    }

    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "query": {"type": "string", "description": "Part of a name; empty lists everyone."},
                "kind": {"type": "string", "enum": ["person", "org", "topic", "all"], "description": "Default person."}
            },
            "additionalProperties": false
        })
    }

    fn risk(&self) -> Risk {
        Risk::Read
    }

    fn call<'a>(&'a self, args: Value, ctx: &'a ToolCtx) -> BoxFuture<'a, Result<String, String>> {
        Box::pin(async move {
            let list = self
                .0
                .list(s(&args, "kind").as_deref(), s(&args, "query").as_deref())
                .await
                .map_err(|e| e.to_string())?;
            let mut hidden = 0;
            let people: Vec<Value> = list
                .people
                .into_iter()
                .filter(|p| {
                    let ok = ctx.model_local || !p.private;
                    hidden += usize::from(!ok);
                    ok
                })
                .take(50)
                .map(|p| {
                    json!({
                        "id": p.id, "kind": p.kind, "name": p.name, "aliases": p.aliases,
                        "last_contact": p.last_contact, "days_since_contact": p.days_since_contact,
                        "contact_count": p.contact_count, "open_waiting": p.open_waiting,
                        "next_meeting": p.next_meeting,
                    })
                })
                .collect();
            let mut out = json!({"today": list.today, "people": people});
            if hidden > 0 {
                out["private_hidden"] = json!(hidden);
                out["note"] = json!(
                    "Private people are shown only to a local model; the user can mark a person non-private."
                );
            }
            Ok(out.to_string())
        })
    }
}

/// `person_show {name}`.
pub struct PersonShow(pub Arc<People>);

impl Tool for PersonShow {
    fn name(&self) -> &str {
        "person_show"
    }

    fn description(&self) -> &str {
        "Show one person the user knows (by id, name or alias): other names, last contact (computed by code: «N дней назад»), facts with sources, recent meetings and conversations, open waiting items, upcoming calendar meetings. Private people and private facts are shown only to local models."
    }

    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {"name": {"type": "string", "description": "Id, name or alias."}},
            "required": ["name"],
            "additionalProperties": false
        })
    }

    fn risk(&self) -> Risk {
        Risk::Read
    }

    fn call<'a>(&'a self, args: Value, ctx: &'a ToolCtx) -> BoxFuture<'a, Result<String, String>> {
        Box::pin(async move {
            let name = s(&args, "name").ok_or("`name` must not be empty")?;
            let snap = self.0.snapshot().await.map_err(|e| e.to_string())?;
            let id = People::pick(&snap.dir, &name, None).map_err(|e| e.to_string())?;
            snap.card_for_model(&id, ctx.model_local).ok_or_else(|| {
                format!(
                    "«{name}» is private: details about this person go only to a local model. Tell the user; they can switch to a local model or mark the person non-private."
                )
            })
        })
    }
}

/// `interaction_add {people, kind?, when?, note?}`.
pub struct InteractionAdd(pub Arc<People>);

fn people_arg(args: &Value) -> Vec<String> {
    args.get("people")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

impl InteractionAdd {
    /// Names resolved now (exact or case forms); errors for unknown or ambiguous ones.
    fn resolve(&self, args: &Value) -> Result<Vec<String>, String> {
        let names = people_arg(args);
        if names.is_empty() {
            return Err("`people` must name at least one person".into());
        }
        let dir = Directory::new(
            self.0
                .memory_graph()
                .entities()
                .map_err(|e| e.to_string())?,
        );
        names
            .iter()
            .map(|n| match dir.resolve(n, Some(EntityKind::Person)) {
                Resolution::One(id) => Ok(dir.get(&id).map(|e| e.name.clone()).unwrap_or(id)),
                Resolution::None => Err(format!(
                    "«{n}» is not a known person; ask the user to add them first (lh people add) or use another name"
                )),
                Resolution::Many(ids) => Err(format!(
                    "«{n}» matches several people ({}); ask the user which one and pass the id",
                    ids.iter()
                        .filter_map(|i| dir.get(i))
                        .map(|e| format!("{} = {}", e.name, e.id))
                        .collect::<Vec<_>>()
                        .join(", ")
                )),
            })
            .collect()
    }
}

impl Tool for InteractionAdd {
    fn name(&self) -> &str {
        "interaction_add"
    }

    fn description(&self) -> &str {
        "Record that the user met, talked to or messaged known people (it is recorded at once; the user can undo it). The date is computed by code from `when` (a phrase such as «вчера», or YYYY-MM-DD; default today). Use people_search first to find names or ids."
    }

    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "people": {"type": "array", "items": {"type": "string"}, "description": "Ids or names of known people."},
                "kind": {"type": "string", "enum": ["meeting", "conversation", "message"]},
                "when": {"type": "string", "description": "Time phrase from the user, or YYYY-MM-DD."},
                "note": {"type": "string", "description": "One short sentence about the contact."}
            },
            "required": ["people"],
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
        let names = self.resolve(args)?;
        let kind = match s(args, "kind").as_deref() {
            Some("meeting") => "встреча",
            Some("message") => "сообщение",
            _ => "разговор",
        };
        let mut d = format!("Записать: {kind} — {}", names.join(", "));
        if let Some(w) = s(args, "when") {
            d.push_str(&format!("\nкогда: {w}"));
        }
        if let Some(n) = s(args, "note") {
            d.push_str(&format!("\nзаметка: {n}"));
        }
        Ok(Some(d))
    }

    fn call<'a>(&'a self, args: Value, ctx: &'a ToolCtx) -> BoxFuture<'a, Result<String, String>> {
        Box::pin(async move {
            self.resolve(&args)?;
            let v = self
                .0
                .add_interaction(NewInteraction {
                    kind: s(&args, "kind"),
                    people: people_arg(&args),
                    date: None,
                    when: s(&args, "when"),
                    note: s(&args, "note").unwrap_or_default(),
                    source: Some(InteractionSource::Chat {
                        thread_id: ctx.thread_id.clone(),
                        seq: ctx.event_seq,
                    }),
                })
                .await
                .map_err(|e| e.to_string())?;
            let names: Vec<String> = v.people.iter().map(|p| p.name.clone()).collect();
            ctx.done.push(
                lh_core::tr!(ctx.lang, "done.interaction_add", people = names.join(", ")),
                Some(crate::undo::UndoOp::InteractionDelete { id: v.id.clone() }),
            );
            Ok(
                json!({"interaction_id": v.id, "date": v.date, "kind": v.kind, "people": names})
                    .to_string(),
            )
        })
    }
}

/// Whether a name looks like a person the composer search should list (folded substring).
pub fn name_matches(names: &[String], q: &str) -> bool {
    let q = fold_name(q);
    q.is_empty() || names.iter().any(|n| fold_name(n).contains(&q))
}
