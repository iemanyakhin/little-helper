//! OpenAI Chat Completions (`POST {base}/chat/completions`, `stream: true`): Kimi, OpenRouter,
//! Ollama and other OpenAI-compatible servers.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use super::{
    HttpRequest, Protocol, StreamParser, classify_code, common_headers, error_fields, join,
    merge_extra, parse_args, reasoning, strict_compatible,
};
use crate::config::{ProtocolKind, ProviderConfig};
use crate::sse::SseEvent;
use crate::{
    ChatRequest, ErrorKind, Event, ModelError, Part, Role, Secret, StopReason, ToolCall,
    ToolChoice, Usage,
};

pub struct ChatCompletions;

fn messages(req: &ChatRequest) -> Vec<Value> {
    let mut out = Vec::new();
    if let Some(s) = &req.system {
        out.push(json!({"role": "system", "content": s}));
    }
    for m in &req.messages {
        match m.role {
            Role::User => {
                let text: String = m
                    .parts
                    .iter()
                    .filter_map(|p| match p {
                        Part::Text(t) => Some(t.as_str()),
                        _ => None,
                    })
                    .collect();
                out.push(json!({"role": "user", "content": text}));
            }
            Role::Assistant => {
                let mut text = String::new();
                let mut calls = Vec::new();
                for p in &m.parts {
                    match p {
                        Part::Text(t) => text.push_str(t),
                        Part::ToolCall(c) => calls.push(json!({
                            "id": c.id,
                            "type": "function",
                            "function": {"name": c.name, "arguments": c.args.to_string()},
                        })),
                        Part::ToolResult { .. } => {}
                    }
                }
                let mut msg = json!({"role": "assistant"});
                msg["content"] = if text.is_empty() {
                    Value::Null
                } else {
                    json!(text)
                };
                if !calls.is_empty() {
                    msg["tool_calls"] = json!(calls);
                }
                out.push(msg);
            }
            Role::Tool => {
                for p in &m.parts {
                    if let Part::ToolResult {
                        call_id,
                        content,
                        is_error,
                    } = p
                    {
                        let content = if *is_error {
                            format!("error: {content}")
                        } else {
                            content.clone()
                        };
                        out.push(
                            json!({"role": "tool", "tool_call_id": call_id, "content": content}),
                        );
                    }
                }
            }
        }
    }
    out
}

impl Protocol for ChatCompletions {
    fn kind(&self) -> ProtocolKind {
        ProtocolKind::ChatCompletions
    }

    fn build(&self, req: &ChatRequest, model: &str, cfg: &ProviderConfig) -> HttpRequest {
        let mut body = json!({
            "model": model,
            "stream": true,
            "stream_options": {"include_usage": true},
            "messages": messages(req),
        });
        let b = body.as_object_mut().expect("object");
        if !req.tools.is_empty() {
            let tools: Vec<Value> = req
                .tools
                .iter()
                .map(|t| {
                    json!({"type": "function", "function": {
                        "name": t.name, "description": t.description, "parameters": t.parameters,
                    }})
                })
                .collect();
            b.insert("tools".into(), json!(tools));
        }
        if let Some(c) = &req.tool_choice {
            let v = match c {
                ToolChoice::Auto => json!("auto"),
                ToolChoice::None => json!("none"),
                ToolChoice::Required => json!("required"),
                ToolChoice::Tool(name) => json!({"type": "function", "function": {"name": name}}),
            };
            b.insert("tool_choice".into(), v);
        }
        if let Some(n) = req.max_tokens {
            b.insert("max_tokens".into(), json!(n));
        }
        if let Some(t) = req.temperature {
            b.insert("temperature".into(), json!(t));
        }
        if let Some(t) = req.top_p {
            b.insert("top_p".into(), json!(t));
        }
        if !req.stop.is_empty() {
            b.insert("stop".into(), json!(req.stop));
        }
        // OpenAI's field; Ollama's OpenAI-compatible endpoint maps it to `think`
        // (`none` = `think: false`).
        if let Some(r) = reasoning(req, model, cfg) {
            b.insert("reasoning_effort".into(), json!(r.effort()));
        }
        if let Some(schema) = &req.response_schema {
            b.insert(
                "response_format".into(),
                json!({"type": "json_schema", "json_schema": {"name": "result", "schema": schema, "strict": strict_compatible(schema)}}),
            );
        }
        merge_extra(&mut body, &req.extra);
        HttpRequest {
            url: join(&cfg.base_url, "/chat/completions"),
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
    /// Tool calls by `index`: (id, name, arguments so far).
    calls: BTreeMap<u64, (String, String, String)>,
    usage: Option<Usage>,
    stop: Option<StopReason>,
    done: bool,
}

fn usage(u: &Value) -> Option<Usage> {
    u.is_object().then(|| Usage {
        input_tokens: u.get("prompt_tokens").and_then(Value::as_u64),
        output_tokens: u.get("completion_tokens").and_then(Value::as_u64),
    })
}

impl Parser {
    fn flush_calls(&mut self) -> Vec<Event> {
        let mut out = Vec::new();
        for (_, (id, name, raw)) in std::mem::take(&mut self.calls) {
            match parse_args(&name, &raw) {
                Ok(args) => out.push(Event::ToolCall(ToolCall { id, name, args })),
                Err(e) => {
                    self.done = true;
                    out.push(Event::Error(e));
                    return out;
                }
            }
        }
        out
    }

    fn finish(&mut self) -> Vec<Event> {
        let mut out = self.flush_calls();
        if self.done {
            return out;
        }
        self.done = true;
        out.extend(self.usage.map(Event::Usage));
        out.push(Event::Done(self.stop.unwrap_or(StopReason::Other)));
        out
    }

    fn error(&mut self, err: &Value) -> Vec<Event> {
        self.done = true;
        let (code, message) = error_fields(err);
        let kind = if code.is_empty() {
            ErrorKind::Server
        } else {
            classify_code(&code, &message)
        };
        vec![Event::Error(ModelError::new(
            kind,
            format!("in-stream error {code}: {message}"),
        ))]
    }
}

impl StreamParser for Parser {
    fn event(&mut self, ev: &SseEvent) -> Vec<Event> {
        if self.done {
            return vec![];
        }
        if ev.data.trim() == "[DONE]" {
            return self.finish();
        }
        let Ok(v) = serde_json::from_str::<Value>(&ev.data) else {
            return vec![];
        };
        if v.get("error").is_some_and(|e| !e.is_null()) {
            return self.error(&v);
        }
        if let Some(u) = v.get("usage").and_then(usage) {
            self.usage = Some(u);
        }
        let mut out = Vec::new();
        let Some(choice) = v["choices"].get(0) else {
            return out;
        };
        // Some servers (older Moonshot) report usage inside the choice.
        if let Some(u) = choice.get("usage").and_then(usage) {
            self.usage = Some(u);
        }
        let d = &choice["delta"];
        if let Some(t) = d["content"].as_str().filter(|t| !t.is_empty()) {
            out.push(Event::TextDelta(t.to_string()));
        }
        if let Some(calls) = d["tool_calls"].as_array() {
            for (n, c) in calls.iter().enumerate() {
                let idx = c["index"].as_u64().unwrap_or(n as u64);
                let entry = self.calls.entry(idx).or_default();
                if let Some(id) = c["id"].as_str().filter(|s| !s.is_empty()) {
                    entry.0 = id.to_string();
                }
                if let Some(name) = c["function"]["name"].as_str().filter(|s| !s.is_empty()) {
                    entry.1 = name.to_string();
                }
                if let Some(a) = c["function"]["arguments"].as_str() {
                    entry.2.push_str(a);
                }
            }
        }
        if let Some(r) = choice["finish_reason"].as_str() {
            if r == "error" {
                out.extend(
                    self.error(&json!({"error": {"code": "", "message": "finish_reason: error"}})),
                );
                return out;
            }
            self.stop = Some(match r {
                "stop" => StopReason::EndTurn,
                "tool_calls" | "function_call" => StopReason::ToolUse,
                "length" => StopReason::MaxTokens,
                _ => StopReason::Other,
            });
            out.extend(self.flush_calls());
        }
        out
    }

    fn end(&mut self) -> Vec<Event> {
        if self.done {
            return vec![];
        }
        if self.stop.is_some() {
            // Tolerate servers that omit `[DONE]` after a finish reason.
            return self.finish();
        }
        self.done = true;
        vec![super::stream_ended_early()]
    }
}
