//! OpenAI Responses API (`POST {base}/responses`, `stream: true`).

use std::collections::BTreeMap;

use serde_json::{Value, json};

use super::{
    HttpRequest, Protocol, StreamParser, classify_code, common_headers, error_fields, join,
    merge_extra, parse_args, reasoning, stream_ended_early, strict_compatible,
};
use crate::config::{ProtocolKind, ProviderConfig};
use crate::sse::SseEvent;
use crate::{
    ChatRequest, Event, ModelError, Part, Role, Secret, StopReason, ToolCall, ToolChoice, Usage,
};

pub struct Responses;

fn input_items(req: &ChatRequest) -> Vec<Value> {
    let mut items = Vec::new();
    for m in &req.messages {
        let mut text = String::new();
        let flush = |text: &mut String, items: &mut Vec<Value>| {
            if text.is_empty() {
                return;
            }
            let role = match m.role {
                Role::Assistant => "assistant",
                _ => "user",
            };
            items.push(json!({"role": role, "content": std::mem::take(text)}));
        };
        for p in &m.parts {
            match p {
                Part::Text(t) => text.push_str(t),
                Part::ToolCall(c) => {
                    flush(&mut text, &mut items);
                    items.push(json!({
                        "type": "function_call",
                        "call_id": c.id,
                        "name": c.name,
                        "arguments": c.args.to_string(),
                    }));
                }
                Part::ToolResult {
                    call_id,
                    content,
                    is_error,
                } => {
                    flush(&mut text, &mut items);
                    let output = if *is_error {
                        format!("error: {content}")
                    } else {
                        content.clone()
                    };
                    items.push(json!({
                        "type": "function_call_output",
                        "call_id": call_id,
                        "output": output,
                    }));
                }
            }
        }
        flush(&mut text, &mut items);
    }
    items
}

impl Protocol for Responses {
    fn kind(&self) -> ProtocolKind {
        ProtocolKind::OpenaiResponses
    }

    fn build(&self, req: &ChatRequest, model: &str, cfg: &ProviderConfig) -> HttpRequest {
        let mut body = json!({
            "model": model,
            "stream": true,
            "store": false,
            "input": input_items(req),
        });
        let b = body.as_object_mut().expect("object");
        if let Some(s) = &req.system {
            b.insert("instructions".into(), json!(s));
        }
        if !req.tools.is_empty() {
            let tools: Vec<Value> = req
                .tools
                .iter()
                .map(|t| {
                    json!({
                        "type": "function",
                        "name": t.name,
                        "description": t.description,
                        "parameters": t.parameters,
                        "strict": false,
                    })
                })
                .collect();
            b.insert("tools".into(), json!(tools));
        }
        if let Some(c) = &req.tool_choice {
            let v = match c {
                ToolChoice::Auto => json!("auto"),
                ToolChoice::None => json!("none"),
                ToolChoice::Required => json!("required"),
                ToolChoice::Tool(name) => json!({"type": "function", "name": name}),
            };
            b.insert("tool_choice".into(), v);
        }
        if let Some(n) = req.max_tokens {
            b.insert("max_output_tokens".into(), json!(n));
        }
        if let Some(t) = req.temperature {
            b.insert("temperature".into(), json!(t));
        }
        if let Some(t) = req.top_p {
            b.insert("top_p".into(), json!(t));
        }
        // `req.stop` is ignored: the Responses API has no stop sequences.
        if let Some(r) = reasoning(req, model, cfg) {
            b.insert("reasoning".into(), json!({"effort": r.effort()}));
        }
        if let Some(schema) = &req.response_schema {
            b.insert(
                "text".into(),
                json!({"format": {"type": "json_schema", "name": "result", "schema": schema, "strict": strict_compatible(schema)}}),
            );
        }
        merge_extra(&mut body, &req.extra);
        HttpRequest {
            url: join(&cfg.base_url, "/responses"),
            headers: common_headers(cfg),
            body,
        }
    }

    fn auth(&self, key: &Secret) -> (&'static str, String) {
        ("authorization", format!("Bearer {}", key.expose()))
    }

    fn parser(&self, _req: &ChatRequest) -> Box<dyn StreamParser> {
        Box::new(Parser::default())
    }
}

#[derive(Default)]
struct Parser {
    /// Function calls in progress, by output index: (call_id, name, arguments so far).
    calls: BTreeMap<u64, (String, String, String)>,
    saw_tool_call: bool,
    done: bool,
}

fn usage(response: &Value) -> Option<Usage> {
    let u = response.get("usage").filter(|u| u.is_object())?;
    Some(Usage {
        input_tokens: u.get("input_tokens").and_then(Value::as_u64),
        output_tokens: u.get("output_tokens").and_then(Value::as_u64),
    })
}

impl Parser {
    fn finish(&mut self, response: &Value, stop: StopReason) -> Vec<Event> {
        self.done = true;
        let mut out: Vec<Event> = usage(response).map(Event::Usage).into_iter().collect();
        out.push(Event::Done(stop));
        out
    }
}

impl StreamParser for Parser {
    fn event(&mut self, ev: &SseEvent) -> Vec<Event> {
        if self.done {
            return vec![];
        }
        let Ok(v) = serde_json::from_str::<Value>(&ev.data) else {
            return vec![];
        };
        let ty = v.get("type").and_then(Value::as_str).unwrap_or(&ev.event);
        let idx = v.get("output_index").and_then(Value::as_u64).unwrap_or(0);
        let s = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        match ty {
            "response.output_text.delta" => {
                let d = s(&v, "delta");
                if d.is_empty() {
                    vec![]
                } else {
                    vec![Event::TextDelta(d)]
                }
            }
            "response.output_item.added" => {
                let item = &v["item"];
                if item["type"] == "function_call" {
                    self.calls.insert(
                        idx,
                        (s(item, "call_id"), s(item, "name"), s(item, "arguments")),
                    );
                }
                vec![]
            }
            "response.function_call_arguments.delta" => {
                if let Some(c) = self.calls.get_mut(&idx) {
                    c.2.push_str(&s(&v, "delta"));
                }
                vec![]
            }
            "response.output_item.done" => {
                let item = &v["item"];
                if item["type"] != "function_call" {
                    return vec![];
                }
                let (mut id, mut name, mut args) = self.calls.remove(&idx).unwrap_or_default();
                // The done item is authoritative when it carries the fields.
                for (dst, k) in [
                    (&mut id, "call_id"),
                    (&mut name, "name"),
                    (&mut args, "arguments"),
                ] {
                    let val = s(item, k);
                    if !val.is_empty() {
                        *dst = val;
                    }
                }
                self.saw_tool_call = true;
                match parse_args(&name, &args) {
                    Ok(args) => vec![Event::ToolCall(ToolCall { id, name, args })],
                    Err(e) => {
                        self.done = true;
                        vec![Event::Error(e)]
                    }
                }
            }
            "response.completed" => {
                let stop = if self.saw_tool_call {
                    StopReason::ToolUse
                } else {
                    StopReason::EndTurn
                };
                self.finish(&v["response"], stop)
            }
            "response.incomplete" => {
                let r = &v["response"];
                let stop = if r["incomplete_details"]["reason"] == "max_output_tokens" {
                    StopReason::MaxTokens
                } else {
                    StopReason::Other
                };
                self.finish(r, stop)
            }
            "response.failed" | "error" => {
                self.done = true;
                let src = if ty == "error" {
                    &v
                } else {
                    &v["response"]["error"]
                };
                let (code, message) = error_fields(src);
                vec![Event::Error(ModelError::new(
                    classify_code(&code, &message),
                    format!("{code}: {message}"),
                ))]
            }
            _ => vec![],
        }
    }

    fn end(&mut self) -> Vec<Event> {
        if self.done {
            vec![]
        } else {
            self.done = true;
            vec![stream_ended_early()]
        }
    }
}
