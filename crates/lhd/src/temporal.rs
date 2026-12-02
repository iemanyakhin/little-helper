//! The temporal engine in the daemon (spec: temporal; add-temporal-engine design §3–§5): the
//! "now" context of model calls, user time rules read from memory, text resolution with the
//! model fallback for spans the rules do not cover, and the answer post-check.

use std::sync::Arc;
use std::time::Duration;

use futures::StreamExt;
use jiff::ZonedDateTime;
use jiff::tz::TimeZone;
use lh_memory::search::SearchOptions;
use lh_memory::{Filter, Kind};
use lh_models::{ChatRequest, Event, Message, Reasoning};
use lh_time::parse::parse_rules;
use lh_time::{Lang, Prefs, TemporalExpr, context, fallback, resolve::Resolution};
use serde_json::{Value, json};

use crate::memory::Memory;
use crate::settings::Settings;
use crate::store::Clock;
use crate::threads::ModelClient;

/// Longest wait for a fallback extraction: the request's own deadline plus a margin, in case a
/// model client does not enforce it.
const FALLBACK_TIMEOUT: Duration = Duration::from_secs(fallback::DEADLINE.as_secs() + 5);

/// At most this many known facts go into a fallback prompt.
const FALLBACK_FACTS: usize = 5;

/// What the temporal engine needs from the daemon: the clock, live settings (zone,
/// preferences, default model), memory (user rules, known facts) and the model client.
pub struct TimeCtx {
    pub clock: Clock,
    pub settings: Settings,
    pub memory: Arc<Memory>,
    pub models: Arc<dyn ModelClient>,
}

/// One resolved expression.
pub struct Resolved {
    pub text: String,
    pub expr: TemporalExpr,
    /// `rules` or `model`.
    pub source: &'static str,
    pub result: Result<Resolution, String>,
}

impl TimeCtx {
    /// The user's zone: `time.tz` in settings, else the system zone.
    pub fn zone(&self) -> TimeZone {
        match self.settings.current().time.tz.as_deref().map(str::trim) {
            Some(name) if !name.is_empty() => TimeZone::get(name).unwrap_or_else(|e| {
                tracing::warn!(
                    "settings time.tz `{name}` is not an IANA zone ({e}); using the system zone"
                );
                TimeZone::system()
            }),
            _ => TimeZone::system(),
        }
    }

    pub fn now(&self) -> ZonedDateTime {
        let t = jiff::Timestamp::from_microsecond((self.clock)())
            .unwrap_or_else(|_| jiff::Timestamp::now());
        t.to_zoned_datetime(self.zone())
    }

    /// Defaults, then `time.prefs` from settings, then the user's time rules in memory (facts
    /// of kind `rule` with a `[time-rule]` marker; spec: temporal, "Ambiguity is asked once").
    pub async fn prefs(&self) -> Prefs {
        let mut p = Prefs::default();
        if let Some(v) = self.settings.current().time.prefs
            && let Err(e) = p.apply_json(&v)
        {
            tracing::warn!("settings time.prefs ignored: {e}");
        }
        match self
            .memory
            .list(Filter {
                kind: Some(Kind::Rule),
                text: Some(lh_time::prefs::RULE_MARKER.to_string()),
                ..Filter::default()
            })
            .await
        {
            Ok(rules) => {
                for f in rules {
                    p.apply_rule_text(&f.text);
                }
            }
            Err(e) => tracing::warn!("time rules unavailable: {e}"),
        }
        p
    }

    /// The context block of a model call: the "now" line, and the three-week calendar when the
    /// latest user message has a temporal expression (spec: temporal, "Now context").
    pub async fn context_block(&self, user_text: &str) -> String {
        let now = self.now();
        let prefs = self.prefs().await;
        let lang = if user_text.trim().is_empty() {
            Lang::Ru
        } else {
            Lang::detect(user_text)
        };
        let mut s = context::now_line(&now, &prefs, lang);
        if parse_rules(user_text).has_temporal() {
            s.push('\n');
            s.push_str(&context::calendar_block(&now, &prefs, lang));
        }
        s
    }

    /// Resolve every temporal expression of `text`: rules first; spans they do not cover go to
    /// the default model with the strict expression schema, and its answer is resolved by code.
    /// `local_only`: the caller runs on a local model, so the text may hold private facts and
    /// is never sent to a model that is not local (tune-temporal-fallback, "Fallback keeps
    /// local conversations local").
    pub async fn resolve_text(
        &self,
        text: &str,
        local_only: bool,
    ) -> Result<Vec<Resolved>, String> {
        self.resolve_text_at(text, self.now(), local_only).await
    }

    /// [`TimeCtx::resolve_text`] against another "now", e.g. the capture time of an Inbox item
    /// (add-tasks-clarify: "завтра" written yesterday means today).
    pub async fn resolve_text_at(
        &self,
        text: &str,
        now: ZonedDateTime,
        local_only: bool,
    ) -> Result<Vec<Resolved>, String> {
        let zone = now.time_zone().clone();
        let prefs = self.prefs().await;
        let parsed = parse_rules(text);
        let resolve = |e: &TemporalExpr| lh_time::resolve(e, now.timestamp(), &zone, &prefs);
        if let Some(span) = parsed.model_span(text) {
            let expr = self
                .extract(text, &span.text, &now, &prefs, local_only)
                .await?;
            let Some(expr) = expr else {
                return Ok(Vec::new());
            };
            return Ok(vec![Resolved {
                text: span.text,
                result: resolve(&expr),
                expr,
                source: "model",
            }]);
        }
        Ok(parsed
            .found
            .into_iter()
            .map(|f| Resolved {
                result: resolve(&f.expr),
                text: f.text,
                expr: f.expr,
                source: "rules",
            })
            .collect())
    }

    /// One structured-output call for an uncovered span. Known facts that mention the span's
    /// words go along (never private ones).
    async fn extract(
        &self,
        text: &str,
        span: &str,
        now: &ZonedDateTime,
        prefs: &Prefs,
        local_only: bool,
    ) -> Result<Option<TemporalExpr>, String> {
        let Some(model) = self.settings.default_model() else {
            return Err(format!(
                "the rules do not cover `{span}` and no default model is set to extract it; pass `expr` instead"
            ));
        };
        if local_only && !self.models.is_local(&model) {
            return Err(format!(
                "the rules do not cover `{span}`, and this conversation runs on a local model, so the phrase is not sent to the default model {model} (not local); pass `expr` instead"
            ));
        }
        let facts: Vec<String> = match self
            .memory
            .search(
                span,
                SearchOptions {
                    limit: FALLBACK_FACTS,
                    include_history: false,
                    include_private: false,
                },
            )
            .await
        {
            Ok(found) => found
                .into_iter()
                .filter(|f| !f.fact.private)
                .map(|f| f.fact.text)
                .collect(),
            Err(e) => {
                tracing::warn!("memory search for a time span failed: {e}");
                Vec::new()
            }
        };
        let facts = fallback::annotate_facts(&facts, now, prefs);
        let line = context::now_line(now, prefs, Lang::detect(text));
        let req = ChatRequest {
            model: model.clone(),
            system: Some(fallback::SYSTEM.to_string()),
            messages: vec![Message::user(&fallback::prompt(&line, &facts, text, span))],
            response_schema: Some(fallback::schema()),
            // a fast, bounded answer: thinking models (Ollama qwen3*) never finish otherwise, and
            // a local runner can loop or stall (add-generation-limits)
            reasoning: Some(Reasoning::Off),
            temperature: Some(fallback::TEMPERATURE),
            max_tokens: Some(fallback::MAX_TOKENS),
            deadline: Some(fallback::DEADLINE),
            ..ChatRequest::default()
        };
        let answer = tokio::time::timeout(FALLBACK_TIMEOUT, collect(self.models.stream(req)))
            .await
            .map_err(|_| format!("no answer from {model} within {FALLBACK_TIMEOUT:?}"))??;
        fallback::parse_answer(&answer, &facts)
    }
}

/// The final text of one model call, or its error.
pub async fn collect(mut s: futures::stream::BoxStream<'static, Event>) -> Result<String, String> {
    let mut text = String::new();
    while let Some(ev) = s.next().await {
        match ev {
            Event::TextDelta(t) => text.push_str(&t),
            Event::Done(_) => return Ok(text),
            Event::Error(e) => return Err(format!("{}: {}", e.kind.as_str(), e.message)),
            _ => {}
        }
    }
    Err("model stream ended without a result".into())
}

/// Tool output for resolved expressions, with what to ask when one is ambiguous.
pub fn resolved_json(items: &[Resolved], now: &ZonedDateTime, lang: Lang) -> Value {
    let results: Vec<Value> = items
        .iter()
        .map(|r| {
            let mut v = match &r.result {
                Ok(res) => res.to_json(lang),
                Err(e) => json!({"error": e}),
            };
            v["text"] = json!(r.text);
            v["source"] = json!(r.source);
            v["expr"] = r.expr.to_json();
            if let Ok(Resolution::Ambiguous {
                candidates,
                rule: Some(rule),
                ..
            }) = &r.result
            {
                let options: Vec<Value> = candidates
                    .iter()
                    .zip(&rule.values)
                    .map(|(c, val)| {
                        json!({
                            "value": c.primary(),
                            "rule_marker": lh_time::prefs::rule_marker(&rule.key, val),
                        })
                    })
                    .collect();
                v["rule_options"] = json!(options);
            }
            if matches!(r.result, Ok(Resolution::Ambiguous { .. })) {
                v["instruction"] = json!(AMBIGUOUS_HINT);
            }
            v
        })
        .collect();
    json!({
        "now": lh_time::resolve::iso(now),
        "tz": now.time_zone().iana_name().unwrap_or("UTC"),
        "results": results,
    })
}

/// What the model does with an ambiguous result.
pub const AMBIGUOUS_HINT: &str = "Ambiguous: do not pick one yourself. Ask the user one short question with the candidates. When the user answers and the case has rule_options, ask whether to remember this as a general rule; if they agree, call memory_remember with kind `rule` and a short text that ends with the chosen option's rule_marker, so it resolves without asking next time.";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hint_names_the_rule_kind() {
        assert!(AMBIGUOUS_HINT.contains("kind `rule`"));
    }
}
