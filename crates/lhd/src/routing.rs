//! Model routing (change add-model-routing; spec: model-routing; concept §5.8).
//!
//! Every model call of the daemon goes through [`Routed`], a [`ModelClient`] that asks the
//! [`Router`] which model to use. Rules, top to bottom:
//!
//! 1. What is asked: an explicit model; `auto` (the project's `policy.default_model` when it
//!    names a model, else the task's class); or `class:<c>`.
//! 2. Candidates: the explicit model, or the class chain of `policy.yaml` (`classes:`), or
//!    `default_model` when the class has no chain (for `private` only if it is local).
//! 3. Each candidate must pass, in order: privacy (a `local-only` project allows only local
//!    providers), use terms (a Kimi Code subscription key only in interactive turns; terms per
//!    provider or subscription kind in `keys:`), availability (provider configured, key or
//!    sign-in present), budget (when a daily or monthly limit is reached, models with a price in
//!    `usage.prices` are skipped).
//! 4. When nothing passes, cheaper classes are tried (`deep` → `default` → `fast` → `private`),
//!    and the decision is marked downgraded with a notice; with `budget.on_exceeded: block`
//!    there is no fallback for the budget.
//!
//! The decision is pure ([`decide`]) and table-tested; [`Router`] gathers the inputs (policy
//! file, project manifest, prices, spend from the journal as in `/v1/usage`, model facts) and
//! keeps the latest decisions for `GET /v1/routing`.
//!
//! Origin: thread turns run as `interactive` (app, CLI, Telegram), code tasks as `agent`;
//! everything else (scheduler, background extraction) defaults to `background`. The caller
//! states it with [`ROUTE`] (a task-local), so unmarked calls get the strictest terms.

use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::{Duration, Instant};

use futures::StreamExt;
use futures::future::BoxFuture;
use futures::stream::BoxStream;
use lh_models::{ChatRequest, ErrorKind, Event, ModelError};
use lh_proto::ProviderInfo;
use lh_proto::routing::{RouteDecision, RouteStep, RoutingPolicy, RoutingView, Spend};

use crate::settings::Settings;
use crate::threads::{ModelClient, ModelFacts, Threads};
use crate::workspaces::Workspaces;

/// File of the routing policy in the config directory.
pub const POLICY_FILE: &str = "policy.yaml";
/// The classes, strongest first (`private` = local only).
pub const CLASSES: [&str; 4] = ["deep", "default", "fast", "private"];
/// Task kinds with a built-in class.
pub const TASKS: [(&str, &str); 9] = [
    ("chat", "default"),
    ("code", "deep"),
    ("brief", "fast"),
    ("clarify", "fast"),
    ("extract", "private"),
    ("temporal", "fast"),
    ("review", "default"),
    ("goals", "default"),
    ("background", "fast"),
];
/// Classes of media work routed outside the chat-model chains (change add-voice-input):
/// `stt` — speech recognition, `tts` — reading aloud. Their chains hold engines, not chat
/// models.
pub const MEDIA_CLASSES: [&str; 2] = ["stt", "tts"];
/// The downloaded neural voices (Piper through sherpa-onnx, change simplify-voice-ux).
pub const TTS_PIPER: &str = "local/piper";
/// The system voices (`say` on macOS, espeak-ng on Linux; change add-tts).
pub const TTS_SYSTEM: &str = "local/system";
/// The on-device speech recognizer (whisper.cpp, ADR 0009); the default `stt` chain.
pub const STT_LOCAL: &str = "local/whisper";
/// End of the `stt` step that says only the model download is lacking.
pub const STT_NOT_DOWNLOADED: &str = "the speech model is not downloaded";
/// How long a spend total is reused.
const SPEND_TTL: Duration = Duration::from_secs(30);
/// Decisions kept for `GET /v1/routing`.
const RECENT: usize = 50;

/// Who is waiting for a model call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// The user is in the conversation (app, CLI, Telegram).
    Interactive,
    /// Work the user started that runs on its own (code tasks).
    Agent,
    /// Scheduled or automatic work (briefs, reminders, extraction).
    Background,
}

impl Origin {
    pub fn as_str(self) -> &'static str {
        match self {
            Origin::Interactive => "interactive",
            Origin::Agent => "agent",
            Origin::Background => "background",
        }
    }

    pub fn parse(s: &str) -> Option<Origin> {
        match s {
            "interactive" => Some(Origin::Interactive),
            "agent" => Some(Origin::Agent),
            "background" => Some(Origin::Background),
            _ => None,
        }
    }
}

/// What a model call is for, set by the caller around `ModelClient::stream`.
#[derive(Debug, Clone)]
pub struct RouteCtx {
    pub origin: Origin,
    pub task: String,
    /// Workspace project id of the thread or job.
    pub workspace: Option<String>,
}

impl Default for RouteCtx {
    fn default() -> Self {
        RouteCtx {
            origin: Origin::Background,
            task: "background".into(),
            workspace: None,
        }
    }
}

tokio::task_local! {
    /// The context of the model calls made inside the scope.
    pub static ROUTE: RouteCtx;
}

/// `strong` is an alias of `deep`.
pub fn normalize_class(c: &str) -> String {
    match c.trim() {
        "strong" => "deep".into(),
        c => c.to_string(),
    }
}

/// The class of a task kind: `tasks:` of the policy, else the built-in table, else `default`.
pub fn task_class(p: &RoutingPolicy, task: &str) -> String {
    if let Some(c) = p.tasks.get(task) {
        return normalize_class(c);
    }
    TASKS
        .iter()
        .find(|(t, _)| *t == task)
        .map(|(_, c)| c.to_string())
        .unwrap_or_else(|| "default".into())
}

/// A task kind for free text: a known kind as is, else words about code → `code`, about dates
/// → `temporal`, long or analytical requests → `deep` work (`code`'s class is not implied),
/// else `chat`.
pub fn classify(text: &str) -> String {
    let t = text.trim().to_lowercase();
    if TASKS.iter().any(|(k, _)| *k == t) {
        return t;
    }
    let has = |ws: &[&str]| ws.iter().any(|w| t.contains(w));
    if has(&[
        "код",
        "code",
        "bug",
        "баг",
        "тест",
        "test",
        "рефактор",
        "refactor",
        "compile",
        "rust",
        "функци",
        "function",
        "pull request",
        "commit",
    ]) {
        return "code".into();
    }
    if has(&[
        "когда",
        "какого числа",
        "дата",
        "date",
        "calendar",
        "календар",
    ]) {
        return "temporal".into();
    }
    if has(&[
        "проанализ",
        "analy",
        "стратег",
        "strategy",
        "исследован",
        "research",
        "сравни",
        "compare",
    ]) || t.chars().count() > 400
    {
        return "deep".into();
    }
    "chat".into()
}

/// Classes tried after `class` when none of its models may be used.
fn below(class: &str) -> &'static [&'static str] {
    match class {
        "deep" => &["default", "fast", "private"],
        "default" => &["fast", "private"],
        "fast" => &["private"],
        _ => &[],
    }
}

/// Use terms of a model's key: `keys:` by provider id, then by subscription kind, then the
/// built-in rule (Kimi Code subscription: `interactive`; everything else `any`).
pub fn term_for(p: &RoutingPolicy, f: &ModelFacts) -> String {
    if let Some(t) = p.keys.get(&f.provider) {
        return t.clone();
    }
    if let Some(s) = &f.subscription {
        if let Some(t) = p.keys.get(s) {
            return t.clone();
        }
        if s == "kimi-code" {
            return "interactive".into();
        }
    }
    "any".into()
}

fn allows(term: &str, origin: Origin) -> bool {
    match term {
        "interactive" => origin == Origin::Interactive,
        "agent" => origin != Origin::Background,
        _ => true,
    }
}

/// Check a policy file's values.
pub fn validate_policy(p: &RoutingPolicy) -> Result<(), String> {
    for (c, chain) in &p.classes {
        let c = normalize_class(c);
        if !CLASSES.contains(&c.as_str()) && !MEDIA_CLASSES.contains(&c.as_str()) {
            return Err(format!(
                "unknown class `{c}` in classes; use {}, {}",
                CLASSES.join(", "),
                MEDIA_CLASSES.join(", ")
            ));
        }
        for m in chain {
            if !m
                .split_once('/')
                .is_some_and(|(a, b)| !a.is_empty() && !b.is_empty())
            {
                return Err(format!(
                    "classes.{c}: `{m}` is not a model address <provider>/<model>"
                ));
            }
        }
    }
    for (t, c) in &p.tasks {
        if !CLASSES.contains(&normalize_class(c).as_str()) {
            return Err(format!("tasks.{t}: unknown class `{c}`"));
        }
    }
    for (k, t) in &p.keys {
        if !matches!(t.as_str(), "interactive" | "agent" | "any") {
            return Err(format!("keys.{k}: use interactive, agent or any"));
        }
    }
    for (name, v) in [
        ("budget.daily_usd", p.budget.daily_usd),
        ("budget.monthly_usd", p.budget.monthly_usd),
    ] {
        if let Some(v) = v
            && !(v.is_finite() && v >= 0.0)
        {
            return Err(format!("{name} must be a number ≥ 0"));
        }
    }
    if let Some(o) = &p.budget.on_exceeded
        && !matches!(o.as_str(), "downgrade" | "block")
    {
        return Err("budget.on_exceeded: use downgrade or block".into());
    }
    Ok(())
}

/// Read `policy.yaml`: `(policy, exists)`.
pub fn read_policy(path: &Path) -> Result<(RoutingPolicy, bool), String> {
    match std::fs::read_to_string(path) {
        Ok(t) if t.trim().is_empty() => Ok((RoutingPolicy::default(), true)),
        Ok(t) => {
            let p: RoutingPolicy =
                serde_norway::from_str(&t).map_err(|e| format!("{}: {e}", path.display()))?;
            validate_policy(&p).map_err(|e| format!("{}: {e}", path.display()))?;
            Ok((p, true))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok((RoutingPolicy::default(), false)),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

/// Everything [`decide`] needs besides the request.
pub struct Inputs<'a> {
    pub policy: &'a RoutingPolicy,
    pub origin: Origin,
    pub task: &'a str,
    pub workspace: Option<&'a str>,
    /// The project allows only local models.
    pub local_only: bool,
    /// The project's `policy.default_model` (`auto` or a model).
    pub project_default: Option<&'a str>,
    /// `default_model` of the settings.
    pub default_model: Option<&'a str>,
    /// A daily or monthly limit is reached.
    pub over_budget: bool,
    pub facts: &'a dyn Fn(&str) -> ModelFacts,
    /// The model has a non-zero price in `usage.prices`.
    pub priced: &'a dyn Fn(&str) -> bool,
}

fn step(rule: &str, detail: impl Into<String>) -> RouteStep {
    RouteStep {
        rule: rule.into(),
        detail: detail.into(),
    }
}

/// Why `m` may not be used, `None` when it may.
fn reject(m: &str, i: &Inputs) -> Option<(&'static str, String)> {
    let f = (i.facts)(m);
    if !f.known {
        return Some(("available", format!("{m}: no such provider is configured")));
    }
    if i.local_only && !f.local {
        return Some((
            "privacy",
            format!("{m}: the project is local-only and this model is not local"),
        ));
    }
    let term = term_for(i.policy, &f);
    if !allows(&term, i.origin) {
        let what = f.subscription.clone().unwrap_or_else(|| f.provider.clone());
        return Some((
            "terms",
            format!(
                "{m}: the {what} key may be used only for {} work, this call is {}",
                term,
                i.origin.as_str()
            ),
        ));
    }
    if !f.available {
        return Some((
            "available",
            format!("{m}: no key or sign-in for provider {}", f.provider),
        ));
    }
    if i.over_budget && (i.priced)(m) {
        return Some(("budget", format!("{m}: the spending limit is reached")));
    }
    None
}

/// The models of a class: its chain, else `default_model` (for `private` only when local).
fn chain(class: &str, i: &Inputs) -> Vec<String> {
    if let Some(c) = i
        .policy
        .classes
        .iter()
        .find(|(k, _)| normalize_class(k) == class)
        .map(|(_, v)| v.clone())
        .filter(|v| !v.is_empty())
    {
        return c;
    }
    match i.default_model {
        Some(d) if class != "private" || (i.facts)(d).local => vec![d.to_string()],
        _ => Vec::new(),
    }
}

/// Choose the model for one call (pure; see the module docs for the rules).
pub fn decide(requested: &str, i: &Inputs) -> RouteDecision {
    let req = match requested.trim() {
        "" => "auto",
        r => r,
    };
    let mut steps = Vec::new();
    let mut class: Option<String> = None;
    let mut explicit: Option<String> = None;
    if req == "auto" {
        match i
            .project_default
            .map(str::trim)
            .filter(|d| !d.is_empty() && *d != "auto")
        {
            Some(d) => {
                steps.push(step("project", format!("project default model {d}")));
                explicit = Some(d.to_string());
            }
            None => {
                let c = task_class(i.policy, i.task);
                steps.push(step("task", format!("task {} → class {c}", i.task)));
                class = Some(c);
            }
        }
    } else if let Some(c) = req.strip_prefix("class:") {
        let c = normalize_class(c);
        steps.push(step("request", format!("class {c} asked for")));
        class = Some(c);
    } else {
        steps.push(step("request", format!("model {req} asked for")));
        explicit = Some(req.to_string());
    }
    let block = i.over_budget && i.policy.budget.on_exceeded.as_deref() == Some("block");
    let try_list = |list: Vec<String>, steps: &mut Vec<RouteStep>| -> Option<String> {
        for m in list {
            match reject(&m, i) {
                None => return Some(m),
                Some((rule, why)) => steps.push(step(rule, why)),
            }
        }
        None
    };
    let first_class = class.clone();
    let primary = match (&explicit, &class) {
        (Some(m), _) => vec![m.clone()],
        (None, Some(c)) => chain(c, i),
        _ => Vec::new(),
    };
    if primary.is_empty()
        && let Some(c) = &class
    {
        steps.push(step("available", format!("class {c} has no models")));
    }
    let mut chosen = try_list(primary, &mut steps);
    let mut downgraded = false;
    let budget_hit = steps.iter().any(|s| s.rule == "budget");
    if chosen.is_none() && !(block && budget_hit) {
        // an explicit model falls back to the task's class first
        let mut order: Vec<String> = Vec::new();
        let base = match &first_class {
            Some(c) => c.clone(),
            None => {
                let c = task_class(i.policy, i.task);
                order.push(c.clone());
                c
            }
        };
        order.extend(below(&base).iter().map(|s| s.to_string()));
        for c in order {
            let list = chain(&c, i);
            if list.is_empty() {
                continue;
            }
            if let Some(m) = try_list(list, &mut steps) {
                steps.push(step("fallback", format!("class {c}: {m}")));
                class = Some(c);
                chosen = Some(m);
                downgraded = true;
                break;
            }
        }
    }
    let reasons: Vec<String> = steps
        .iter()
        .filter(|s| {
            matches!(
                s.rule.as_str(),
                "privacy" | "terms" | "available" | "budget"
            )
        })
        .map(|s| s.detail.clone())
        .collect();
    let notice = match (&chosen, downgraded) {
        (None, _) => Some(format!(
            "Нет модели, которую можно использовать: {}",
            if reasons.is_empty() {
                "не задана ни одна модель (default_model или classes в policy.yaml)".to_string()
            } else {
                reasons.join("; ")
            }
        )),
        (Some(m), true) => Some(format!(
            "Ответ модели {m} вместо запрошенной: {}",
            reasons.join("; ")
        )),
        _ => None,
    };
    RouteDecision {
        model: chosen,
        requested: req.to_string(),
        class,
        task: i.task.to_string(),
        origin: i.origin.as_str().to_string(),
        workspace: i.workspace.map(str::to_string),
        steps,
        downgraded,
        notice,
        at: None,
    }
}

/// Choose the speech recognizer (class `stt`): the `classes.stt` chain of the policy, else
/// [`STT_LOCAL`]. Each engine must pass privacy (a `local-only` project allows only the local
/// engine) and availability (the local model is downloaded; cloud recognition is not offered
/// yet). Nothing passes → `model: None` with a notice; there is no fallback to another class.
pub fn decide_stt(
    policy: &RoutingPolicy,
    workspace: Option<&str>,
    local_only: bool,
    local_ready: bool,
) -> RouteDecision {
    let chain: Vec<String> = policy
        .classes
        .get("stt")
        .filter(|c| !c.is_empty())
        .cloned()
        .unwrap_or_else(|| vec![STT_LOCAL.to_string()]);
    let mut steps = vec![step("task", "task stt → class stt")];
    let mut chosen = None;
    for e in chain {
        let local = e.split_once('/').is_some_and(|(p, _)| p == "local");
        if local_only && !local {
            steps.push(step(
                "privacy",
                format!("{e}: the project is local-only and this recognizer is not local"),
            ));
        } else if !local {
            steps.push(step(
                "available",
                format!("{e}: cloud speech recognition is not available yet"),
            ));
        } else if !local_ready {
            steps.push(step("available", format!("{e}: {STT_NOT_DOWNLOADED}")));
        } else {
            chosen = Some(e);
            break;
        }
    }
    let notice = chosen.is_none().then(|| {
        let why: Vec<String> = steps
            .iter()
            .filter(|s| s.rule != "task")
            .map(|s| s.detail.clone())
            .collect();
        format!("Распознавание речи недоступно: {}", why.join("; "))
    });
    RouteDecision {
        model: chosen,
        requested: "auto".into(),
        class: Some("stt".into()),
        task: "stt".into(),
        origin: Origin::Interactive.as_str().into(),
        workspace: workspace.map(str::to_string),
        steps,
        downgraded: false,
        notice,
        at: None,
    }
}

/// Choose what reads text aloud (class `tts`) when the user picked no voice: the `classes.tts`
/// chain of the policy, else [`TTS_PIPER`] then [`TTS_SYSTEM`] — the natural voices when one is
/// downloaded. `available` tells which local engines have a voice for the text's language.
/// Cloud synthesizers are listed as not available until stage A4 adds them, and a
/// `local-only` project never uses one. Nothing passes → `model: None` with a notice.
pub fn decide_tts(
    policy: &RoutingPolicy,
    workspace: Option<&str>,
    local_only: bool,
    available: &dyn Fn(&str) -> bool,
) -> RouteDecision {
    let chain: Vec<String> = policy
        .classes
        .get("tts")
        .filter(|c| !c.is_empty())
        .cloned()
        .unwrap_or_else(|| vec![TTS_PIPER.to_string(), TTS_SYSTEM.to_string()]);
    let mut steps = vec![step("task", "task tts → class tts")];
    let mut chosen = None;
    for e in chain {
        let local = e.split_once('/').is_some_and(|(p, _)| p == "local");
        if local_only && !local {
            steps.push(step(
                "privacy",
                format!("{e}: the project is local-only and this synthesizer is not local"),
            ));
        } else if !local {
            steps.push(step(
                "available",
                format!("{e}: cloud speech synthesis is not available yet"),
            ));
        } else if !available(&e) {
            steps.push(step("available", format!("{e}: no voice installed")));
        } else {
            chosen = Some(e);
            break;
        }
    }
    let notice = chosen.is_none().then(|| {
        let why: Vec<String> = steps
            .iter()
            .filter(|s| s.rule != "task")
            .map(|s| s.detail.clone())
            .collect();
        format!("Озвучивание недоступно: {}", why.join("; "))
    });
    RouteDecision {
        model: chosen,
        requested: "auto".into(),
        class: Some("tts".into()),
        task: "tts".into(),
        origin: Origin::Interactive.as_str().into(),
        workspace: workspace.map(str::to_string),
        steps,
        downgraded: false,
        notice,
        at: None,
    }
}

/// The router of the daemon: inputs for [`decide`], spend, recent decisions.
pub struct Router {
    config_dir: PathBuf,
    settings: Settings,
    inner: Arc<dyn ModelClient>,
    /// Weak: workspaces reach the routed client through the temporal context.
    workspaces: OnceLock<Weak<Workspaces>>,
    threads: OnceLock<Weak<Threads>>,
    spend: Mutex<Option<(Instant, Spend)>>,
    recent: Mutex<VecDeque<RouteDecision>>,
}

impl Router {
    pub fn new(config_dir: PathBuf, settings: Settings, inner: Arc<dyn ModelClient>) -> Router {
        Router {
            config_dir,
            settings,
            inner,
            workspaces: OnceLock::new(),
            threads: OnceLock::new(),
            spend: Mutex::new(None),
            recent: Mutex::new(VecDeque::new()),
        }
    }

    pub fn set_workspaces(&self, w: &Arc<Workspaces>) {
        let _ = self.workspaces.set(Arc::downgrade(w));
    }

    fn workspaces(&self) -> Option<Arc<Workspaces>> {
        self.workspaces.get().and_then(Weak::upgrade)
    }

    pub fn set_threads(&self, t: &Arc<Threads>) {
        let _ = self.threads.set(Arc::downgrade(t));
    }

    pub fn policy_path(&self) -> PathBuf {
        self.config_dir.join(POLICY_FILE)
    }

    /// The policy (empty and not configured when the file is missing or invalid; an invalid
    /// file is logged).
    pub fn policy(&self) -> (RoutingPolicy, bool) {
        match read_policy(&self.policy_path()) {
            Ok(p) => p,
            Err(e) => {
                tracing::warn!("routing policy ignored: {e}");
                (RoutingPolicy::default(), false)
            }
        }
    }

    /// Save a policy (validated) to `policy.yaml`.
    pub fn save_policy(&self, p: &RoutingPolicy) -> Result<(), String> {
        validate_policy(p)?;
        let text = format!(
            "# Model routing of Little Helper (classes, tasks, budget, keys). See `lh route explain`.\n{}",
            serde_norway::to_string(p).map_err(|e| e.to_string())?
        );
        std::fs::create_dir_all(&self.config_dir).map_err(|e| e.to_string())?;
        lh_platform::fs::write_private(&self.policy_path(), text.as_bytes())
            .map_err(|e| format!("{}: {e}", self.policy_path().display()))?;
        *self.spend.lock().expect("spend") = None;
        Ok(())
    }

    /// A project's id by id or name.
    pub async fn workspace_id(&self, key: &str) -> Option<String> {
        self.workspaces()?.row(key).await.ok().map(|r| r.id)
    }

    /// The project's default model when it names one (not `auto`).
    pub async fn project_default(&self, workspace: Option<&str>) -> Option<String> {
        self.project(workspace)
            .await
            .1
            .filter(|m| !m.trim().is_empty() && m.trim() != "auto")
    }

    /// The project's privacy and default model.
    async fn project(&self, workspace: Option<&str>) -> (bool, Option<String>) {
        let (Some(w), Some(ws)) = (workspace, self.workspaces()) else {
            return (false, None);
        };
        let Ok(row) = ws.row(w).await else {
            return (false, None);
        };
        match lh_projects::manifest::Manifest::read(Path::new(&row.path)) {
            Ok(Some(m)) => (
                m.policy.privacy == "local-only",
                Some(m.policy.default_model),
            ),
            _ => (false, None),
        }
    }

    /// A turn finished: count the spend again at the next decision.
    pub fn spend_changed(&self) {
        *self.spend.lock().expect("spend") = None;
    }

    /// Spending today and this month (local days), from the journal as `/v1/usage` counts it.
    pub async fn spend(&self) -> Spend {
        if let Some((at, s)) = self.spend.lock().expect("spend").clone()
            && at.elapsed() < SPEND_TTL
        {
            return s;
        }
        let (p, _) = self.policy();
        let mut s = Spend {
            daily_limit_usd: p.budget.daily_usd,
            monthly_limit_usd: p.budget.monthly_usd,
            ..Spend::default()
        };
        if let Some(t) = self.threads.get().and_then(Weak::upgrade) {
            let day = t.time().now().date().day().max(1) as u32;
            match crate::insights::usage(&t, day).await {
                Ok(r) => {
                    s.month_usd = r.total.cost_usd.unwrap_or(0.0);
                    s.today_usd = r
                        .per_day
                        .iter()
                        .find(|d| d.date == r.to)
                        .and_then(|d| d.totals.cost_usd)
                        .unwrap_or(0.0);
                    s.unpriced = r.unpriced;
                }
                Err(e) => tracing::warn!("routing: spend unavailable: {e}"),
            }
        }
        s.exceeded = p.budget.daily_usd.is_some_and(|l| s.today_usd >= l)
            || p.budget.monthly_usd.is_some_and(|l| s.month_usd >= l);
        *self.spend.lock().expect("spend") = Some((Instant::now(), s.clone()));
        s
    }

    /// Decide for a call; recorded in the recent list.
    pub async fn decide(&self, requested: &str, ctx: &RouteCtx) -> RouteDecision {
        let (policy, _) = self.policy();
        let (local_only, project_default) = self.project(ctx.workspace.as_deref()).await;
        let budgeted = policy.budget.daily_usd.is_some() || policy.budget.monthly_usd.is_some();
        let over_budget = budgeted && self.spend().await.exceeded;
        let prices = self.settings.current().usage.price_table();
        let default_model = self.settings.default_model();
        let inner = self.inner.clone();
        let facts = move |m: &str| inner.facts(m);
        let priced = |m: &str| {
            prices
                .get(m)
                .is_some_and(|p| p.input > 0.0 || p.output > 0.0)
        };
        let mut d = decide(
            requested,
            &Inputs {
                policy: &policy,
                origin: ctx.origin,
                task: &ctx.task,
                workspace: ctx.workspace.as_deref(),
                local_only,
                project_default: project_default.as_deref(),
                default_model: default_model.as_deref(),
                over_budget,
                facts: &facts,
                priced: &priced,
            },
        );
        d.at = Some(crate::store::format_ts(
            jiff::Timestamp::now().as_microsecond(),
        ));
        if d.downgraded || d.model.is_none() {
            tracing::info!(
                requested = %d.requested,
                model = ?d.model,
                origin = %d.origin,
                "routing: {}",
                d.notice.as_deref().unwrap_or("")
            );
        }
        let mut r = self.recent.lock().expect("recent");
        r.push_front(d.clone());
        r.truncate(RECENT);
        d
    }

    /// Decide which speech recognizer serves a recording ([`decide_stt`]); recorded in the
    /// recent list like model calls.
    pub async fn decide_stt(&self, workspace: Option<&str>, local_ready: bool) -> RouteDecision {
        let (policy, _) = self.policy();
        let (local_only, _) = self.project(workspace).await;
        let mut d = decide_stt(&policy, workspace, local_only, local_ready);
        d.at = Some(crate::store::format_ts(
            jiff::Timestamp::now().as_microsecond(),
        ));
        let mut r = self.recent.lock().expect("recent");
        r.push_front(d.clone());
        r.truncate(RECENT);
        d
    }

    /// Decide which engine reads aloud when no voice was picked ([`decide_tts`]). Not kept in
    /// the recent list: readings are frequent and always local for now.
    pub fn decide_tts(&self, available: &dyn Fn(&str) -> bool) -> RouteDecision {
        let (policy, _) = self.policy();
        let mut d = decide_tts(&policy, None, false, available);
        d.at = Some(crate::store::format_ts(
            jiff::Timestamp::now().as_microsecond(),
        ));
        d
    }

    /// Decide without recording (for `explain`).
    pub async fn explain(&self, requested: &str, ctx: &RouteCtx) -> RouteDecision {
        let d = self.decide(requested, ctx).await;
        self.recent.lock().expect("recent").pop_front();
        d
    }

    /// `GET /v1/routing`.
    pub async fn view(&self) -> RoutingView {
        let (policy, configured) = self.policy();
        let task_classes: BTreeMap<String, String> = TASKS
            .iter()
            .map(|(t, _)| (t.to_string(), task_class(&policy, t)))
            .chain(
                policy
                    .tasks
                    .keys()
                    .map(|t| (t.clone(), task_class(&policy, t))),
            )
            .chain(std::iter::once(("stt".to_string(), "stt".to_string())))
            .chain(std::iter::once(("tts".to_string(), "tts".to_string())))
            .collect();
        let mut key_terms: BTreeMap<String, String> = BTreeMap::new();
        key_terms.insert("kimi-code".into(), "interactive".into());
        key_terms.insert("chatgpt".into(), "any".into());
        for (k, v) in &policy.keys {
            key_terms.insert(k.clone(), v.clone());
        }
        RoutingView {
            file: self.policy_path().display().to_string(),
            configured,
            spend: self.spend().await,
            policy,
            task_classes,
            key_terms,
            recent: self
                .recent
                .lock()
                .expect("recent")
                .iter()
                .cloned()
                .collect(),
        }
    }
}

/// The model client every caller of the daemon uses: routes, then calls the real client.
pub struct Routed {
    pub inner: Arc<dyn ModelClient>,
    pub router: Arc<Router>,
}

impl ModelClient for Routed {
    fn stream(&self, mut req: ChatRequest) -> BoxStream<'static, Event> {
        let ctx = ROUTE.try_with(Clone::clone).unwrap_or_default();
        let router = self.router.clone();
        let inner = self.inner.clone();
        futures::stream::once(async move {
            let d = router.decide(&req.model, &ctx).await;
            match d.model {
                Some(m) => {
                    req.model = m;
                    inner.stream(req)
                }
                None => futures::stream::iter([Event::Error(ModelError::new(
                    ErrorKind::InvalidRequest,
                    d.notice.unwrap_or_else(|| "no model may be used".into()),
                ))])
                .boxed(),
            }
        })
        .flatten()
        .boxed()
    }

    fn providers(&self) -> BoxFuture<'static, Vec<ProviderInfo>> {
        self.inner.providers()
    }

    fn has_provider(&self, provider: &str) -> bool {
        self.inner.has_provider(provider)
    }

    fn is_local(&self, model: &str) -> bool {
        self.inner.is_local(model)
    }

    fn facts(&self, model: &str) -> ModelFacts {
        self.inner.facts(model)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts(m: &str) -> ModelFacts {
        let provider = m.split('/').next().unwrap_or("").to_string();
        let (known, local, available, sub) = match provider.as_str() {
            "ollama" => (true, true, true, None),
            "kimi-code" => (true, false, true, Some("kimi-code")),
            "chatgpt" => (true, false, true, Some("chatgpt")),
            "openai" => (true, false, true, None),
            "anthropic" => (true, false, false, None),
            _ => (false, false, false, None),
        };
        ModelFacts {
            provider,
            known,
            local,
            available,
            subscription: sub.map(String::from),
        }
    }

    fn policy() -> RoutingPolicy {
        let mut p = RoutingPolicy::default();
        for (c, chain) in [
            ("deep", vec!["openai/x", "chatgpt/g"]),
            ("default", vec!["kimi-code/k", "chatgpt/g"]),
            ("fast", vec!["ollama/q"]),
            ("private", vec!["ollama/q"]),
        ] {
            p.classes
                .insert(c.into(), chain.into_iter().map(String::from).collect());
        }
        p.budget.daily_usd = Some(1.0);
        p
    }

    struct Case {
        name: &'static str,
        requested: &'static str,
        origin: Origin,
        task: &'static str,
        local_only: bool,
        project_default: Option<&'static str>,
        over_budget: bool,
        edit: fn(&mut RoutingPolicy),
        default_model: Option<&'static str>,
        model: Option<&'static str>,
        downgraded: bool,
        rule: Option<&'static str>,
    }

    const BASE: Case = Case {
        name: "",
        requested: "auto",
        origin: Origin::Interactive,
        task: "chat",
        local_only: false,
        project_default: None,
        over_budget: false,
        edit: |_| {},
        default_model: Some("chatgpt/g"),
        model: None,
        downgraded: false,
        rule: None,
    };

    /// Scenario: Routing decisions (table).
    #[test]
    fn routing_decisions_table() {
        let cases = [
            Case {
                name: "interactive chat uses the default class",
                model: Some("kimi-code/k"),
                ..BASE
            },
            Case {
                name: "kimi code key not in background",
                origin: Origin::Background,
                model: Some("chatgpt/g"),
                rule: Some("terms"),
                ..BASE
            },
            Case {
                name: "brief goes to fast",
                origin: Origin::Background,
                task: "brief",
                model: Some("ollama/q"),
                ..BASE
            },
            Case {
                name: "code goes to deep",
                origin: Origin::Agent,
                task: "code",
                model: Some("openai/x"),
                ..BASE
            },
            Case {
                name: "kimi code key not for agent work",
                origin: Origin::Agent,
                model: Some("chatgpt/g"),
                rule: Some("terms"),
                ..BASE
            },
            Case {
                name: "over budget skips priced models",
                origin: Origin::Agent,
                task: "code",
                over_budget: true,
                model: Some("chatgpt/g"),
                rule: Some("budget"),
                ..BASE
            },
            Case {
                name: "explicit subscription model in background falls back",
                requested: "kimi-code/k",
                origin: Origin::Background,
                task: "background",
                model: Some("ollama/q"),
                downgraded: true,
                rule: Some("terms"),
                ..BASE
            },
            Case {
                name: "local-only project gets a local model",
                requested: "openai/x",
                local_only: true,
                model: Some("ollama/q"),
                downgraded: true,
                rule: Some("privacy"),
                ..BASE
            },
            Case {
                name: "project default model",
                project_default: Some("chatgpt/g"),
                model: Some("chatgpt/g"),
                rule: Some("project"),
                ..BASE
            },
            Case {
                name: "project default auto uses the class",
                project_default: Some("auto"),
                model: Some("kimi-code/k"),
                rule: Some("task"),
                ..BASE
            },
            Case {
                name: "missing key falls back",
                requested: "anthropic/c",
                model: Some("kimi-code/k"),
                downgraded: true,
                rule: Some("available"),
                ..BASE
            },
            Case {
                name: "unknown provider falls back",
                requested: "nope/x",
                model: Some("kimi-code/k"),
                downgraded: true,
                rule: Some("available"),
                ..BASE
            },
            Case {
                name: "block refuses over budget",
                requested: "openai/x",
                over_budget: true,
                edit: |p| p.budget.on_exceeded = Some("block".into()),
                model: None,
                rule: Some("budget"),
                ..BASE
            },
            Case {
                name: "chatgpt limited to interactive by keys",
                requested: "chatgpt/g",
                origin: Origin::Background,
                task: "brief",
                edit: |p| {
                    p.keys.insert("chatgpt".into(), "interactive".into());
                },
                model: Some("ollama/q"),
                downgraded: true,
                rule: Some("terms"),
                ..BASE
            },
            Case {
                name: "provider key terms win over the subscription rule",
                requested: "kimi-code/k",
                origin: Origin::Background,
                edit: |p| {
                    p.keys.insert("kimi-code".into(), "any".into());
                },
                model: Some("kimi-code/k"),
                ..BASE
            },
            Case {
                name: "no classes use default_model",
                edit: |p| p.classes.clear(),
                model: Some("chatgpt/g"),
                ..BASE
            },
            Case {
                name: "private without a local model fails",
                requested: "class:private",
                edit: |p| p.classes.clear(),
                model: None,
                rule: Some("available"),
                ..BASE
            },
            Case {
                name: "strong is deep",
                requested: "class:strong",
                model: Some("openai/x"),
                ..BASE
            },
            Case {
                name: "local-only and nothing local",
                local_only: true,
                edit: |p| p.classes.clear(),
                model: None,
                rule: Some("privacy"),
                ..BASE
            },
            Case {
                name: "explicit model passes",
                requested: "openai/x",
                origin: Origin::Background,
                model: Some("openai/x"),
                ..BASE
            },
        ];
        for c in cases {
            let mut p = policy();
            (c.edit)(&mut p);
            let priced = |m: &str| m.starts_with("openai/");
            let d = decide(
                c.requested,
                &Inputs {
                    policy: &p,
                    origin: c.origin,
                    task: c.task,
                    workspace: None,
                    local_only: c.local_only,
                    project_default: c.project_default,
                    default_model: c.default_model,
                    over_budget: c.over_budget,
                    facts: &facts,
                    priced: &priced,
                },
            );
            assert_eq!(d.model.as_deref(), c.model, "{}: {:#?}", c.name, d.steps);
            assert_eq!(d.downgraded, c.downgraded, "{}: {:#?}", c.name, d.steps);
            if let Some(r) = c.rule {
                assert!(
                    d.steps.iter().any(|s| s.rule == r),
                    "{}: no {r} step: {:#?}",
                    c.name,
                    d.steps
                );
            }
            if c.model.is_none() || c.downgraded {
                assert!(d.notice.is_some(), "{}", c.name);
            } else {
                assert!(d.notice.is_none(), "{}: {:?}", c.name, d.notice);
            }
        }
    }

    #[test]
    fn classify_tasks() {
        assert_eq!(classify("brief"), "brief");
        assert_eq!(classify("Почини баг в парсере"), "code");
        assert_eq!(classify("когда у меня встреча?"), "temporal");
        assert_eq!(classify("Проанализируй рынок"), "deep");
        assert_eq!(classify("привет"), "chat");
    }

    #[test]
    fn policy_validation_and_file() {
        let mut p = policy();
        validate_policy(&p).unwrap();
        p.classes.insert("huge".into(), vec![]);
        assert!(validate_policy(&p).is_err());
        let mut p = policy();
        p.classes.insert("fast".into(), vec!["noslash".into()]);
        assert!(validate_policy(&p).is_err());
        let mut p = policy();
        p.keys.insert("kimi-code".into(), "sometimes".into());
        assert!(validate_policy(&p).is_err());
        let mut p = policy();
        p.budget.daily_usd = Some(-1.0);
        assert!(validate_policy(&p).is_err());
        let mut p = policy();
        p.budget.on_exceeded = Some("panic".into());
        assert!(validate_policy(&p).is_err());
        let mut p = policy();
        p.tasks.insert("chat".into(), "strong".into());
        validate_policy(&p).unwrap();
        assert_eq!(task_class(&p, "chat"), "deep");
        assert_eq!(task_class(&p, "extract"), "private");
        assert_eq!(task_class(&p, "unknown"), "default");
        let t = tempfile::tempdir().unwrap();
        let f = t.path().join(POLICY_FILE);
        assert_eq!(read_policy(&f).unwrap(), (RoutingPolicy::default(), false));
        std::fs::write(&f, "budget:\n  daily_usd: 2\nbogus: 1\n").unwrap();
        assert!(read_policy(&f).is_err());
        std::fs::write(&f, "budget:\n  daily_usd: 2\n").unwrap();
        assert_eq!(read_policy(&f).unwrap().0.budget.daily_usd, Some(2.0));
    }

    /// simplify-voice-ux "Reading aloud is routed as class tts".
    #[test]
    fn tts_prefers_piper_then_system_and_refuses_cloud() {
        let p = RoutingPolicy::default();
        let d = decide_tts(&p, None, false, &|e| e == TTS_PIPER || e == TTS_SYSTEM);
        assert_eq!(d.model.as_deref(), Some(TTS_PIPER));
        assert_eq!(d.class.as_deref(), Some("tts"));
        let d = decide_tts(&p, None, false, &|e| e == TTS_SYSTEM);
        assert_eq!(d.model.as_deref(), Some(TTS_SYSTEM));
        assert!(
            d.steps
                .iter()
                .any(|s| s.detail.contains("no voice installed"))
        );
        let d = decide_tts(&p, None, false, &|_| false);
        assert!(d.model.is_none());
        assert!(d.notice.unwrap().starts_with("Озвучивание недоступно"));
        let mut p = RoutingPolicy::default();
        p.classes.insert(
            "tts".into(),
            vec!["openai/gpt-4o-mini-tts".into(), TTS_SYSTEM.into()],
        );
        assert!(validate_policy(&p).is_ok());
        let d = decide_tts(&p, None, false, &|_| true);
        assert_eq!(d.model.as_deref(), Some(TTS_SYSTEM));
        assert!(
            d.steps
                .iter()
                .any(|s| s.detail.contains("not available yet"))
        );
        let d = decide_tts(&p, Some("w1"), true, &|_| true);
        assert!(d.steps.iter().any(|s| s.rule == "privacy"));
    }

    /// Spec voice-input: "Speech recognition is routed as class stt".
    #[test]
    fn stt_is_local_by_default_and_local_only_refuses_cloud() {
        let p = RoutingPolicy::default();
        let d = decide_stt(&p, None, false, true);
        assert_eq!(d.model.as_deref(), Some(STT_LOCAL));
        assert_eq!(d.class.as_deref(), Some("stt"));
        assert!(d.notice.is_none());

        let d = decide_stt(&p, None, false, false);
        assert_eq!(d.model, None);
        assert!(d.notice.unwrap().contains("not downloaded"));

        let mut p = RoutingPolicy::default();
        p.classes.insert(
            "stt".into(),
            vec!["openai/whisper-1".into(), STT_LOCAL.into()],
        );
        validate_policy(&p).unwrap();
        let d = decide_stt(&p, Some("w1"), true, true);
        assert_eq!(d.model.as_deref(), Some(STT_LOCAL));
        assert!(d.steps.iter().any(|s| s.rule == "privacy"));
        assert_eq!(d.workspace.as_deref(), Some("w1"));

        p.classes
            .insert("stt".into(), vec!["openai/whisper-1".into()]);
        let d = decide_stt(&p, None, false, true);
        assert_eq!(d.model, None, "cloud recognition is not offered yet");
        let d = decide_stt(&p, None, true, true);
        assert!(d.notice.unwrap().contains("local-only"));
    }
}
