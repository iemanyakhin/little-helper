//! Task list tools (spec: tasks-lists, "Agent list tools"), scoped to the `productivity`
//! module: `tasks_now` and `tasks_list` (risk `read`), `task_add` and `task_update` (risk
//! `write`; the approval shows the exact item or change, dates computed by code).

use lh_core::{i18n, tr};
use std::sync::Arc;

use futures::future::BoxFuture;
use lh_proto::{DeferRequest, MoveRequest, NewTask, Risk, SuggestedDate, TaskItem, TaskPatch};
use serde_json::{Value, json};

use super::{Tool, ToolCtx};
use crate::tasks::{NowQuery, Tasks};

fn s(args: &Value, k: &str) -> Option<String> {
    args.get(k).and_then(Value::as_str).map(str::to_string)
}

fn id_arg(args: &Value) -> Result<String, String> {
    let id = s(args, "id").unwrap_or_default().trim().to_string();
    if id.is_empty() {
        return Err("`id` must not be empty".into());
    }
    Ok(id)
}

fn estimate_arg(args: &Value) -> Option<u32> {
    args.get("estimate_min")
        .and_then(Value::as_u64)
        .map(|n| n.min(1440) as u32)
}

/// A list id (`next`, `waiting`, …) as the user sees it; unknown ids as they are.
pub fn list_name(lang: i18n::Lang, id: &str) -> String {
    match id {
        "next" | "waiting" | "someday" | "reference" => {
            i18n::t(lang, &format!("list.{id}")).to_string()
        }
        _ => id.to_string(),
    }
}

fn date_text(d: &SuggestedDate) -> String {
    let v = d
        .display
        .clone()
        .or_else(|| d.value.clone())
        .unwrap_or_default();
    if d.text.is_empty() || d.text == v {
        v
    } else {
        format!("{v} («{}»)", d.text)
    }
}

/// Compact item for tool results.
fn item_json(it: &TaskItem) -> Value {
    json!({
        "id": it.id,
        "title": it.title,
        "status": it.status,
        "contexts": it.contexts,
        "project_id": it.project_id,
        "energy": it.energy,
        "estimate_min": it.estimate_min,
        "due": it.due.as_ref().and_then(|d| d.value.clone()),
        "defer_until": it.defer_until.as_ref().and_then(|d| d.value.clone()),
        "waiting_on": it.waiting_on,
    })
}

/// `tasks_now {context?, time?, energy?, limit?}`.
pub struct TasksNow(pub Arc<Tasks>);

impl Tool for TasksNow {
    fn name(&self) -> &str {
        "tasks_now"
    }

    fn description(&self) -> &str {
        "Answer \"what should I do now?\": the user's next actions ranked by code for the current context, available time and energy (overdue and due-soon first, then oldest), with reasons, plus projects that have no next action (suggest one). Pass what the user said: context like @телефон, time like 15m or 1h, energy low/medium/high. Returns {now, actions:[{item, project, reasons}], total, stalled_projects}."
    }

    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "context": {"type": "string", "description": "e.g. @телефон; several separated by commas."},
                "time": {"type": "string", "description": "Available time, e.g. 15m, 1h, 1h30m."},
                "energy": {"type": "string", "enum": ["low", "medium", "high"]},
                "limit": {"type": "integer", "minimum": 1, "maximum": 50}
            },
            "additionalProperties": false
        })
    }

    fn risk(&self) -> Risk {
        Risk::Read
    }

    /// Item titles may come from mail or messengers through the Inbox.
    fn untrusted_output(&self) -> bool {
        true
    }

    fn call<'a>(&'a self, args: Value, _ctx: &'a ToolCtx) -> BoxFuture<'a, Result<String, String>> {
        Box::pin(async move {
            let q = NowQuery {
                contexts: s(&args, "context").into_iter().collect(),
                time: s(&args, "time"),
                energy: s(&args, "energy"),
                limit: args
                    .get("limit")
                    .and_then(Value::as_u64)
                    .map(|n| n as usize),
            };
            let a = self.0.what_now(&q).await.map_err(|e| e.to_string())?;
            let actions: Vec<Value> = a
                .actions
                .iter()
                .map(|r| {
                    json!({
                        "item": item_json(&r.item),
                        "project": r.project.as_ref().map(|p| p.outcome.clone()),
                        "reasons": r.reasons,
                    })
                })
                .collect();
            let stalled: Vec<Value> = a
                .stalled_projects
                .iter()
                .map(|p| json!({"id": p.id, "outcome": p.outcome}))
                .collect();
            Ok(json!({
                "now": a.now,
                "filters": a.filters,
                "actions": actions,
                "total": a.total,
                "stalled_projects": stalled,
            })
            .to_string())
        })
    }
}

/// `tasks_list {list, context?}`.
pub struct TasksList(pub Arc<Tasks>);

impl Tool for TasksList {
    fn name(&self) -> &str {
        "tasks_list"
    }

    fn description(&self) -> &str {
        "Read one of the user's task lists: next (next actions grouped by context), projects (with next-action counts; stalled = no next action), waiting (with follow-up dates, overdue flagged) or someday."
    }

    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "list": {"type": "string", "enum": ["next", "projects", "waiting", "someday"]},
                "context": {"type": "string", "description": "Only this context (list next)."}
            },
            "required": ["list"],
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
            let t = &self.0;
            let e = |e: crate::tasks::TasksError| e.to_string();
            let v = match s(&args, "list").as_deref() {
                Some("next") => {
                    let l = t
                        .next_list(s(&args, "context").as_deref(), false)
                        .await
                        .map_err(e)?;
                    let groups: Vec<Value> = l
                        .groups
                        .iter()
                        .map(|g| {
                            json!({
                                "context": g.context,
                                "items": g.items.iter().map(item_json).collect::<Vec<_>>(),
                            })
                        })
                        .collect();
                    json!({"groups": groups})
                }
                Some("projects") => {
                    let r = t.project_rows("active").await.map_err(e)?;
                    let rows: Vec<Value> = r
                        .projects
                        .iter()
                        .map(|r| {
                            json!({
                                "id": r.project.id,
                                "outcome": r.project.outcome,
                                "next_actions": r.next_actions,
                                "waiting": r.waiting,
                                "stalled": r.stalled,
                            })
                        })
                        .collect();
                    json!({"projects": rows})
                }
                Some("waiting") => {
                    let w = t.waiting().await.map_err(e)?;
                    let rows: Vec<Value> = w
                        .items
                        .iter()
                        .map(|r| json!({"item": item_json(&r.item), "overdue": r.overdue}))
                        .collect();
                    json!({"items": rows})
                }
                Some("someday") => {
                    let l = t.someday().await.map_err(e)?;
                    json!({
                        "items": l.items.iter().map(item_json).collect::<Vec<_>>(),
                        "projects": l.projects.iter().map(|p| json!({"id": p.id, "outcome": p.outcome})).collect::<Vec<_>>(),
                    })
                }
                other => {
                    return Err(format!(
                        "unknown list `{}`; expected next, projects, waiting or someday",
                        other.unwrap_or("")
                    ));
                }
            };
            Ok(v.to_string())
        })
    }
}

/// `task_add {title, list?, context?, project?, due?, defer_until?, energy?, estimate_min?,
/// waiting_on?}`.
pub struct TaskAdd(pub Arc<Tasks>);

fn new_task(args: &Value) -> Result<NewTask, String> {
    let title = s(args, "title").unwrap_or_default();
    if title.trim().is_empty() {
        return Err("`title` must not be empty".into());
    }
    Ok(NewTask {
        title,
        list: s(args, "list"),
        notes: None,
        contexts: s(args, "context")
            .map(|c| c.split(',').map(str::to_string).collect())
            .unwrap_or_default(),
        project_id: None,
        project: s(args, "project"),
        energy: s(args, "energy"),
        estimate_min: estimate_arg(args),
        due: s(args, "due"),
        defer_until: s(args, "defer_until"),
        waiting_on: s(args, "waiting_on"),
    })
}

/// A task with no project given goes to the thread's project (spec: composer-context).
fn with_thread_project(mut t: NewTask, ctx: &ToolCtx) -> NewTask {
    if t.project.is_none() && t.project_id.is_none() {
        t.project_id = ctx.project_id.clone();
    }
    t
}

impl Tool for TaskAdd {
    fn name(&self) -> &str {
        "task_add"
    }

    fn description(&self) -> &str {
        "Add one task directly to a list (it runs at once; the user can undo it): list next (default), waiting (needs waiting_on), someday or reference. Title: the next physical action, verb first, in the user's language. project: the outcome it belongs to (found or created). due and defer_until: an ISO date or the time phrase as the user said it (\"в пятницу\"); code computes the date, never compute it yourself. For raw thoughts to sort later use inbox_add instead."
    }

    fn parameters(&self) -> Value {
        let st = |d: &str| json!({"type": "string", "description": d});
        json!({
            "type": "object",
            "properties": {
                "title": st("The action, verb first."),
                "list": {"type": "string", "enum": ["next", "waiting", "someday", "reference"]},
                "context": st("e.g. @телефон"),
                "project": st("Desired outcome of its project."),
                "due": st("ISO date/datetime or a time phrase."),
                "defer_until": st("Hide until then: ISO date or a time phrase."),
                "energy": {"type": "string", "enum": ["low", "medium", "high"]},
                "estimate_min": {"type": "integer", "minimum": 1},
                "waiting_on": st("Person, for list waiting.")
            },
            "required": ["title"],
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
        let f = |k: &'static str| i18n::t(lang, k);
        let t = with_thread_project(new_task(args)?, ctx);
        let mut out = vec![tr!(lang, "approval.task_add", title = t.title.trim())];
        out.push(format!(
            "{}: {}",
            f("field.list"),
            list_name(lang, t.list.as_deref().unwrap_or("next"))
        ));
        if !t.contexts.is_empty() {
            out.push(format!("{}: {}", f("field.context"), t.contexts.join(", ")));
        }
        if let Some(p) = &t.project {
            out.push(format!("{}: {p}", f("field.project")));
        } else if let Some(id) = &t.project_id {
            let outcome = self
                .0
                .get_project_sync(id)
                .map(|p| p.outcome)
                .map_err(|e| e.to_string())?;
            out.push(format!(
                "{}: {}",
                f("field.project"),
                tr!(lang, "approval.thread_project", outcome = outcome)
            ));
        }
        for (label, v) in [
            ("field.due", &t.due),
            ("field.hidden_until", &t.defer_until),
        ] {
            if let Some(v) = v
                && let Some(d) = self.0.preview_date(v).map_err(|e| e.to_string())?
            {
                out.push(format!("{}: {}", f(label), date_text(&d)));
            }
        }
        if let Some(w) = &t.waiting_on {
            out.push(format!("{}: {w}", f("field.waiting_on")));
        }
        if let Some(e) = &t.energy {
            out.push(format!("{}: {e}", f("field.energy")));
        }
        if let Some(m) = t.estimate_min {
            out.push(format!(
                "{}: {}",
                f("field.estimate"),
                tr!(lang, "value.minutes", n = m)
            ));
        }
        Ok(Some(out.join("\n")))
    }

    fn call<'a>(&'a self, args: Value, ctx: &'a ToolCtx) -> BoxFuture<'a, Result<String, String>> {
        Box::pin(async move {
            let it = self
                .0
                .create(with_thread_project(new_task(&args)?, ctx))
                .await
                .map_err(|e| e.to_string())?;
            ctx.done.push(
                tr!(ctx.lang, "done.task_add", title = it.title),
                Some(crate::undo::UndoOp::TaskDelete {
                    id: it.id.clone(),
                    updated_at: it.updated_at.clone(),
                }),
            );
            Ok(item_json(&it).to_string())
        })
    }
}

/// `task_update {id, done? | list? (+waiting_on) | defer_until? | edits}`.
pub struct TaskUpdate(pub Arc<Tasks>);

enum Change {
    Complete,
    Move(MoveRequest),
    Defer(DeferRequest),
    Edit(TaskPatch, Option<String>),
}

const EDIT_KEYS: &[&str] = &[
    "title",
    "context",
    "project",
    "due",
    "energy",
    "estimate_min",
];

fn change(args: &Value) -> Result<Change, String> {
    let done = args.get("done").and_then(Value::as_bool).unwrap_or(false);
    let list = s(args, "list");
    let defer = s(args, "defer_until");
    let edits = EDIT_KEYS.iter().any(|k| args.get(*k).is_some())
        || (list.is_none() && args.get("waiting_on").is_some());
    let n = [done, list.is_some(), defer.is_some(), edits]
        .iter()
        .filter(|b| **b)
        .count();
    if n == 0 {
        return Err("nothing to change: give done, list, defer_until or fields to edit".into());
    }
    if n > 1 {
        return Err("one change per call: done, list, defer_until or edits".into());
    }
    if done {
        return Ok(Change::Complete);
    }
    if let Some(list) = list {
        return Ok(Change::Move(MoveRequest {
            list,
            waiting_on: s(args, "waiting_on"),
        }));
    }
    if let Some(until) = defer {
        return Ok(Change::Defer(DeferRequest { until: Some(until) }));
    }
    Ok(Change::Edit(
        TaskPatch {
            title: s(args, "title"),
            notes: None,
            contexts: s(args, "context").map(|c| {
                c.split(',')
                    .map(str::to_string)
                    .filter(|c| !c.trim().is_empty())
                    .collect()
            }),
            project_id: None,
            energy: s(args, "energy"),
            estimate_min: estimate_arg(args),
            due: s(args, "due"),
            waiting_on: s(args, "waiting_on"),
            waiting_person_id: None,
            planned_start: None,
        },
        s(args, "project"),
    ))
}

impl Tool for TaskUpdate {
    fn name(&self) -> &str {
        "task_update"
    }

    fn description(&self) -> &str {
        "Change one task (it runs at once; the user can undo it), one kind of change per call: done=true completes it; list moves it (next, waiting with waiting_on, someday, reference, trashed; a done task reopens with next); defer_until hides it until a date (ISO or the user's phrase; empty clears); or edit fields (title, context, project outcome of an existing project, due, energy, estimate_min, waiting_on; empty string clears). Dates are computed by code. After completing, if the result says project_stalled, propose the project's next action."
    }

    fn parameters(&self) -> Value {
        let st = |d: &str| json!({"type": "string", "description": d});
        json!({
            "type": "object",
            "properties": {
                "id": st("Task id."),
                "done": {"type": "boolean"},
                "list": {"type": "string", "enum": lh_proto::MOVE_LISTS},
                "waiting_on": st("Person (list waiting) or a new person."),
                "defer_until": st("ISO date or a time phrase; empty clears."),
                "title": st("New title."),
                "context": st("e.g. @дом; empty clears."),
                "project": st("Outcome of an existing project; empty unlinks."),
                "due": st("ISO date/datetime or a time phrase; empty clears."),
                "energy": {"type": "string", "enum": ["low", "medium", "high", ""]},
                "estimate_min": {"type": "integer", "minimum": 0}
            },
            "required": ["id"],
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
        let f = |k: &'static str| i18n::t(lang, k);
        let id = id_arg(args)?;
        let it = self.0.get_sync(&id).map_err(|e| e.to_string())?;
        let what = match change(args)? {
            Change::Complete => tr!(lang, "approval.task_complete", title = it.title),
            Change::Move(m) => {
                let who = m
                    .waiting_on
                    .or(it.waiting_on.clone())
                    .filter(|_| m.list == "waiting")
                    .map(|w| format!(" ({w})"))
                    .unwrap_or_default();
                tr!(
                    lang,
                    "approval.task_move",
                    list = list_name(lang, &m.list),
                    who = who,
                    title = it.title
                )
            }
            Change::Defer(d) => match self
                .0
                .preview_date(d.until.as_deref().unwrap_or(""))
                .map_err(|e| e.to_string())?
            {
                Some(d) => tr!(
                    lang,
                    "approval.task_hide",
                    date = date_text(&d),
                    title = it.title
                ),
                None => tr!(lang, "approval.task_unhide", title = it.title),
            },
            Change::Edit(p, project) => {
                let mut out = vec![tr!(lang, "approval.task_edit", title = it.title)];
                if let Some(v) = &p.title {
                    out.push(format!("{} → {v}", f("field.title")));
                }
                if let Some(v) = &p.contexts {
                    out.push(format!("{} → {}", f("field.context"), v.join(", ")));
                }
                if let Some(v) = &project {
                    out.push(format!("{} → {v}", f("field.project")));
                }
                if let Some(v) = &p.due {
                    let d = self.0.preview_date(v).map_err(|e| e.to_string())?;
                    out.push(format!(
                        "{} → {}",
                        f("field.due"),
                        d.as_ref()
                            .map(date_text)
                            .unwrap_or_else(|| f("value.none").into())
                    ));
                }
                if let Some(v) = &p.energy {
                    out.push(format!("{} → {v}", f("field.energy")));
                }
                if let Some(v) = p.estimate_min {
                    out.push(format!(
                        "{} → {}",
                        f("field.estimate"),
                        tr!(lang, "value.minutes", n = v)
                    ));
                }
                if let Some(v) = &p.waiting_on {
                    out.push(format!("{} → {v}", f("field.waiting_on")));
                }
                out.join("\n")
            }
        };
        Ok(Some(what))
    }

    fn call<'a>(&'a self, args: Value, ctx: &'a ToolCtx) -> BoxFuture<'a, Result<String, String>> {
        Box::pin(async move {
            let id = id_arg(&args)?;
            let t = &self.0;
            let e = |e: crate::tasks::TasksError| e.to_string();
            let before = t.get(&id).await.map_err(e)?;
            let mut key = "done.task_update";
            let out = match change(&args)? {
                Change::Complete => {
                    key = "done.task_complete";
                    let c = t.complete(&id).await.map_err(e)?;
                    json!({
                        "item": item_json(&c.item),
                        "project": c.project.as_ref().map(|p| p.outcome.clone()),
                        "project_stalled": c.project_stalled,
                    })
                }
                Change::Move(m) => item_json(&t.move_to(&id, m).await.map_err(e)?),
                Change::Defer(d) => item_json(&t.defer(&id, d).await.map_err(e)?),
                Change::Edit(mut p, project) => {
                    if let Some(o) = project {
                        p.project_id = Some(if o.trim().is_empty() {
                            String::new()
                        } else {
                            t.project_id_by_outcome(&o).await.map_err(e)?
                        });
                    }
                    item_json(&t.patch(&id, p).await.map_err(e)?)
                }
            };
            let after = t.get(&id).await.map_err(e)?;
            if after.updated_at != before.updated_at {
                ctx.done.push(
                    tr!(ctx.lang, key, title = after.title),
                    Some(crate::undo::UndoOp::TaskRestore {
                        before: Box::new(before),
                        updated_at: after.updated_at,
                    }),
                );
            }
            Ok(out.to_string())
        })
    }
}
