//! `lh chat`, `lh threads`, `lh thread show` through the daemon (specs: cli-chat, daemon-auth).

use std::collections::HashSet;
use std::io::{IsTerminal, Write};
use std::process::ExitCode;

use futures::StreamExt;
use lh_proto::{
    ApprovalResolved, ContextRef, Decision, EventKind, EventList, FactSource, MemoryCandidate,
    MessagePosted, PostMessage, ProposeCandidate, ResolveApproval, Risk, SlashCommand, Stopped,
    Thread, ThreadEvent, ThreadPatch,
};

/// Exit status when the daemon cannot be reached.
const NOT_RUNNING: u8 = 2;
/// Exit status after Ctrl-C (128 + SIGINT).
const INTERRUPTED: u8 = 130;

use lh_client::{Daemon, Error as Failure, StreamItem};

pub(crate) fn report(f: Failure, base: &str) -> ExitCode {
    match f {
        Failure::NotRunning => {
            let msg = format!("lhd is not running at {base}");
            eprintln!(
                "{}",
                crate::lang::error_lines(crate::lang::cached(), "not_running", &msg)
            );
            ExitCode::from(NOT_RUNNING)
        }
        Failure::Api(e) => {
            eprintln!(
                "{}",
                crate::lang::error_lines(crate::lang::cached(), &e.error.code, &e.error.message)
            );
            ExitCode::from(1)
        }
        Failure::Other(m) => {
            eprintln!("error: {m}");
            ExitCode::from(1)
        }
    }
}

/// `lh chat` arguments (spec: cli-chat, composer-context).
pub struct ChatArgs {
    pub thread: Option<String>,
    pub model: Option<String>,
    /// Project to link first: a workspace project (folder) name or id, else a task project
    /// outcome; `none`/`-` unlinks.
    pub project: Option<String>,
    /// `kind:id` context references.
    pub refs: Vec<String>,
    pub text: String,
}

pub async fn chat(base: &str, a: ChatArgs) -> ExitCode {
    let mut refs = Vec::new();
    for r in &a.refs {
        match ContextRef::parse(r) {
            Ok(r) => refs.push(r),
            Err(e) => {
                eprintln!("error: --ref {e}");
                return ExitCode::from(2);
            }
        }
    }
    if let Some(cmd) = SlashCommand::parse(&a.text) {
        return command(base, a, cmd).await;
    }
    let d = Daemon::from_env(base);
    match chat_inner(&d, a, refs).await {
        Ok(code) => code,
        Err(f) => report(f, d.base()),
    }
}

async fn thread_or_new(d: &Daemon, thread: Option<String>) -> Result<String, Failure> {
    let id = match thread {
        Some(id) => id,
        None => {
            d.post::<Thread>("/v1/threads", &serde_json::json!({}))
                .await?
                .id
        }
    };
    eprintln!("thread: {id}");
    Ok(id)
}

/// One match of a name among `items`: an equal id or name (case-insensitive), else the only
/// name that contains it. `Err(names)` lists the names when several contain it.
fn pick<'a, T>(
    items: &'a [T],
    s: &str,
    id: impl Fn(&T) -> &str,
    name: impl Fn(&T) -> &str,
) -> Result<Option<&'a T>, Vec<String>> {
    let low = s.to_lowercase();
    if let Some(x) = items
        .iter()
        .find(|x| id(x) == s || name(x).to_lowercase() == low)
    {
        return Ok(Some(x));
    }
    let hits: Vec<&T> = items
        .iter()
        .filter(|x| name(x).to_lowercase().contains(&low))
        .collect();
    match hits.as_slice() {
        [] => Ok(None),
        [x] => Ok(Some(x)),
        many => {
            let mut names: Vec<&str> = many.iter().map(|x| name(x)).collect();
            names.sort();
            Err(names.iter().map(|n| format!("«{n}»")).collect())
        }
    }
}

/// What `--project`/`/project` links a thread to.
enum ProjectTarget {
    /// `none`/`-`: no project at all.
    None,
    /// A workspace project (a folder; «Проекты» in the app).
    Workspace(lh_proto::workspaces::Workspace),
    /// A task project (an outcome; «Результаты» in the app).
    Outcome(lh_proto::Project),
}

/// Resolve `--project`/`/project` as the app's project picker does: workspace projects (folders)
/// first; open task projects (outcomes) only when no workspace project matches (#28).
async fn find_project(d: &Daemon, s: &str) -> Result<ProjectTarget, Failure> {
    let s = s.trim();
    if s.is_empty() || s == "-" || s.eq_ignore_ascii_case("none") {
        return Ok(ProjectTarget::None);
    }
    let several = |names: Vec<String>| {
        Failure::Other(format!(
            "«{s}» matches several projects: {}; type more of the name",
            names.join(", ")
        ))
    };
    let ws = d
        .get::<lh_proto::workspaces::WorkspaceList>("/v1/workspaces")
        .await?
        .workspaces;
    match pick(&ws, s, |w| &w.id, |w| &w.name) {
        Ok(Some(w)) => return Ok(ProjectTarget::Workspace(w.clone())),
        Ok(None) => {}
        Err(names) => return Err(several(names)),
    }
    // task projects need the productivity module; without it there are none to match
    let mut all = match d.projects("active").await {
        Ok(l) => l.projects,
        Err(Failure::Api(e)) if e.error.code != "unauthorized" => Vec::new(),
        Err(e) => return Err(e),
    };
    if let Ok(l) = d.projects("someday").await {
        all.extend(l.projects);
    }
    match pick(&all, s, |p| &p.id, |p| &p.outcome) {
        Ok(Some(p)) => Ok(ProjectTarget::Outcome(p.clone())),
        Ok(None) => Err(Failure::Other(format!(
            "no project matches «{s}»; see lh project list (folders) and lh projects (outcomes)"
        ))),
        Err(names) => Err(several(names)),
    }
}

/// Link thread `id` to `project` and say what it is linked to now.
async fn link_project(d: &Daemon, id: &str, project: &str) -> Result<(Thread, String), Failure> {
    let mut patch = ThreadPatch::default();
    match find_project(d, project).await? {
        ProjectTarget::Workspace(w) => patch.workspace_id = Some(Some(w.id)),
        ProjectTarget::Outcome(p) => patch.project_id = Some(Some(p.id)),
        ProjectTarget::None => {
            let t: Thread = d.get(&format!("/v1/threads/{id}")).await?;
            patch.workspace_id = Some(None);
            if t.project_id.is_some() {
                patch.project_id = Some(None);
            }
        }
    }
    let t: Thread = d.patch(&format!("/v1/threads/{id}"), &patch).await?;
    let said = match (&t.workspace, &t.project) {
        (Some(w), Some(p)) => format!("{w} (outcome: {p})"),
        (Some(w), None) => w.clone(),
        (None, Some(p)) => format!("{p} (outcome, not a folder)"),
        (None, None) => "none".into(),
    };
    Ok((t, said))
}

/// The text of the thread's latest assistant message.
async fn last_answer(d: &Daemon, thread: &str) -> Result<Option<String>, Failure> {
    Ok(d.events(thread, 0)
        .await?
        .iter()
        .rev()
        .find_map(|e| match &e.kind {
            lh_proto::EventKind::AssistantMessage { text, .. } if !text.trim().is_empty() => {
                Some(text.clone())
            }
            _ => None,
        }))
}

/// A built-in `/command` (spec: composer-context, "Command menu"): runs without the model.
async fn command(base: &str, a: ChatArgs, cmd: SlashCommand) -> ExitCode {
    let d = Daemon::from_env(base);
    let need_args = |what: &str| {
        eprintln!("usage: /{} {what}", cmd.name);
        ExitCode::from(2)
    };
    let r: Result<ExitCode, Failure> = async {
        match cmd.name.as_str() {
            "capture" => {
                if cmd.args.is_empty() {
                    return Ok(need_args("<текст>"));
                }
                Ok(
                    crate::capture::capture(base, std::slice::from_ref(&cmd.args), &[], false)
                        .await,
                )
            }
            "brief" => Ok(crate::brief::run(base, false, None, false).await),
            "now" => {
                let contexts = cmd
                    .args
                    .split_whitespace()
                    .filter(|w| w.starts_with('@'))
                    .map(str::to_string)
                    .collect();
                Ok(crate::tasks::actions(
                    base,
                    crate::tasks::ActionsArgs {
                        contexts,
                        time: None,
                        energy: None,
                        now: true,
                        deferred: false,
                        limit: None,
                        json: false,
                    },
                )
                .await)
            }
            "remember" => {
                if cmd.args.is_empty() {
                    return Ok(need_args("<факт>"));
                }
                let id = thread_or_new(&d, a.thread).await?;
                let seq = d.events(&id, 0).await?.last().map_or(0, |e| e.seq);
                let c: MemoryCandidate = d
                    .post(
                        "/v1/memory/candidates",
                        &ProposeCandidate {
                            text: cmd.args.clone(),
                            kind: None,
                            entities: vec![],
                            source: FactSource::Thread { thread_id: id, seq },
                        },
                    )
                    .await?;
                println!("proposed for memory: {} (review: lh memory review)", c.text);
                Ok(ExitCode::SUCCESS)
            }
            "model" => {
                if cmd.args.is_empty() {
                    return Ok(need_args("<provider/model>"));
                }
                let id = thread_or_new(&d, a.thread).await?;
                let t: Thread = d
                    .patch(
                        &format!("/v1/threads/{id}"),
                        &ThreadPatch {
                            model: Some(Some(cmd.args.clone())),
                            ..ThreadPatch::default()
                        },
                    )
                    .await?;
                println!("model: {}", t.model.unwrap_or_default());
                Ok(ExitCode::SUCCESS)
            }
            "project" => {
                if cmd.args.is_empty() {
                    return Ok(need_args("<название | ->"));
                }
                let id = thread_or_new(&d, a.thread).await?;
                let (_, said) = link_project(&d, &id, &cmd.args).await?;
                println!("project: {said}");
                Ok(ExitCode::SUCCESS)
            }
            "say" => {
                // `/say` alone reads the thread's last answer
                let text = if cmd.args.is_empty() {
                    match &a.thread {
                        Some(id) => last_answer(&d, id).await?,
                        None => None,
                    }
                } else {
                    Some(cmd.args.clone())
                };
                let Some(text) = text else {
                    return Ok(need_args(
                        "[текст] (без текста — последний ответ, нужен --thread)",
                    ));
                };
                let l = crate::lang::get(&d).await;
                crate::say::speak(&d, l, text, None, None, false, false).await
            }
            _ => unreachable!("SlashCommand::parse returns built-in commands only"),
        }
    }
    .await;
    r.unwrap_or_else(|f| report(f, d.base()))
}

async fn chat_inner(d: &Daemon, a: ChatArgs, refs: Vec<ContextRef>) -> Result<ExitCode, Failure> {
    let id = thread_or_new(d, a.thread).await?;
    if let Some(p) = &a.project {
        let (_, said) = link_project(d, &id, p).await?;
        eprintln!("project: {said}");
    }
    let posted: MessagePosted = d
        .post(
            &format!("/v1/threads/{id}/messages"),
            &PostMessage {
                text: a.text.clone(),
                model: a.model,
                tool_hint: None,
                context_refs: refs,
            },
        )
        .await?;
    let body = d.stream(&id, posted.seq).await?;
    let mut body = std::pin::pin!(body);
    let mut follow = Follow::new(posted.seq);
    let interactive = std::io::stdin().is_terminal();
    let ctrl_c = tokio::signal::ctrl_c();
    tokio::pin!(ctrl_c);
    loop {
        let item = tokio::select! {
            _ = &mut ctrl_c => return Ok(interrupted(d, &id, &mut follow).await),
            c = body.next() => c,
        };
        let item = match item {
            Some(Ok(i)) => i,
            Some(Err(e)) => return Err(e),
            None => return Err(Failure::Other("the daemon closed the stream".into())),
        };
        // a chunk often carries several events; take what is already buffered as one batch
        let mut batch = vec![item];
        let mut broken = None;
        loop {
            match futures::FutureExt::now_or_never(body.next()) {
                Some(Some(Ok(i))) => batch.push(i),
                Some(Some(Err(e))) => {
                    broken = Some(e);
                    break;
                }
                _ => break,
            }
        }
        let mut asks = Vec::new();
        for item in batch {
            match follow.on_item(item) {
                Action::Continue => {}
                Action::Exit(code) => return Ok(code),
                Action::Ask(a) => asks.push(a),
            }
        }
        // skip requests already answered elsewhere (seen later in the same batch)
        asks.retain(|a| !follow.resolved.contains(&a.call_id));
        for a in asks {
            if let Some(d) = &a.details {
                eprintln!("{d}");
            }
            if !interactive {
                eprintln!(
                    "approval needed: {} ({}) {}\n  run: lh approve {id} {} allow|deny|allow-thread|allow-project",
                    a.tool,
                    a.risk.as_str(),
                    compact(&a.args),
                    a.call_id
                );
                continue;
            }
            let decision = tokio::select! {
                _ = &mut ctrl_c => return Ok(interrupted(d, &id, &mut follow).await),
                dec = ask_terminal(&a) => dec,
            };
            let path = format!("/v1/threads/{id}/approvals/{}", a.call_id);
            match d
                .post::<ApprovalResolved>(&path, &ResolveApproval { decision })
                .await
            {
                Ok(_) => {}
                Err(Failure::Api(e)) if e.error.code == "not_found" => {
                    eprintln!("this approval was already resolved or the turn ended")
                }
                Err(f) => return Err(f),
            }
        }
        if let Some(e) = broken {
            return Err(e);
        }
    }
}

async fn interrupted(d: &Daemon, id: &str, follow: &mut Follow) -> ExitCode {
    follow.end_line();
    let _ = d
        .post::<Stopped>(&format!("/v1/threads/{id}/stop"), &serde_json::json!({}))
        .await;
    eprintln!("stopped; continue with: lh chat -t {id} <text>");
    ExitCode::from(INTERRUPTED)
}

/// Ask on the terminal: allow / deny / allow in this conversation / in this project. Reads
/// stdin on its own OS thread so Ctrl-C can still stop the turn.
async fn ask_terminal(a: &Ask) -> Decision {
    let (tx, rx) = tokio::sync::oneshot::channel();
    let project = a
        .project
        .as_deref()
        .map(|p| format!(" / allow in this [p]roject «{p}»"))
        .unwrap_or_default();
    let has_project = a.project.is_some();
    let prompt = format!(
        "\napprove {} ({}) {}?\n[a]llow / [d]eny / allow in this [c]onversation{project}: ",
        a.tool,
        a.risk.as_str(),
        compact(&a.args)
    );
    std::thread::spawn(move || {
        let stdin = std::io::stdin();
        loop {
            eprint!("{prompt}");
            let _ = std::io::stderr().flush();
            let mut line = String::new();
            match stdin.read_line(&mut line) {
                Ok(0) | Err(_) => {
                    let _ = tx.send(Decision::Deny);
                    return;
                }
                Ok(_) => {}
            }
            let d = match line.trim().to_lowercase().as_str() {
                "a" | "allow" | "y" | "yes" => Decision::Allow,
                "d" | "deny" | "n" | "no" => Decision::Deny,
                "c" | "t" | "thread" | "allow-thread" | "allow_thread" => Decision::AllowThread,
                "p" | "project" | "allow-project" | "allow_project" if has_project => {
                    Decision::AllowProject
                }
                _ => continue,
            };
            let _ = tx.send(d);
            return;
        }
    });
    rx.await.unwrap_or(Decision::Deny)
}

/// JSON arguments on one line, cut to 200 characters.
fn compact(v: &serde_json::Value) -> String {
    let s = v.to_string();
    if s.chars().count() > 200 {
        let cut: String = s.chars().take(200).collect();
        format!("{cut}…")
    } else {
        s
    }
}

/// An approval to ask the user for.
struct Ask {
    call_id: String,
    tool: String,
    risk: Risk,
    args: serde_json::Value,
    details: Option<String>,
    /// The thread's project, when «allow in this project» is offered.
    project: Option<String>,
}

enum Action {
    Continue,
    Exit(ExitCode),
    Ask(Ask),
}

/// Follows the stream for the turn that answers `user_seq` (or into which it was steered) and
/// prints it: answer text on stdout, tool activity on stderr.
struct Follow {
    user_seq: u64,
    turn: Option<String>,
    printed: bool,
    at_line_start: bool,
    /// Text printed since the last committed assistant message (to detect missed deltas).
    step_printed: bool,
    resolved: HashSet<String>,
}

impl Follow {
    fn new(user_seq: u64) -> Follow {
        Follow {
            user_seq,
            turn: None,
            printed: false,
            at_line_start: true,
            step_printed: false,
            resolved: HashSet::new(),
        }
    }

    fn print(&mut self, t: &str) {
        let mut out = std::io::stdout();
        let _ = out.write_all(t.as_bytes());
        let _ = out.flush();
        if !t.is_empty() {
            self.printed = true;
            self.step_printed = true;
            self.at_line_start = t.ends_with('\n');
        }
    }

    fn end_line(&mut self) {
        if !self.at_line_start {
            println!();
            self.at_line_start = true;
        }
    }

    fn mine(&self, turn_id: Option<&str>) -> bool {
        self.turn.is_some() && self.turn.as_deref() == turn_id
    }

    /// Handle one SSE event (tests).
    #[cfg(test)]
    fn on(&mut self, name: &str, data: &str) -> Action {
        match lh_client::parse_item(name, data) {
            Some(item) => self.on_item(item),
            None => Action::Continue,
        }
    }

    /// Handle one stream item.
    fn on_item(&mut self, item: StreamItem) -> Action {
        let e = match item {
            StreamItem::Delta(d) => {
                if self.mine(Some(&d.turn_id)) {
                    self.print(&d.text);
                }
                return Action::Continue;
            }
            StreamItem::Event(e) => e,
            StreamItem::Reconnecting { .. } => return Action::Continue,
        };
        match &e.kind {
            EventKind::TurnStarted {
                turn_id, user_seq, ..
            }
            | EventKind::SteerApplied { turn_id, user_seq }
                if *user_seq == self.user_seq =>
            {
                self.turn = Some(turn_id.clone());
                return Action::Continue;
            }
            _ => {}
        }
        if self.turn.is_none() && matches!(e.kind, EventKind::TurnStopped { .. }) {
            // a stop drops queued messages: ours will not be answered
            eprintln!("the thread was stopped before this message was answered");
            return Action::Exit(ExitCode::from(1));
        }
        if !self.mine(e.kind.turn_id()) {
            return Action::Continue;
        }
        match e.kind {
            EventKind::AssistantMessage { text, .. } => {
                if !self.step_printed {
                    self.print(&text); // deltas were missed (e.g. sent before we subscribed)
                }
                self.step_printed = false;
                Action::Continue
            }
            EventKind::ToolCall { tool, args, .. } => {
                self.end_line();
                eprintln!("tool {tool} {}", compact(&args));
                Action::Continue
            }
            EventKind::TemporalFix {
                original, fixed, ..
            } => {
                self.end_line();
                eprintln!("corrected a weekday: «{original}» → «{fixed}»");
                Action::Continue
            }
            EventKind::ToolResult {
                tool,
                content,
                is_error,
                duration_ms,
                ..
            } => {
                if is_error {
                    let first: String = content
                        .lines()
                        .next()
                        .unwrap_or("")
                        .chars()
                        .take(200)
                        .collect();
                    eprintln!("tool {tool} error ({duration_ms} ms): {first}");
                } else {
                    eprintln!("tool {tool} ok ({duration_ms} ms)");
                }
                Action::Continue
            }
            EventKind::ApprovalRequested {
                call_id,
                tool,
                args,
                risk,
                details,
                project,
                ..
            } => {
                self.end_line();
                Action::Ask(Ask {
                    call_id,
                    tool,
                    risk,
                    args,
                    details,
                    project,
                })
            }
            EventKind::ApprovalResolved {
                call_id,
                tool,
                decision,
                ..
            } => {
                eprintln!("approval for {tool}: {}", decision.as_str());
                self.resolved.insert(call_id);
                Action::Continue
            }
            EventKind::TurnFinished { usage, .. } => {
                self.end_line();
                let n = |v: Option<u64>| v.map_or("?".to_string(), |v| v.to_string());
                if usage.input_tokens.is_some() || usage.output_tokens.is_some() {
                    eprintln!(
                        "tokens: in {}, out {}",
                        n(usage.input_tokens),
                        n(usage.output_tokens)
                    );
                }
                Action::Exit(ExitCode::SUCCESS)
            }
            EventKind::TurnFailed { class, message, .. } => {
                self.end_line();
                eprintln!(
                    "{}",
                    crate::lang::error_lines(crate::lang::cached(), &class, &message)
                );
                Action::Exit(ExitCode::from(1))
            }
            EventKind::TurnStopped { .. } => {
                self.end_line();
                eprintln!("the turn was stopped");
                Action::Exit(ExitCode::from(1))
            }
            EventKind::ActionDone {
                summary, undo_id, ..
            } => {
                self.end_line();
                match undo_id {
                    Some(id) => eprintln!("✓ {summary} · undo: lh undo {id}"),
                    None => eprintln!("✓ {summary}"),
                }
                Action::Continue
            }
            _ => Action::Continue,
        }
    }
}

/// `lh approve <thread> <call_id> allow|deny|allow-thread`.
pub async fn approve(base: &str, thread: &str, call_id: &str, decision: Decision) -> ExitCode {
    let d = Daemon::from_env(base);
    let path = format!("/v1/threads/{thread}/approvals/{call_id}");
    match d
        .post::<ApprovalResolved>(&path, &ResolveApproval { decision })
        .await
    {
        Ok(r) => {
            println!("{}: {}", r.call_id, r.decision.as_str());
            ExitCode::SUCCESS
        }
        Err(f) => report(f, d.base()),
    }
}

/// Readable transcript of a journal.
pub fn transcript(t: &Thread, events: &[ThreadEvent]) -> String {
    let mut out = format!(
        "thread {}: {}\n",
        t.id,
        t.title.as_deref().unwrap_or("(untitled)")
    );
    let mut model = String::new();
    for e in events {
        match &e.kind {
            EventKind::UserMessage {
                text,
                tool_hint,
                context_refs,
                ..
            } => {
                out.push_str(&format!("\nyou: {text}\n"));
                if let Some(t) = tool_hint {
                    out.push_str(&format!("  [tool: {t}]\n"));
                }
                if !context_refs.is_empty() {
                    let r: Vec<String> = context_refs.iter().map(|r| r.to_string()).collect();
                    out.push_str(&format!("  [context: {}]\n", r.join(", ")));
                }
            }
            EventKind::TurnStarted { model: m, .. } => model = m.clone(),
            EventKind::AssistantMessage { text, partial, .. } => {
                let mark = if *partial { ", partial" } else { "" };
                out.push_str(&format!("\nassistant ({model}{mark}): {text}\n"));
            }
            EventKind::TurnFinished { .. } => {}
            EventKind::TurnFailed { class, message, .. } => {
                out.push_str(&format!("\n[failed: {class}: {message}]\n"))
            }
            EventKind::TurnStopped { .. } => out.push_str("\n[stopped]\n"),
            EventKind::ToolCall { tool, args, .. } => {
                out.push_str(&format!("\n[tool {tool} {}]\n", compact(args)))
            }
            EventKind::ToolResult {
                tool,
                content,
                is_error,
                original_bytes,
                ..
            } => {
                let status = if *is_error { "error" } else { "ok" };
                let first: String = content.chars().take(200).collect();
                let more = if content.chars().count() > 200 || original_bytes.is_some() {
                    "…"
                } else {
                    ""
                };
                out.push_str(&format!("[{tool} {status}: {first}{more}]\n"));
            }
            EventKind::ApprovalRequested {
                tool,
                risk,
                details,
                ..
            } => {
                out.push_str(&format!(
                    "[approval requested: {tool} ({})]\n",
                    risk.as_str()
                ));
                if let Some(d) = details {
                    out.push_str(d);
                    if !d.ends_with('\n') {
                        out.push('\n');
                    }
                }
            }
            EventKind::ApprovalResolved { tool, decision, .. } => {
                out.push_str(&format!("[approval {tool}: {}]\n", decision.as_str()))
            }
            EventKind::SteerApplied { .. } => out.push_str("[delivered into the running turn]\n"),
            EventKind::MemoryContext { fact_ids, .. } => out.push_str(&format!(
                "[memory_context: {} fact(s): {}]\n",
                fact_ids.len(),
                fact_ids.join(", ")
            )),
            EventKind::TemporalFix {
                original, fixed, ..
            } => out.push_str(&format!("[temporal_fix: «{original}» → «{fixed}»]\n")),
            EventKind::GrantRevoked { tool } => {
                out.push_str(&format!("[allow for this thread revoked: {tool}]\n"))
            }
            EventKind::ActionDone {
                summary, undo_id, ..
            } => match undo_id {
                Some(id) => out.push_str(&format!("[done: {summary} · undo: lh undo {id}]\n")),
                None => out.push_str(&format!("[done: {summary}]\n")),
            },
            EventKind::ActionUndone { summary, .. } => {
                out.push_str(&format!("[undone: {summary}]\n"))
            }
        }
    }
    out
}

pub async fn show(base: &str, id: &str) -> ExitCode {
    let d = Daemon::from_env(base);
    let res = async {
        let t: Thread = d.get(&format!("/v1/threads/{id}")).await?;
        let e: EventList = d.get(&format!("/v1/threads/{id}/events")).await?;
        Ok::<_, Failure>(transcript(&t, &e.events))
    }
    .await;
    match res {
        Ok(text) => {
            print!("{text}");
            ExitCode::SUCCESS
        }
        Err(f) => report(f, d.base()),
    }
}

/// `lh undo [ID] [--thread T] [--json]`: undo one action, or list recent ones (change
/// undoable-actions).
pub async fn undo(base: &str, id: Option<&str>, thread: Option<&str>, json: bool) -> ExitCode {
    let d = Daemon::from_env(base);
    match id {
        Some(id) => match d
            .post::<lh_proto::UndoEntry>(&format!("/v1/undo/{id}"), &serde_json::json!({}))
            .await
        {
            Ok(e) if json => {
                println!("{}", serde_json::to_string_pretty(&e).unwrap_or_default());
                ExitCode::SUCCESS
            }
            Ok(e) => {
                println!("undone: {}", e.summary);
                ExitCode::SUCCESS
            }
            Err(f) => report(f, d.base()),
        },
        None => {
            let path = match thread {
                Some(t) => format!("/v1/undo?thread_id={t}"),
                None => "/v1/undo".to_string(),
            };
            match d.get::<lh_proto::UndoList>(&path).await {
                Ok(l) if json => {
                    println!("{}", serde_json::to_string_pretty(&l).unwrap_or_default());
                    ExitCode::SUCCESS
                }
                Ok(l) => {
                    if l.entries.is_empty() {
                        println!("nothing to undo");
                    }
                    for e in l.entries.iter().take(20) {
                        let state = match &e.undone_at {
                            Some(_) => "undone".to_string(),
                            None => format!("until {}", e.expires_at),
                        };
                        println!("{}  {}  ({state})", e.id, e.summary);
                    }
                    ExitCode::SUCCESS
                }
                Err(f) => report(f, d.base()),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(seq: u64, kind: EventKind) -> String {
        serde_json::to_string(&ThreadEvent {
            seq,
            ts: String::new(),
            kind,
        })
        .unwrap()
    }

    #[test]
    fn follow_ends_on_own_turn_or_dropped_queue() {
        let mut f = Follow::new(3);
        // another turn's end does not end ours once we know our turn
        let started = |t: &str, u| EventKind::TurnStarted {
            turn_id: t.into(),
            model: "m".into(),
            user_seq: u,
        };
        let exits = |a: Action| matches!(a, Action::Exit(_));
        assert!(!exits(f.on("turn_started", &ev(4, started("mine", 3)))));
        let other_end = EventKind::TurnStopped {
            turn_id: "other".into(),
        };
        assert!(!exits(f.on("turn_stopped", &ev(5, other_end.clone()))));
        let fin = |t: &str| EventKind::TurnFinished {
            turn_id: t.into(),
            stop_reason: "end_turn".into(),
            usage: Default::default(),
        };
        assert!(exits(f.on("turn_finished", &ev(6, fin("mine")))));
        // still queued when the thread is stopped: our message is dropped
        let mut q = Follow::new(3);
        assert!(exits(q.on("turn_stopped", &ev(4, other_end))));
        // steered into a running turn: that turn is ours
        let mut s = Follow::new(5);
        assert!(!exits(s.on("turn_started", &ev(2, started("running", 1)))));
        let steer = EventKind::SteerApplied {
            turn_id: "running".into(),
            user_seq: 5,
        };
        assert!(!exits(s.on("steer_applied", &ev(7, steer))));
        assert!(exits(s.on("turn_finished", &ev(9, fin("running")))));
    }
}
