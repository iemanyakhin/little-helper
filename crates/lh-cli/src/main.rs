//! `lh` CLI (specs: cli-doctor, cli-models, chatgpt-signin, cli-chat, service-autostart,
//! memory-facts, memory-review, git-backup, memory-mcp-server, temporal, cli-settings).

mod backup;
mod brief;
mod calendar;
mod capture;
mod chat;
mod chatgpt;
mod clarify;
mod code;
mod doctor;
mod eval;
mod goals;
mod index;
mod lang;
mod listen;
mod localtime;
mod mcp;
mod mcp_servers;
mod memory;
mod models;
mod office;
mod people;
mod project;
mod remind;
mod review;
mod route;
mod say;
mod secrets;
mod service;
mod settings;
mod skills;
mod tasks;
mod telegram;
mod threads;

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use clap::{Parser, Subcommand, ValueEnum};

#[derive(Parser)]
#[command(name = "lh", version, about = "Little Helper personal agent CLI")]
struct Cli {
    /// Base URL of the Little Helper daemon.
    #[arg(
        long,
        global = true,
        env = "LH_DAEMON",
        default_value = "http://127.0.0.1:38470"
    )]
    daemon: String,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Check that this machine is ready for Little Helper.
    Doctor {
        /// Print a JSON report instead of text.
        #[arg(long)]
        json: bool,
    },
    /// Show whether the daemon is running.
    Status,
    /// List configured model providers and key status, or a provider's remote catalog.
    Models {
        /// Only this provider.
        provider: Option<String>,
        /// Fetch the provider's model list from its `/models` endpoint.
        #[arg(long, requires = "provider")]
        remote: bool,
        /// With --remote: only ids containing this text (case-insensitive).
        #[arg(long, requires = "remote")]
        filter: Option<String>,
        /// Print JSON.
        #[arg(long)]
        json: bool,
    },
    /// One-shot question to a model; the answer streams to stdout.
    Ask {
        /// Model address `<provider>/<model>`, e.g. `kimi/kimi-k3`.
        #[arg(short, long)]
        model: String,
        /// System prompt.
        #[arg(long)]
        system: Option<String>,
        /// JSON schema file: request structured output and print the validated JSON.
        #[arg(long)]
        json_schema: Option<PathBuf>,
        prompt: String,
    },
    /// Manage secrets (API keys) in the OS secret store.
    Secret {
        #[command(subcommand)]
        command: secrets::SecretCommand,
    },
    /// Sign in with ChatGPT to use your ChatGPT plan (opens the browser).
    Login {
        provider: SignInProvider,
        /// Register another ChatGPT account instead of signing in to the active one.
        #[arg(long, conflicts_with = "account")]
        new_account: bool,
        /// Do not open the browser; only print the URL (e.g. over SSH with a port forward).
        #[arg(long)]
        no_browser: bool,
        /// Sign in to this saved account (label or client id) and make it active.
        #[arg(long)]
        account: Option<String>,
    },
    /// Sign out: revoke the session and clear local tokens (the registration is kept).
    Logout {
        provider: SignInProvider,
        /// Account label or client id (default: the active account).
        #[arg(long)]
        account: Option<String>,
    },
    /// List ChatGPT accounts, their plan-usage state and the active one.
    Accounts,
    /// Send a message through the daemon and stream the answer (new thread unless -t).
    Chat {
        /// Continue this thread.
        #[arg(short, long)]
        thread: Option<String>,
        /// Model address `<provider>/<model>` (default: the thread's model, else
        /// `default_model` in settings.yaml).
        #[arg(short, long)]
        model: Option<String>,
        /// Link the thread to a project first: a workspace project (folder) name or id, else a
        /// task project outcome; `none` unlinks.
        #[arg(long)]
        project: Option<String>,
        /// Attach context the daemon resolves: `task:<id>`, `project:<id>`, `fact:<id>`,
        /// `event:<id>`, `thread:<id>`, `file:<path>`; repeatable.
        #[arg(long = "ref", value_name = "KIND:ID")]
        refs: Vec<String>,
        /// The message, or a command: /capture <text>, /brief, /now [@context],
        /// /remember <fact>, /model <provider/model>, /project <name|->.
        text: String,
    },
    /// Resolve a pending tool approval of a thread.
    Approve {
        thread: String,
        call_id: String,
        decision: ApprovalDecision,
    },
    /// Undo an action the assistant did without asking (within an hour); without an id, list
    /// recent actions.
    Undo {
        id: Option<String>,
        /// Only actions of this conversation.
        #[arg(long)]
        thread: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// List conversation threads, pinned first, then newest; filter by project, archive,
    /// deleted, or find words in titles and messages.
    Threads(threads::ListArgs),
    /// Work with one thread.
    Thread {
        #[command(subcommand)]
        command: ThreadCommand,
    },
    /// What the assistant remembers about you: list, add, edit, forget, erase, review.
    Memory {
        #[command(subcommand)]
        command: MemoryCommand,
    },
    /// MCP: share your memory with other agents (serve, log, install) and connect MCP servers
    /// whose tools the assistant uses (add, list, rm, tools).
    Mcp {
        #[command(subcommand)]
        command: McpCommand,
    },
    /// Read and change settings (settings.yaml) through the daemon.
    Settings {
        #[command(subcommand)]
        command: SettingsCommand,
    },
    /// Optional modules such as "Productivity and goals": list, enable, disable.
    Module {
        #[command(subcommand)]
        command: ModuleCommand,
    },
    /// Put a thought into the Inbox at once: `lh capture "купить молоко завтра"` (text from
    /// stdin when none is given), with files via --file.
    Capture {
        /// The text (words are joined with spaces); none or `-`: read stdin.
        text: Vec<String>,
        /// Attach a file (copied into the data directory); repeatable.
        #[arg(short, long = "file")]
        files: Vec<PathBuf>,
        /// Print the stored item as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Recognize speech in a recording: `lh listen --file x.wav` prints the text (on this Mac,
    /// whisper.cpp); --capture sends it to the Inbox, --download fetches the speech model.
    Listen {
        /// The recording: WAV, WebM, Ogg/Opus, M4A/AAC, CAF, AIFF or FLAC.
        #[arg(short, long)]
        file: Option<PathBuf>,
        /// auto (Russian or English), ru or en; default: voice_input.language.
        #[arg(long)]
        language: Option<String>,
        /// The project the text is for (a local-only project never uses a cloud recognizer).
        #[arg(long)]
        project: Option<String>,
        /// Put the text into the Inbox (dates are suggested as for `lh capture`).
        #[arg(long)]
        capture: bool,
        /// Download the speech model first (about 500 MB, once), with progress.
        #[arg(long)]
        download: bool,
        /// Print JSON.
        #[arg(long)]
        json: bool,
    },
    /// Inbox items: list, show, remove, clarify (suggestion cards), accept, reject.
    Inbox {
        #[command(subcommand)]
        command: InboxCommand,
    },
    /// Next actions by context; with --context/--time/--energy/--now: what to do now, ranked.
    Actions {
        /// Only actions for this context, e.g. @телефон (repeatable); actions without a
        /// context always fit.
        #[arg(long = "context", short = 'c')]
        contexts: Vec<String>,
        /// Available time, e.g. 15m, 1h, 1h30m.
        #[arg(long, short = 't')]
        time: Option<String>,
        /// Energy you have: low, medium or high.
        #[arg(long, short = 'e')]
        energy: Option<String>,
        /// Rank all next actions (what now) without filters.
        #[arg(long)]
        now: bool,
        /// Include deferred actions (grouped list).
        #[arg(long)]
        deferred: bool,
        /// At most this many ranked actions (default 5).
        #[arg(long)]
        limit: Option<usize>,
        /// Print JSON.
        #[arg(long)]
        json: bool,
    },
    /// Projects (desired outcomes) with their next actions; marks projects without one.
    Projects {
        /// Projects of every status (default: active).
        #[arg(long)]
        all: bool,
        /// Print JSON.
        #[arg(long)]
        json: bool,
    },
    /// Projects: folders with their own memory and AGENTS.md (new, add, list, show, open,
    /// rename, rm, link, unlink, sync). Task projects (outcomes) are `lh projects`.
    Project {
        #[command(subcommand)]
        command: project::ProjectCommand,
    },
    /// A code task in a code project through Codex (with your ChatGPT sign-in): lh code app
    /// "добавь тесты для парсера".
    Code(Box<code::CodeArgs>),
    /// Model routing: which model a task would use and why, budgets and spending.
    Route {
        #[command(subcommand)]
        command: route::RouteCommand,
    },
    /// Skills (SKILL.md folders, the format of Claude Code, Codex and Hermes): list, add
    /// (import from a folder, claude, codex or git), rm, show.
    Skills {
        #[command(subcommand)]
        command: skills::SkillsCommand,
    },
    /// People you know: list, show («последний контакт N дней назад»), add, alias, merge,
    /// split, note, log, capture («встретил Ивана…») and its review.
    People {
        #[command(subcommand)]
        command: people::PeopleCommand,
    },
    /// Document index: status, add, rm, rebuild (project folders are indexed
    /// automatically).
    Index {
        #[command(subcommand)]
        command: index::IndexCommand,
    },
    /// Edit XLSX/DOCX/PPTX files by typed operations (diff, apply with confirmation, undo,
    /// history); the previous version is kept.
    Office {
        #[command(subcommand)]
        command: office::OfficeCommand,
    },
    /// Search indexed documents: hits with locators (`Бюджет.xlsx, Лист1!B12`).
    Search {
        query: String,
        /// Only this project (name or id).
        #[arg(long)]
        project: Option<String>,
        /// spreadsheet, document, presentation, pdf or text.
        #[arg(long)]
        kind: Option<String>,
        #[arg(long)]
        limit: Option<usize>,
        #[arg(long)]
        json: bool,
    },
    /// Create a project from a template: `lh new --template documents "Отчёт Q4"`.
    New {
        name: String,
        #[arg(long, short)]
        template: Option<String>,
        /// Parent folder (default: projects.root, ~/Projects).
        #[arg(long = "in")]
        location: Option<String>,
        #[arg(long = "var", value_name = "NAME=VALUE")]
        vars: Vec<String>,
        /// Run the template's post-create commands without asking.
        #[arg(long)]
        yes: bool,
        #[arg(long)]
        json: bool,
    },
    /// Project templates: list, show, save.
    Template {
        #[command(subcommand)]
        command: project::TemplateCommand,
    },
    /// What you are waiting for from other people, by follow-up date.
    Waiting {
        /// Print JSON.
        #[arg(long)]
        json: bool,
    },
    /// Someday/maybe items and projects.
    Someday {
        /// Print JSON.
        #[arg(long)]
        json: bool,
    },
    /// Mark a task item done.
    Done {
        id: String,
        /// Print JSON.
        #[arg(long)]
        json: bool,
    },
    /// Goals with progress computed by code: list, show, add, checkin, analyze, accept,
    /// reject, reflect, delete.
    Goals {
        #[command(subcommand)]
        command: goals::GoalsCommand,
    },
    /// The morning brief: today's (or --date's) stored brief, or a new one with --now.
    Brief {
        /// Build a brief now instead of showing the stored one.
        #[arg(long)]
        now: bool,
        /// The day, YYYY-MM-DD (default today).
        #[arg(long)]
        date: Option<String>,
        /// Print JSON.
        #[arg(long)]
        json: bool,
    },
    /// Read text aloud with a local voice (a downloaded Piper voice or the system's): `lh say "текст"`, `--voices`, `--stop`.
    Say(say::SayArgs),
    /// Set a reminder: `lh remind завтра в 10 позвонить Олегу`, or the text with --at.
    Remind {
        /// What to remind of; with the time phrase unless --at is given.
        #[arg(required = true)]
        text: Vec<String>,
        /// When: an ISO date/datetime or a phrase («завтра в 10»).
        #[arg(long)]
        at: Option<String>,
        /// Print JSON.
        #[arg(long)]
        json: bool,
    },
    /// Reminders that have not gone out yet (--all: every one); cancel one.
    Reminders {
        #[command(subcommand)]
        command: Option<remind::RemindersCommand>,
        /// Every reminder, also delivered and cancelled ones.
        #[arg(long)]
        all: bool,
        /// Print JSON.
        #[arg(long)]
        json: bool,
    },
    /// The weekly review: start or continue it and print its steps; accept, skip, step, finish.
    Review {
        #[command(subcommand)]
        command: Option<review::ReviewCommand>,
        /// Start a new review even when one is open.
        #[arg(long)]
        fresh: bool,
        /// Print JSON.
        #[arg(long)]
        json: bool,
    },
    /// The Telegram bot: status, pair your chat, unpair, send a test message.
    Telegram {
        #[command(subcommand)]
        command: telegram::TelegramCommand,
    },
    /// Your calendars, read-only: list, events, connect (EventKit, CalDAV), disconnect, sync.
    Calendar {
        #[command(subcommand)]
        command: calendar::CalendarCommand,
    },
    /// Backup of your memory to git: status, commit now, remote.
    Backup {
        #[command(subcommand)]
        command: BackupCommand,
    },
    /// Restore memory from a backup repository (git URL or path) on a machine without memory.
    Restore {
        /// Git URL or path of the backup repository.
        source: String,
        /// Replace existing memory (a copy of the old memory is kept).
        #[arg(long)]
        replace: bool,
    },
    /// Run the daemon as a per-user service that starts at login (launchd / systemd --user).
    Service {
        #[command(subcommand)]
        command: ServiceCommand,
    },
    /// Evaluation sets.
    Eval {
        #[command(subcommand)]
        command: EvalCommand,
    },
}

#[derive(Subcommand)]
enum EvalCommand {
    /// Dates and times: accuracy of the rules, the model and the full pipeline on temporal-ru-en.
    Temporal {
        /// Only the rules (no model requests).
        #[arg(long)]
        rules_only: bool,
        /// Model for the cases the rules do not cover, e.g. `chatgpt/gpt-6-luna`.
        #[arg(short, long)]
        model: Option<String>,
        /// Also run the model alone on every case (one request per case).
        #[arg(long, requires = "model")]
        baseline_all: bool,
        /// Skip the model-alone run on the cases the rules leave (one request per such case).
        #[arg(long, requires = "model", conflicts_with = "baseline_all")]
        pipeline_only: bool,
        /// Deadline of one model request in seconds (default 30, as in the daemon's fallback);
        /// a request past it counts as a miss.
        #[arg(long, requires = "model", value_name = "SECONDS")]
        deadline: Option<f64>,
        /// Another set (JSONL) instead of the built-in one.
        #[arg(long)]
        file: Option<PathBuf>,
        /// Print every case that fails.
        #[arg(short, long)]
        verbose: bool,
    },
}

#[derive(Subcommand)]
enum ServiceCommand {
    /// Install (or reinstall) the service and start it now. Copies `lhd` to a pinned location in
    /// the data directory, so later builds do not change what the service runs.
    Install {
        /// The `lhd` binary to copy (default: the `lhd` next to `lh`).
        #[arg(long)]
        lhd: Option<PathBuf>,
        /// macOS: accept an ad-hoc signed or unsigned `lhd` as it is. Without it such a build is
        /// signed with the "Little Helper Dev" identity (refused when it does not exist).
        #[arg(long)]
        allow_unsigned: bool,
    },
    /// Replace the pinned `lhd` with a new build and restart the service (only if it differs).
    Update {
        /// The `lhd` binary to copy (default: the `lhd` next to `lh`).
        #[arg(long)]
        lhd: Option<PathBuf>,
        /// macOS: accept an ad-hoc signed or unsigned `lhd` as it is. Without it such a build is
        /// signed with the "Little Helper Dev" identity (refused when it does not exist).
        #[arg(long)]
        allow_unsigned: bool,
    },
    /// Stop and remove the service (your data is kept).
    Uninstall,
    /// Show whether the service is installed and running.
    Status,
    /// Restart the daemon.
    Restart,
    /// Print the last 200 lines of the daemon log.
    Logs {
        /// Keep printing new lines.
        #[arg(short, long)]
        follow: bool,
    },
}

#[derive(Subcommand)]
enum McpCommand {
    /// Run the MCP server on stdio (started by the MCP client, not by hand).
    Serve,
    /// Which agent searched what, and when (last 90 days, newest first).
    Log {
        /// At most this many entries.
        #[arg(long, default_value_t = 100)]
        limit: usize,
        /// Print JSON.
        #[arg(long)]
        json: bool,
    },
    /// Print the configuration a client needs to start `lh mcp serve` (or add it with --write).
    Install {
        client: mcp::Client,
        /// Add it to the client's user configuration (a backup of the old file is kept).
        #[arg(long)]
        write: bool,
    },
    /// Add an MCP server whose tools the assistant may use (stdio after `--`, or --url).
    Add(Box<mcp_servers::AddArgs>),
    /// MCP servers the assistant uses and their state.
    List {
        /// Include this project's servers (.lh/mcp.yaml).
        #[arg(long)]
        project: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Remove an MCP server.
    Rm {
        name: String,
        #[arg(long)]
        project: Option<String>,
    },
    /// Connect to a server and list its tools with their risk class.
    Tools {
        name: String,
        #[arg(long)]
        project: Option<String>,
        #[arg(long)]
        json: bool,
    },
}

#[derive(Subcommand)]
enum BackupCommand {
    /// Last commit, pending changes, remote and push state.
    Status {
        /// Print JSON.
        #[arg(long)]
        json: bool,
    },
    /// Export memory and commit now.
    Now,
    /// Set or clear the git remote the backup is pushed to.
    Remote {
        #[command(subcommand)]
        command: RemoteCommand,
    },
}

#[derive(Subcommand)]
enum RemoteCommand {
    /// Push the backup to this git URL (use a PRIVATE repository).
    Set {
        url: String,
        /// Do not ask when the repository is public.
        #[arg(long)]
        yes: bool,
    },
    /// Stop pushing; the backup stays local.
    Clear,
}

#[derive(Subcommand)]
enum MemoryCommand {
    /// List current facts (newest first).
    List {
        /// Only this kind: preference, fact, person, rule, other.
        #[arg(long)]
        kind: Option<String>,
        /// Only facts containing this text (case-insensitive).
        #[arg(long)]
        text: Option<String>,
        /// Also list facts that were replaced or forgotten.
        #[arg(long)]
        history: bool,
        /// Facts that were current at this instant (RFC 3339, e.g. 2026-11-01T12:00:00+03:00).
        #[arg(long)]
        as_of: Option<String>,
        /// Only facts about this entity.
        #[arg(long)]
        entity: Option<String>,
        /// Print JSON.
        #[arg(long)]
        json: bool,
    },
    /// Show one fact with its source and history.
    Show {
        id: String,
        /// Print the history as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Remember a fact (source: manual).
    Add {
        text: String,
        /// preference, fact (default), person, rule, other.
        #[arg(long)]
        kind: Option<String>,
        /// What the fact is about (repeatable).
        #[arg(long = "entity")]
        entities: Vec<String>,
        /// Never send this fact to cloud models.
        #[arg(long)]
        private: bool,
        /// Pin the fact.
        #[arg(long)]
        pin: bool,
    },
    /// Replace a fact's text; the old version stays in the history.
    Edit { id: String, text: String },
    /// Stop remembering a fact; it stays in the history.
    Forget { id: String },
    /// Delete a fact and its whole history for good (asks for confirmation).
    Erase {
        id: String,
        /// Do not ask (for scripts).
        #[arg(long)]
        yes: bool,
    },
    /// Pin a fact (or unpin it with --off).
    Pin {
        id: String,
        #[arg(long)]
        off: bool,
    },
    /// Mark a fact private: never sent to cloud models (or clear the mark with --off).
    Private {
        id: String,
        #[arg(long)]
        off: bool,
    },
    /// Walk the queue of facts proposed from your conversations.
    Review,
    /// Rebuild the memory search index from the store.
    Reindex,
    /// Find facts about other people in project memory that are not private (they would go to
    /// the project's `.lh/memory/` in git); a dry run unless --apply, which marks them private.
    PrivatizePeople {
        #[arg(long)]
        apply: bool,
    },
}

#[derive(Subcommand)]
enum SettingsCommand {
    /// Print the effective settings, or one value (dotted key, e.g. nudges.tone).
    Get {
        key: Option<String>,
        /// Print JSON.
        #[arg(long)]
        json: bool,
    },
    /// Change one key, e.g. `lh settings set nudges.tone coach` (value read as YAML).
    Set { key: String, value: String },
    /// Restore a key's default.
    Reset { key: String },
}

#[derive(Subcommand)]
enum ModuleCommand {
    /// Modules with their state, parts, screens, jobs and tools.
    List {
        /// Print JSON.
        #[arg(long)]
        json: bool,
    },
    /// Turn a module (or one of its parts) on.
    Enable {
        id: String,
        #[arg(long)]
        part: Option<String>,
    },
    /// Turn a module (or one of its parts) off; its data is kept.
    Disable {
        id: String,
        #[arg(long)]
        part: Option<String>,
    },
}

#[derive(Subcommand)]
enum InboxCommand {
    /// Items waiting in the Inbox, oldest first.
    List {
        /// Items of every status.
        #[arg(long, conflicts_with = "status")]
        all: bool,
        /// Items with this status: inbox, processed, trashed.
        #[arg(long)]
        status: Option<String>,
        /// Print JSON.
        #[arg(long)]
        json: bool,
    },
    /// One item with its source, suggested date and files.
    Show {
        id: String,
        /// Print JSON.
        #[arg(long)]
        json: bool,
    },
    /// Delete an item and its files.
    Rm { id: String },
    /// Go through the Inbox: a suggestion card per item (needs the productivity module and a
    /// model); answer a/d/e/r/s/q per card.
    Clarify {
        /// Only these items (default: every item in the Inbox).
        ids: Vec<String>,
        /// Clarify all in one batch and print the cards as JSON; accepts nothing.
        #[arg(long)]
        json: bool,
    },
    /// Accept an item's suggestion, optionally with changes.
    Accept {
        id: String,
        /// action, project, waiting, someday, reference or trash.
        #[arg(long)]
        kind: Option<String>,
        /// The next action (verb first).
        #[arg(long)]
        action: Option<String>,
        /// Project outcome (`-` clears).
        #[arg(long)]
        project: Option<String>,
        /// Context, e.g. @дом (`-` clears).
        #[arg(long)]
        context: Option<String>,
        /// Due date: ISO date/datetime or a phrase like "в пятницу" (`-` clears).
        #[arg(long)]
        due: Option<String>,
        /// Person, for kind waiting (`-` clears).
        #[arg(long)]
        waiting_on: Option<String>,
        /// low, medium or high (`-` clears).
        #[arg(long)]
        energy: Option<String>,
        /// Minutes (0 clears).
        #[arg(long)]
        estimate: Option<u32>,
        /// Already done (two-minute rule).
        #[arg(long)]
        done: bool,
        /// Remember the chosen date of an ambiguous phrase as a time rule.
        #[arg(long)]
        remember_rule: bool,
        /// Apply the changes above to this part of a split suggestion (1-based; default 1).
        /// All parts are created either way.
        #[arg(long)]
        part: Option<usize>,
        /// Print JSON.
        #[arg(long)]
        json: bool,
    },
    /// Reject an item's suggestion; the item stays in the Inbox.
    Reject {
        id: String,
        /// Reject only this part of a split suggestion (1-based); the other parts stay.
        #[arg(long)]
        part: Option<usize>,
    },
}

#[derive(Subcommand)]
enum ThreadCommand {
    /// Print the thread as a transcript.
    Show { id: String },
    /// Give the thread a new title.
    Rename {
        id: String,
        #[arg(required = true, num_args = 1..)]
        title: Vec<String>,
    },
    /// Move the thread to a project (name or id), or `none` for no project.
    Move { id: String, project: String },
    /// Pin the thread to the top of the list.
    Pin { id: String },
    /// Unpin the thread.
    Unpin { id: String },
    /// Move the thread to the archive.
    Archive { id: String },
    /// Bring the thread back from the archive.
    Unarchive { id: String },
    /// Delete the thread; it can be restored for `threads.keep_deleted_days` days (30).
    Delete { id: String },
    /// Restore a deleted thread.
    Restore { id: String },
}

#[derive(Clone, Copy, ValueEnum)]
enum ApprovalDecision {
    /// Run this call.
    Allow,
    /// Do not run it; the model is told the user denied it.
    Deny,
    /// Run it and later calls of the same tool in this conversation without asking.
    AllowThread,
    /// Run it and later calls of the same tool in every conversation of the project.
    AllowProject,
}

impl From<ApprovalDecision> for lh_proto::Decision {
    fn from(d: ApprovalDecision) -> Self {
        match d {
            ApprovalDecision::Allow => lh_proto::Decision::Allow,
            ApprovalDecision::Deny => lh_proto::Decision::Deny,
            ApprovalDecision::AllowThread => lh_proto::Decision::AllowThread,
            ApprovalDecision::AllowProject => lh_proto::Decision::AllowProject,
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum SignInProvider {
    Chatgpt,
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    lh_models::init_tls();
    let cli = Cli::parse();
    match cli.command {
        Command::Doctor { json } => doctor::run(&cli.daemon, json).await,
        Command::Status => status(&cli.daemon).await,
        Command::Models {
            provider,
            remote,
            filter,
            json,
        } => match (remote, provider.as_deref()) {
            (true, Some(p)) => models::remote_models(p, filter.as_deref(), json).await,
            (_, p) => models::models(&cli.daemon, p, json).await,
        },
        Command::Eval {
            command:
                EvalCommand::Temporal {
                    rules_only,
                    model,
                    baseline_all,
                    pipeline_only,
                    deadline,
                    file,
                    verbose,
                },
        } => {
            let deadline = match deadline {
                Some(s) if s.is_finite() && s > 0.0 => Some(std::time::Duration::from_secs_f64(s)),
                Some(_) => {
                    eprintln!("error: --deadline must be a positive number of seconds");
                    return ExitCode::from(2);
                }
                None => None,
            };
            eval::temporal(eval::Options {
                file: file.as_deref(),
                rules_only,
                model: model.as_deref(),
                baseline_all,
                pipeline_only,
                deadline,
                verbose,
            })
            .await
        }
        Command::Ask {
            model,
            system,
            json_schema,
            prompt,
        } => models::ask(&model, system, json_schema.as_deref(), &prompt).await,
        Command::Secret { command } => secrets::run(&cli.daemon, command).await,
        Command::Login {
            provider: SignInProvider::Chatgpt,
            new_account,
            no_browser,
            account,
        } => chatgpt::login(new_account, no_browser, account).await,
        Command::Logout {
            provider: SignInProvider::Chatgpt,
            account,
        } => chatgpt::logout(account).await,
        Command::Accounts => chatgpt::accounts().await,
        Command::Chat {
            thread,
            model,
            project,
            refs,
            text,
        } => {
            chat::chat(
                &cli.daemon,
                chat::ChatArgs {
                    thread,
                    model,
                    project,
                    refs,
                    text,
                },
            )
            .await
        }
        Command::Approve {
            thread,
            call_id,
            decision,
        } => chat::approve(&cli.daemon, &thread, &call_id, decision.into()).await,
        Command::Undo { id, thread, json } => {
            chat::undo(&cli.daemon, id.as_deref(), thread.as_deref(), json).await
        }
        Command::Threads(a) => threads::list(&cli.daemon, a).await,
        Command::Thread { command } => {
            use threads::Action;
            let (id, action) = match command {
                ThreadCommand::Show { id } => return chat::show(&cli.daemon, &id).await,
                ThreadCommand::Rename { id, title } => (id, Action::Rename(title.join(" "))),
                ThreadCommand::Move { id, project } => (id, Action::Move(project)),
                ThreadCommand::Pin { id } => (id, Action::Pin(true)),
                ThreadCommand::Unpin { id } => (id, Action::Pin(false)),
                ThreadCommand::Archive { id } => (id, Action::Archive(true)),
                ThreadCommand::Unarchive { id } => (id, Action::Archive(false)),
                ThreadCommand::Delete { id } => (id, Action::Delete),
                ThreadCommand::Restore { id } => (id, Action::Restore),
            };
            threads::act(&cli.daemon, &id, action).await
        }
        Command::Memory { command } => memory_command(&cli.daemon, command).await,
        Command::Service { command } => service_command(&cli.daemon, command).await,
        Command::Mcp { command } => match command {
            McpCommand::Serve => mcp::serve(&cli.daemon).await,
            McpCommand::Log { limit, json } => mcp::log(&cli.daemon, limit, json).await,
            McpCommand::Install { client, write } => mcp::install(&cli.daemon, client, write),
            McpCommand::Add(a) => mcp_servers::add(&cli.daemon, *a).await,
            McpCommand::List { project, json } => {
                mcp_servers::list(&cli.daemon, project, json).await
            }
            McpCommand::Rm { name, project } => mcp_servers::rm(&cli.daemon, name, project).await,
            McpCommand::Tools {
                name,
                project,
                json,
            } => mcp_servers::tools(&cli.daemon, name, project, json).await,
        },
        Command::Settings { command } => match command {
            SettingsCommand::Get { key, json } => {
                settings::get(&cli.daemon, key.as_deref(), json).await
            }
            SettingsCommand::Set { key, value } => settings::set(&cli.daemon, &key, &value).await,
            SettingsCommand::Reset { key } => settings::reset(&cli.daemon, &key).await,
        },
        Command::Module { command } => match command {
            ModuleCommand::List { json } => settings::module_list(&cli.daemon, json).await,
            ModuleCommand::Enable { id, part } => {
                settings::module_switch(&cli.daemon, &id, part.as_deref(), true).await
            }
            ModuleCommand::Disable { id, part } => {
                settings::module_switch(&cli.daemon, &id, part.as_deref(), false).await
            }
        },
        Command::Capture { text, files, json } => {
            capture::capture(&cli.daemon, &text, &files, json).await
        }
        Command::Listen {
            file,
            language,
            project,
            capture,
            download,
            json,
        } => {
            listen::listen(
                &cli.daemon,
                listen::ListenArgs {
                    file,
                    language,
                    project,
                    capture,
                    download,
                    json,
                },
            )
            .await
        }
        Command::Inbox { command } => match command {
            InboxCommand::List { all, status, json } => {
                let s = if all {
                    "all".to_string()
                } else {
                    status.unwrap_or_else(|| "inbox".into())
                };
                capture::list(&cli.daemon, &s, json).await
            }
            InboxCommand::Show { id, json } => capture::show(&cli.daemon, &id, json).await,
            InboxCommand::Rm { id } => capture::rm(&cli.daemon, &id).await,
            InboxCommand::Clarify { ids, json } => clarify::clarify(&cli.daemon, &ids, json).await,
            InboxCommand::Accept {
                id,
                kind,
                action,
                project,
                context,
                due,
                waiting_on,
                energy,
                estimate,
                done,
                remember_rule,
                part,
                json,
            } => {
                let clear = |v: Option<String>| v.map(|s| if s == "-" { String::new() } else { s });
                let edit = lh_proto::ClarifyEdit {
                    kind,
                    next_action: action,
                    project: clear(project),
                    context: clear(context),
                    due: clear(due),
                    waiting_on: clear(waiting_on),
                    energy: clear(energy),
                    estimate_min: estimate,
                };
                let a = clarify::AcceptArgs {
                    edit,
                    done,
                    remember_rule,
                    part,
                    json,
                };
                clarify::accept(&cli.daemon, &id, a).await
            }
            InboxCommand::Reject { id, part } => clarify::reject(&cli.daemon, &id, part).await,
        },
        Command::Actions {
            contexts,
            time,
            energy,
            now,
            deferred,
            limit,
            json,
        } => {
            tasks::actions(
                &cli.daemon,
                tasks::ActionsArgs {
                    contexts,
                    time,
                    energy,
                    now,
                    deferred,
                    limit,
                    json,
                },
            )
            .await
        }
        Command::Projects { all, json } => tasks::projects(&cli.daemon, all, json).await,
        Command::Project { command } => project::run(&cli.daemon, command).await,
        Command::New {
            name,
            template,
            location,
            vars,
            yes,
            json,
        } => project::new(&cli.daemon, name, template, location, vars, yes, json).await,
        Command::Template { command } => project::template(&cli.daemon, command).await,
        Command::Index { command } => index::run(&cli.daemon, command).await,
        Command::Office { command } => office::run(command),
        Command::Skills { command } => skills::run(&cli.daemon, command).await,
        Command::People { command } => people::run(&cli.daemon, command).await,
        Command::Route { command } => route::run(&cli.daemon, command).await,
        Command::Code(a) => code::run(&cli.daemon, *a).await,
        Command::Search {
            query,
            project,
            kind,
            limit,
            json,
        } => index::search(&cli.daemon, query, project, kind, limit, json).await,
        Command::Waiting { json } => tasks::waiting(&cli.daemon, json).await,
        Command::Someday { json } => tasks::someday(&cli.daemon, json).await,
        Command::Done { id, json } => tasks::done(&cli.daemon, &id, json).await,
        Command::Goals { command } => goals::run(&cli.daemon, command).await,
        Command::Brief { now, date, json } => brief::run(&cli.daemon, now, date, json).await,
        Command::Say(a) => say::run(&cli.daemon, a).await,
        Command::Remind { text, at, json } => remind::remind(&cli.daemon, text, at, json).await,
        Command::Reminders { command, all, json } => {
            remind::reminders(&cli.daemon, command, all, json).await
        }
        Command::Review {
            command,
            fresh,
            json,
        } => review::run(&cli.daemon, command, fresh, json).await,
        Command::Telegram { command } => telegram::run(&cli.daemon, command).await,
        Command::Calendar { command } => calendar::run(&cli.daemon, command).await,
        Command::Backup { command } => match command {
            BackupCommand::Status { json } => backup::status(&cli.daemon, json).await,
            BackupCommand::Now => backup::now(&cli.daemon).await,
            BackupCommand::Remote {
                command: RemoteCommand::Set { url, yes },
            } => backup::remote_set(&cli.daemon, &url, yes).await,
            BackupCommand::Remote {
                command: RemoteCommand::Clear,
            } => backup::remote_clear(&cli.daemon).await,
        },
        Command::Restore { source, replace } => {
            backup::restore(&cli.daemon, &source, replace).await
        }
    }
}

async fn memory_command(daemon: &str, command: MemoryCommand) -> ExitCode {
    match command {
        MemoryCommand::List {
            kind,
            text,
            history,
            as_of,
            entity,
            json,
        } => {
            memory::list(
                daemon,
                memory::ListArgs {
                    kind,
                    text,
                    history,
                    as_of,
                    entity,
                    json,
                },
            )
            .await
        }
        MemoryCommand::Show { id, json } => memory::show(daemon, &id, json).await,
        MemoryCommand::Add {
            text,
            kind,
            entities,
            private,
            pin,
        } => memory::add(daemon, &text, kind, entities, private, pin).await,
        MemoryCommand::Edit { id, text } => memory::edit(daemon, &id, &text).await,
        MemoryCommand::Forget { id } => memory::forget(daemon, &id).await,
        MemoryCommand::Erase { id, yes } => memory::erase(daemon, &id, yes).await,
        MemoryCommand::Pin { id, off } => memory::pin(daemon, &id, !off).await,
        MemoryCommand::Private { id, off } => memory::private(daemon, &id, !off).await,
        MemoryCommand::Review => memory::review(daemon).await,
        MemoryCommand::Reindex => memory::reindex(daemon).await,
        MemoryCommand::PrivatizePeople { apply } => memory::privatize_people(daemon, apply).await,
    }
}

async fn service_command(daemon: &str, command: ServiceCommand) -> ExitCode {
    let ctx = service::Ctx::system();
    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("lh"));
    let res = match command {
        ServiceCommand::Install {
            lhd,
            allow_unsigned,
        } => match service::install_signed(
            &ctx,
            lhd.as_deref(),
            &exe,
            allow_unsigned,
            service::system_signer(ctx.os(), allow_unsigned).as_ref(),
        ) {
            Ok((def, pinned)) => {
                print!("{}", service::pinned_text(&pinned, ctx.os()));
                println!("service installed: {}", def.display());
                return wait_for_daemon(daemon, &ctx).await;
            }
            Err(e) => Err(e),
        },
        ServiceCommand::Update {
            lhd,
            allow_unsigned,
        } => match service::update_signed(
            &ctx,
            lhd.as_deref(),
            &exe,
            allow_unsigned,
            service::system_signer(ctx.os(), allow_unsigned).as_ref(),
        ) {
            Ok(pinned) => {
                print!("{}", service::pinned_text(&pinned, ctx.os()));
                if !pinned.changed {
                    return ExitCode::SUCCESS;
                }
                println!("service restarted");
                return wait_for_daemon(daemon, &ctx).await;
            }
            Err(e) => Err(e),
        },
        ServiceCommand::Uninstall => service::uninstall(&ctx).map(|m| println!("{m}")),
        ServiceCommand::Restart => match service::restart(&ctx) {
            Ok(()) => {
                println!("service restarted");
                return wait_for_daemon(daemon, &ctx).await;
            }
            Err(e) => Err(e),
        },
        ServiceCommand::Status => match service::status(&ctx) {
            Ok(s) => {
                print!("{}", service::status_text(&s));
                let candidate = service::find_lhd(None, &exe).ok();
                if let Some(r) = service::binary_report(&ctx, &s, candidate.as_deref()) {
                    print!("{}", service::binary_text(&r));
                }
                match fetch_health(daemon).await {
                    Ok(h) if s.installed => println!("daemon:  lhd {} at {daemon}", h.version),
                    Ok(h) => println!(
                        "note: a daemon not managed by the service (lhd {}) answers at {daemon}",
                        h.version
                    ),
                    Err(_) if s.installed => println!("daemon:  not reachable at {daemon}"),
                    Err(_) => {}
                }
                Ok(())
            }
            Err(e) => Err(e),
        },
        ServiceCommand::Logs { follow } => service::logs(&ctx.log_file(), follow),
    };
    match res {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("lh: {e:#}");
            ExitCode::from(1)
        }
    }
}

/// After install/restart: wait up to 15 s for the daemon to answer.
async fn wait_for_daemon(daemon: &str, ctx: &service::Ctx) -> ExitCode {
    let deadline = std::time::Instant::now() + Duration::from_secs(15);
    // A restarted daemon may still be the old process for a moment; wait for a new start.
    tokio::time::sleep(Duration::from_millis(500)).await;
    loop {
        if let Ok(h) = fetch_health(daemon).await {
            let state = service::status(ctx)
                .map(|s| service::state_text(s.state))
                .unwrap_or_default();
            println!("lhd {} is up at {daemon}, {state}", h.version);
            return ExitCode::SUCCESS;
        }
        if std::time::Instant::now() > deadline {
            eprintln!(
                "lh: the service did not answer at {daemon} within 15 s; see `lh service logs` and `lh service status`"
            );
            return ExitCode::from(1);
        }
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
}

pub(crate) fn http() -> reqwest::Client {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(2))
        .connect_timeout(Duration::from_secs(2))
        .build()
        .expect("http client")
}

pub(crate) async fn fetch_health(base: &str) -> anyhow::Result<lh_proto::Health> {
    let url = format!("{}/v1/health", base.trim_end_matches('/'));
    Ok(http()
        .get(url)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?)
}

async fn status(base: &str) -> ExitCode {
    match fetch_health(base).await {
        Ok(h) => {
            println!(
                "lhd {} running (api {}, {}), uptime {}s",
                h.version, h.api, h.os, h.uptime_s
            );
            ExitCode::SUCCESS
        }
        Err(_) => {
            println!(
                "lhd is not running at {base}. Start it with: lhd (or run it at login: lh service install)"
            );
            ExitCode::from(2)
        }
    }
}
