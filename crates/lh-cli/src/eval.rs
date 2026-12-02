//! `lh eval temporal` (spec: temporal, "Evaluation set"): accuracy of the rules alone, the
//! model alone and the full pipeline (rules first, the model only for spans the rules leave)
//! on `temporal-ru-en`, per category.

use std::path::Path;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use lh_models::{ChatRequest, Client, ErrorKind, Message, Reasoning, StopReason};
use lh_time::eval::{Case, Score, Verdict, load, matches, run_rules};
use lh_time::parse::parse_rules;
use lh_time::{TemporalExpr, context, fallback};

/// The set in this repository, built into the binary.
const SET: &str = include_str!("../../../evals/temporal-ru-en.jsonl");

/// The full pipeline must reach this accuracy (spec).
const PIPELINE_TARGET: f64 = 0.98;

pub struct Options<'a> {
    pub file: Option<&'a Path>,
    pub rules_only: bool,
    pub model: Option<&'a str>,
    /// Run the model alone on every case, not only on those the pipeline sends to it.
    pub baseline_all: bool,
    /// Only the full pipeline: no model-alone request for the cases the rules leave.
    pub pipeline_only: bool,
    /// Deadline of one model request (default: the fallback's, [`fallback::DEADLINE`]).
    pub deadline: Option<Duration>,
    pub verbose: bool,
}

/// What the model requests of a run cost (add-generation-limits): latency of the answered
/// ones, and how many hit the deadline, were cut as degenerate or failed otherwise.
#[derive(Default)]
struct Stats {
    /// Seconds per request that got an answer (valid or not).
    answered: Vec<f64>,
    /// Longest request, answered or not.
    max: f64,
    timeouts: usize,
    degenerate: usize,
    errors: usize,
    /// Answers cut at the token limit.
    truncated: usize,
    output_tokens: Vec<u64>,
}

impl Stats {
    fn report(&self, deadline: Duration) -> String {
        let mut t = self.answered.clone();
        t.sort_by(f64::total_cmp);
        let pct = |p: f64| -> f64 {
            if t.is_empty() {
                return 0.0;
            }
            // nearest rank
            let i = ((p * t.len() as f64).ceil() as usize).clamp(1, t.len()) - 1;
            t[i]
        };
        let tokens = if self.output_tokens.is_empty() {
            "n/a".to_string()
        } else {
            format!(
                "{:.0}",
                self.output_tokens.iter().sum::<u64>() as f64 / self.output_tokens.len() as f64
            )
        };
        format!(
            "model latency: {} answered, p50 {:.1} s, p95 {:.1} s, max {:.1} s (all requests); timeouts {} (deadline {} s), degenerate {}, other errors {}, cut at max_tokens {}, output tokens avg {}\n",
            t.len(),
            pct(0.5),
            pct(0.95),
            self.max,
            self.timeouts,
            deadline.as_secs_f64(),
            self.degenerate,
            self.errors,
            self.truncated,
            tokens,
        )
    }
}

fn fail(msg: impl std::fmt::Display) -> ExitCode {
    eprintln!("error: {msg}");
    ExitCode::from(2)
}

/// One extraction request: the span (or the whole text) with the case's context and facts.
async fn extract(
    client: &Client,
    model: &str,
    deadline: Duration,
    c: &Case,
    span: &str,
    stats: &mut Stats,
) -> Result<Option<TemporalExpr>, String> {
    let now = c.now()?.to_zoned_datetime(c.zone()?);
    let prefs = c.preferences()?;
    let line = context::now_line(&now, &prefs, c.language());
    let facts = fallback::annotate_facts(&c.facts, &now, &prefs);
    let req = ChatRequest {
        model: model.to_string(),
        system: Some(fallback::SYSTEM.to_string()),
        messages: vec![Message::user(&fallback::prompt(
            &line, &facts, &c.text, span,
        ))],
        response_schema: Some(fallback::schema()),
        // the same bounded request as the daemon's fallback: no thinking, deterministic,
        // short, with a deadline (a timeout is a miss, not a hang)
        reasoning: Some(Reasoning::Off),
        temperature: Some(fallback::TEMPERATURE),
        max_tokens: Some(fallback::MAX_TOKENS),
        deadline: Some(deadline),
        ..ChatRequest::default()
    };
    let started = Instant::now();
    let result = client.complete(req).await;
    let secs = started.elapsed().as_secs_f64();
    stats.max = stats.max.max(secs);
    let a = match result {
        Ok(a) => a,
        Err(e) => {
            match e.kind {
                ErrorKind::Timeout => stats.timeouts += 1,
                ErrorKind::DegenerateOutput => stats.degenerate += 1,
                _ => stats.errors += 1,
            }
            return Err(format!("[{}] {}", e.kind.as_str(), e.message));
        }
    };
    stats.answered.push(secs);
    if a.stop == Some(StopReason::MaxTokens) {
        stats.truncated += 1;
    }
    if let Some(n) = a.usage.and_then(|u| u.output_tokens) {
        stats.output_tokens.push(n);
    }
    fallback::parse_answer(&a.text, &facts)
}

async fn model_verdict(
    client: &Client,
    model: &str,
    deadline: Duration,
    c: &Case,
    span: &str,
    stats: &mut Stats,
) -> Verdict {
    match extract(client, model, deadline, c, span, stats).await {
        Err(e) => Verdict::Fail(format!("model error: {e}")),
        Ok(None) => Verdict::Fail("the model found no expression".into()),
        Ok(Some(e)) => {
            let r = c.resolve(&e);
            if matches(&r, &c.expect) {
                Verdict::Pass
            } else {
                Verdict::Fail(format!(
                    "model expr {} → {} (expected {})",
                    e.to_json(),
                    match &r {
                        Ok(r) => r.to_json(c.language()).to_string(),
                        Err(e) => format!("error: {e}"),
                    },
                    c.expect
                ))
            }
        }
    }
}

fn show(verbose: bool, label: &str, c: &Case, v: &Verdict) {
    if !verbose || *v == Verdict::Pass {
        return;
    }
    match v {
        Verdict::NotCovered(spans) => {
            println!(
                "  [{label}] {} `{}`: not covered: {}",
                c.id,
                c.text,
                spans.join(" | ")
            )
        }
        Verdict::Fail(why) => println!("  [{label}] {} `{}`: {why}", c.id, c.text),
        Verdict::Pass => {}
    }
}

pub async fn temporal(o: Options<'_>) -> ExitCode {
    let text = match o.file {
        Some(p) => match std::fs::read_to_string(p) {
            Ok(t) => t,
            Err(e) => return fail(format!("cannot read {}: {e}", p.display())),
        },
        None => SET.to_string(),
    };
    let cases = match load(&text) {
        Ok(c) => c,
        Err(e) => return fail(e),
    };
    let client = match (o.rules_only, o.model) {
        (false, Some(_)) => match crate::models::client() {
            Ok(c) => Some(c),
            Err(e) => return fail(e),
        },
        _ => None,
    };
    let mut rules = Score::default();
    let mut covered = Score::default();
    let mut pipeline = Score::default();
    let mut model_only = Score::default();
    let mut requests = 0usize;
    let deadline = o.deadline.unwrap_or(fallback::DEADLINE);
    let mut stats = Stats::default();
    for c in &cases {
        let v = run_rules(c);
        rules.add(&c.category, v == Verdict::Pass);
        if c.rules {
            covered.add(&c.category, v == Verdict::Pass);
        }
        show(o.verbose, "rules", c, &v);
        let (Some(client), Some(model)) = (&client, o.model) else {
            continue;
        };
        // full pipeline: the rules' answer when they cover the text, else the model on the
        // span they leave
        let pv = match &v {
            Verdict::NotCovered(_) => {
                let span = parse_rules(&c.text)
                    .model_span(&c.text)
                    .map(|s| s.text)
                    .unwrap_or_else(|| c.text.clone());
                requests += 1;
                let mv = model_verdict(client, model, deadline, c, &span, &mut stats).await;
                if !o.baseline_all && !o.pipeline_only {
                    // the model alone, on the whole text, for the same cases
                    requests += 1;
                    let bv = model_verdict(client, model, deadline, c, &c.text, &mut stats).await;
                    model_only.add(&c.category, bv == Verdict::Pass);
                    show(o.verbose, "model", c, &bv);
                }
                mv
            }
            other => other.clone(),
        };
        pipeline.add(&c.category, pv == Verdict::Pass);
        show(o.verbose, "pipeline", c, &pv);
        if o.baseline_all {
            requests += 1;
            let bv = model_verdict(client, model, deadline, c, &c.text, &mut stats).await;
            model_only.add(&c.category, bv == Verdict::Pass);
            show(o.verbose, "model", c, &bv);
        }
    }
    println!("temporal-ru-en: {} cases", cases.len());
    print!("{}", rules.table("rules only (every case)"));
    print!(
        "{}",
        covered.table("rules on the rule-covered subset (must be 100%)")
    );
    // an empty rule-covered subset (a set of model cases only) misses nothing
    let rules_miss = covered.total().1 > 0 && covered.accuracy() < 1.0;
    let mut ok = !rules_miss;
    if let Some(model) = o.model.filter(|_| !o.rules_only) {
        let (_, n) = model_only.total();
        if !o.pipeline_only {
            print!(
                "{}",
                model_only.table(&format!("model only: {model} ({n} cases)"))
            );
        }
        print!(
            "{}",
            pipeline.table(&format!("full pipeline: rules + {model}"))
        );
        println!("model requests: {requests}");
        print!("{}", stats.report(deadline));
        if pipeline.accuracy() < PIPELINE_TARGET {
            eprintln!(
                "full pipeline accuracy {:.1}% is below {:.0}%",
                100.0 * pipeline.accuracy(),
                100.0 * PIPELINE_TARGET
            );
            ok = false;
        }
    }
    if !ok {
        if rules_miss {
            eprintln!("the rules miss cases they must cover (run with --verbose)");
        }
        return ExitCode::from(1);
    }
    ExitCode::SUCCESS
}
