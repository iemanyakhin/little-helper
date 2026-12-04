//! Little Helper desktop app (spec: desktop-app; add-desktop-shell design): a thin Tauri 2
//! client of `lhd`. The webview reaches the daemon only through the commands below; the token
//! stays in Rust ([`core`]).

pub mod core;
pub mod export_cmd;
mod extensions_cmd;
mod goals_cmd;
mod onboarding_cmd;
mod people_cmd;
mod plan_cmd;
mod productivity_cmd;
mod search_cmd;
mod speech_cmd;
mod undo_cmd;
mod voice_cmd;
mod workspaces_cmd;

use std::str::FromStr;
use std::sync::Mutex;

use lh_client::StreamItem;
use lh_proto::{
    AcceptRequest, ActivityList, CandidateRejected, ClarifyCard, ClarifyOutcome, Decision,
    FactErased, FactHit, GrantRevoked, InboxItem, McpAccess, MemoryCandidate, MemoryFact,
    ModelList, ModuleList, NowAnswer, PermissionsView, Reindexed, Rejected, SettingsView, TaskItem,
    Thread, ThreadEvent, UsageReport,
};
use serde::Serialize;
use tauri::ipc::Channel;
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder, WindowEvent};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

use crate::core::{
    CmdError, Core, DaemonStatus, FactDetail, FactUpdate, Result, Sent, TodayCalendar,
};

/// Label of the quick ask window.
pub const QUICK: &str = "quick";
/// Label of the main window.
pub const MAIN: &str = "main";
/// Event to the main window: open this thread id.
pub const OPEN_THREAD: &str = "open-thread";
/// Event to the main window: show the default model choice.
pub const CHOOSE_MODEL: &str = "choose-model";

/// The registered quick ask shortcut and why registration failed, if it did.
#[derive(Debug, Clone, Default, Serialize)]
pub struct ShortcutStatus {
    pub shortcut: String,
    pub registered: bool,
    pub error: Option<String>,
}

struct Shortcuts(Mutex<ShortcutStatus>);

#[tauri::command]
async fn health(core: State<'_, Core>) -> Result<DaemonStatus> {
    Ok(core.health().await)
}

#[tauri::command]
async fn install_service(core: State<'_, Core>) -> Result<DaemonStatus> {
    core.install_service().await
}

#[tauri::command]
async fn list_threads(core: State<'_, Core>) -> Result<Vec<Thread>> {
    core.list_threads().await
}

#[tauri::command]
async fn get_events(
    core: State<'_, Core>,
    thread_id: String,
    after: u64,
) -> Result<Vec<ThreadEvent>> {
    core.get_events(&thread_id, after).await
}

#[tauri::command]
async fn send_message(
    core: State<'_, Core>,
    thread_id: Option<String>,
    text: String,
    model: Option<String>,
    tool_hint: Option<String>,
    context_refs: Option<Vec<lh_proto::ContextRef>>,
) -> Result<Sent> {
    core.send_message_with(
        thread_id,
        &text,
        model,
        tool_hint,
        context_refs.unwrap_or_default(),
    )
    .await
}

#[tauri::command]
async fn create_thread(core: State<'_, Core>, text: String) -> Result<Thread> {
    core.create_thread(&text).await
}

#[tauri::command]
async fn stop(core: State<'_, Core>, thread_id: String) -> Result<bool> {
    core.stop(&thread_id).await
}

#[tauri::command]
async fn resolve_approval(
    core: State<'_, Core>,
    thread_id: String,
    call_id: String,
    decision: Decision,
) -> Result<Decision> {
    core.resolve_approval(&thread_id, &call_id, decision).await
}

#[tauri::command]
async fn list_models(core: State<'_, Core>) -> Result<ModelList> {
    core.list_models().await
}

#[tauri::command]
async fn get_settings(core: State<'_, Core>) -> Result<SettingsView> {
    core.get_settings().await
}

#[tauri::command]
async fn set_default_model(core: State<'_, Core>, model: String) -> Result<SettingsView> {
    core.set_default_model(&model).await
}

#[tauri::command]
async fn list_modules(core: State<'_, Core>) -> Result<ModuleList> {
    core.list_modules().await
}

#[tauri::command]
async fn set_module(
    core: State<'_, Core>,
    id: String,
    part: Option<String>,
    enabled: bool,
) -> Result<SettingsView> {
    core.set_module(&id, part, enabled).await
}

/// Stream a thread to the calling window through `on_event` (replaces that window's
/// previous follow).
#[tauri::command]
async fn follow(
    window: tauri::Window,
    core: State<'_, Core>,
    thread_id: String,
    after: u64,
    on_event: Channel<StreamItem>,
) -> Result<()> {
    core.follow(window.label(), &thread_id, after, move |item| {
        on_event.send(item).is_ok()
    })
    .await
}

#[tauri::command]
async fn memory_list(core: State<'_, Core>) -> Result<Vec<MemoryFact>> {
    core.memory_list().await
}

#[tauri::command]
async fn memory_get(core: State<'_, Core>, id: String) -> Result<FactDetail> {
    core.memory_get(&id).await
}

#[tauri::command]
async fn memory_update(
    core: State<'_, Core>,
    id: String,
    update: FactUpdate,
) -> Result<MemoryFact> {
    core.memory_update(&id, update).await
}

#[tauri::command]
async fn memory_forget(core: State<'_, Core>, id: String) -> Result<MemoryFact> {
    core.memory_forget(&id).await
}

#[tauri::command]
async fn memory_erase(core: State<'_, Core>, id: String) -> Result<FactErased> {
    core.memory_erase(&id).await
}

#[tauri::command]
async fn memory_candidates(core: State<'_, Core>) -> Result<Vec<MemoryCandidate>> {
    core.memory_candidates().await
}

#[tauri::command]
async fn memory_accept(
    core: State<'_, Core>,
    id: String,
    text: Option<String>,
) -> Result<MemoryFact> {
    core.memory_accept(&id, text).await
}

#[tauri::command]
async fn memory_reject(core: State<'_, Core>, id: String) -> Result<CandidateRejected> {
    core.memory_reject(&id).await
}

#[tauri::command]
async fn set_ui_mode(core: State<'_, Core>, mode: String) -> Result<SettingsView> {
    core.set_ui_mode(&mode).await
}

#[tauri::command]
async fn usage(core: State<'_, Core>, days: u32) -> Result<UsageReport> {
    core.usage(days).await
}

#[tauri::command]
async fn activity(core: State<'_, Core>, limit: usize) -> Result<ActivityList> {
    core.activity(limit).await
}

#[tauri::command]
async fn permissions(core: State<'_, Core>) -> Result<PermissionsView> {
    core.permissions().await
}

#[tauri::command]
async fn revoke_grant(
    core: State<'_, Core>,
    thread_id: String,
    tool: String,
) -> Result<GrantRevoked> {
    core.revoke_grant(&thread_id, &tool).await
}

#[tauri::command]
async fn mcp_log(core: State<'_, Core>, limit: usize) -> Result<Vec<McpAccess>> {
    core.mcp_log(limit).await
}

#[tauri::command]
async fn memory_search(
    core: State<'_, Core>,
    q: String,
    limit: usize,
    history: bool,
) -> Result<Vec<FactHit>> {
    core.memory_search(&q, limit, history).await
}

#[tauri::command]
async fn memory_reindex(core: State<'_, Core>) -> Result<Reindexed> {
    core.memory_reindex().await
}

#[tauri::command]
async fn inbox_list(core: State<'_, Core>, status: String) -> Result<Vec<InboxItem>> {
    core.inbox_list(&status).await
}

#[tauri::command]
async fn inbox_suggestions(core: State<'_, Core>) -> Result<Vec<ClarifyCard>> {
    core.inbox_suggestions().await
}

#[tauri::command]
async fn inbox_clarify(core: State<'_, Core>, id: String) -> Result<ClarifyCard> {
    core.inbox_clarify(&id).await
}

#[tauri::command]
async fn inbox_accept(
    core: State<'_, Core>,
    id: String,
    request: Option<AcceptRequest>,
) -> Result<ClarifyOutcome> {
    core.inbox_accept(&id, &request.unwrap_or_default()).await
}

#[tauri::command]
async fn inbox_reject(core: State<'_, Core>, id: String, part: Option<usize>) -> Result<Rejected> {
    core.inbox_reject(&id, part).await
}

#[tauri::command]
async fn tasks_list(core: State<'_, Core>, status: String) -> Result<Vec<TaskItem>> {
    core.tasks_list(&status).await
}

#[tauri::command]
async fn tasks_now(
    core: State<'_, Core>,
    limit: Option<usize>,
    contexts: Option<Vec<String>>,
) -> Result<NowAnswer> {
    core.tasks_now(limit, contexts).await
}

#[tauri::command]
async fn composer_commands(core: State<'_, Core>) -> Result<lh_proto::ComposerCommands> {
    core.composer_commands().await
}

#[tauri::command]
async fn composer_context(
    core: State<'_, Core>,
    q: String,
    model: Option<String>,
    thread_id: Option<String>,
) -> Result<lh_proto::ContextSearch> {
    core.composer_context(&q, model, thread_id).await
}

#[tauri::command]
async fn set_thread_project(
    core: State<'_, Core>,
    thread_id: String,
    project_id: Option<String>,
) -> Result<Thread> {
    core.set_thread_project(&thread_id, project_id).await
}

#[tauri::command]
async fn set_thread_model(
    core: State<'_, Core>,
    thread_id: String,
    model: Option<String>,
) -> Result<Thread> {
    core.set_thread_model(&thread_id, model).await
}

#[tauri::command]
async fn projects_list(core: State<'_, Core>) -> Result<Vec<lh_proto::Project>> {
    core.projects_list().await
}

#[tauri::command]
async fn inbox_capture(core: State<'_, Core>, text: String) -> Result<InboxItem> {
    core.inbox_capture(&text).await
}

#[tauri::command]
async fn memory_propose(
    core: State<'_, Core>,
    thread_id: String,
    text: String,
) -> Result<MemoryCandidate> {
    core.memory_propose(&thread_id, &text).await
}

#[tauri::command]
async fn task_complete(core: State<'_, Core>, id: String) -> Result<lh_proto::Completed> {
    core.task_complete(&id).await
}

#[tauri::command]
async fn calendar_today(core: State<'_, Core>) -> Result<TodayCalendar> {
    core.calendar_today().await
}

/// «Обновить» in Today's calendar: the daemon re-reads every account (`POST /v1/calendar/sync`).
#[tauri::command]
async fn calendar_sync(core: State<'_, Core>) -> Result<TodayCalendar> {
    core.calendar_sync().await
}

#[tauri::command]
async fn brief_today(core: State<'_, Core>) -> Result<Option<lh_proto::brief::Brief>> {
    core.brief_today().await
}

#[tauri::command]
async fn unfollow(window: tauri::Window, core: State<'_, Core>) -> Result<()> {
    core.unfollow(window.label());
    Ok(())
}

#[tauri::command]
fn get_shortcut(s: State<'_, Shortcuts>) -> ShortcutStatus {
    s.0.lock().expect("shortcuts").clone()
}

/// Change the quick ask shortcut; it is saved only when it could be registered.
#[tauri::command]
fn set_shortcut(app: AppHandle, core: State<'_, Core>, shortcut: String) -> Result<ShortcutStatus> {
    let new = Shortcut::from_str(shortcut.trim()).map_err(|e| {
        CmdError::new(
            "invalid_request",
            format!("invalid shortcut `{shortcut}`: {e}"),
        )
    })?;
    let gs = app.global_shortcut();
    let state = app.state::<Shortcuts>();
    let mut cur = state.0.lock().expect("shortcuts");
    if cur.registered
        && let Ok(old) = Shortcut::from_str(&cur.shortcut)
    {
        let _ = gs.unregister(old);
    }
    match gs.register(new) {
        Ok(()) => {
            *cur = ShortcutStatus {
                shortcut: shortcut.trim().to_string(),
                registered: true,
                error: None,
            };
            let mut ds = core.desktop_settings();
            ds.quick_shortcut = Some(cur.shortcut.clone());
            core.save_desktop_settings(&ds)?;
        }
        Err(e) => {
            // keep the old one working if possible
            if let Ok(old) = Shortcut::from_str(&cur.shortcut) {
                cur.registered = gs.register(old).is_ok();
            }
            cur.error = Some(format!("cannot register {}: {e}", shortcut.trim()));
        }
    }
    Ok(cur.clone())
}

#[tauri::command]
fn hide_quick(app: AppHandle) {
    if let Some(w) = app.get_webview_window(QUICK) {
        let _ = w.hide();
    }
}

/// Show the main window with `thread_id` open (from the quick ask window).
#[tauri::command]
fn open_in_main(app: AppHandle, thread_id: String) {
    hide_quick(app.clone());
    show_main(&app);
    let _ = app.emit_to(MAIN, OPEN_THREAD, thread_id);
}

/// Show the main window with the default model choice (from the quick ask window).
#[tauri::command]
fn choose_model(app: AppHandle) {
    hide_quick(app.clone());
    show_main(&app);
    let _ = app.emit_to(MAIN, CHOOSE_MODEL, ());
}

fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(MAIN) {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

fn toggle_quick(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(QUICK) {
        if w.is_visible().unwrap_or(false) {
            let _ = w.hide();
        } else {
            let _ = w.center();
            let _ = w.show();
            let _ = w.set_focus();
        }
        return;
    }
    let r = WebviewWindowBuilder::new(app, QUICK, WebviewUrl::App("quick.html".into()))
        .title("Little Helper")
        .inner_size(560.0, 360.0)
        .resizable(false)
        .decorations(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .center()
        .focused(true)
        .build();
    match r {
        Ok(w) => {
            let _ = w.set_focus();
        }
        Err(e) => eprintln!("lh-desktop: cannot open the quick ask window: {e}"),
    }
}

fn register_shortcut(app: &AppHandle, shortcut: &str) -> ShortcutStatus {
    let status = |registered, error| ShortcutStatus {
        shortcut: shortcut.to_string(),
        registered,
        error,
    };
    match Shortcut::from_str(shortcut) {
        Err(e) => status(false, Some(format!("invalid shortcut `{shortcut}`: {e}"))),
        Ok(sc) => match app.global_shortcut().register(sc) {
            Ok(()) => status(true, None),
            Err(e) => status(false, Some(format!("cannot register {shortcut}: {e}"))),
        },
    }
}

/// Run the app (blocks until it quits).
pub fn run() {
    tauri::Builder::default()
        // first: a second launch focuses the running app and exits before registering anything
        .plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            show_main(app);
        }))
        .plugin(
            tauri_plugin_window_state::Builder::default()
                .with_denylist(&[QUICK])
                .build(),
        )
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _sc, ev| {
                    if ev.state() == ShortcutState::Pressed {
                        toggle_quick(app);
                    }
                })
                .build(),
        )
        .plugin(tauri_plugin_notification::init())
        // the webview asks for the microphone only after the app's own explanation screen
        // (change add-voice-input), so WebKit's own «allow this page?» is skipped and only the
        // macOS prompt follows. The camera is never used; the rest keeps the default.
        .on_permission_request(|_, kind| {
            use tauri::webview::{PermissionKind as K, PermissionResponse as R};
            match kind {
                K::Microphone => R::Allow,
                K::Camera => R::Deny,
                _ => R::Default,
            }
        })
        .manage(Core::system())
        .manage(Shortcuts(Mutex::new(ShortcutStatus::default())))
        .setup(|app| {
            let shortcut = app.state::<Core>().shortcut();
            let status = register_shortcut(app.handle(), &shortcut);
            if let Some(e) = &status.error {
                eprintln!("lh-desktop: {e}");
            }
            *app.state::<Shortcuts>().0.lock().expect("shortcuts") = status;
            productivity_cmd::spawn_watchers(app.handle());
            Ok(())
        })
        .on_window_event(|window, event| {
            // closing the main window hides it: the app keeps the quick ask shortcut alive
            if window.label() == MAIN
                && let WindowEvent::CloseRequested { api, .. } = event
            {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .invoke_handler(tauri::generate_handler![
            health,
            install_service,
            list_threads,
            get_events,
            send_message,
            stop,
            resolve_approval,
            list_models,
            get_settings,
            set_default_model,
            follow,
            unfollow,
            get_shortcut,
            set_shortcut,
            hide_quick,
            open_in_main,
            choose_model,
            create_thread,
            memory_list,
            memory_get,
            memory_update,
            memory_forget,
            memory_erase,
            memory_candidates,
            memory_accept,
            memory_reject,
            list_modules,
            set_module,
            set_ui_mode,
            usage,
            activity,
            permissions,
            revoke_grant,
            mcp_log,
            memory_search,
            memory_reindex,
            inbox_list,
            inbox_suggestions,
            inbox_clarify,
            inbox_accept,
            inbox_reject,
            tasks_list,
            goals_cmd::goals_list,
            goals_cmd::goal_get,
            goals_cmd::goal_create,
            goals_cmd::goal_checkin,
            goals_cmd::goal_analyze,
            goals_cmd::goal_accept,
            goals_cmd::goal_reject,
            goals_cmd::goal_reflect,
            tasks_now,
            task_complete,
            calendar_today,
            calendar_sync,
            brief_today,
            composer_commands,
            composer_context,
            set_thread_project,
            set_thread_model,
            projects_list,
            inbox_capture,
            memory_propose,
            productivity_cmd::review_current,
            productivity_cmd::review_start,
            productivity_cmd::review_get,
            productivity_cmd::reviews_list,
            productivity_cmd::review_accept,
            productivity_cmd::review_skip,
            productivity_cmd::review_step_done,
            productivity_cmd::review_complete,
            productivity_cmd::reminders_list,
            productivity_cmd::reminder_add,
            productivity_cmd::reminder_cancel,
            productivity_cmd::goal_nudges,
            productivity_cmd::set_goal_nudges,
            productivity_cmd::set_setting,
            productivity_cmd::telegram_status,
            productivity_cmd::telegram_pair,
            productivity_cmd::backup_status,
            productivity_cmd::backup_now,
            workspaces_cmd::workspaces_list,
            workspaces_cmd::workspace_get,
            workspaces_cmd::workspace_create,
            workspaces_cmd::workspace_adopt,
            workspaces_cmd::workspace_rename,
            workspaces_cmd::workspace_remove,
            workspaces_cmd::workspace_post_create,
            workspaces_cmd::workspace_link_outcome,
            workspaces_cmd::workspace_unlink_outcome,
            workspaces_cmd::templates_list,
            workspaces_cmd::template_get,
            workspaces_cmd::set_thread_workspace,
            workspaces_cmd::threads_query,
            workspaces_cmd::thread_update,
            workspaces_cmd::thread_delete,
            workspaces_cmd::thread_restore,
            workspaces_cmd::workspace_open,
            onboarding_cmd::update_service,
            onboarding_cmd::service_info,
            onboarding_cmd::chatgpt_status,
            onboarding_cmd::chatgpt_login,
            onboarding_cmd::secrets_presence,
            onboarding_cmd::secret_set,
            onboarding_cmd::secret_delete,
            onboarding_cmd::telegram_link,
            onboarding_cmd::telegram_unpair,
            onboarding_cmd::calendar_connect_eventkit,
            search_cmd::search_query,
            search_cmd::search_all,
            search_cmd::index_status,
            search_cmd::index_add_root,
            search_cmd::index_remove_root,
            search_cmd::index_rebuild,
            search_cmd::search_open,
            export_cmd::save_export,
            extensions_cmd::skills_list,
            extensions_cmd::skills_import,
            extensions_cmd::skill_remove,
            extensions_cmd::mcp_servers,
            extensions_cmd::mcp_server_add,
            extensions_cmd::mcp_server_remove,
            extensions_cmd::mcp_server_tools,
            extensions_cmd::routing_view,
            extensions_cmd::routing_save,
            people_cmd::people_list,
            speech_cmd::speech_status,
            speech_cmd::speech_speak,
            speech_cmd::speech_control,
            speech_cmd::speech_voices,
            speech_cmd::speech_voice_download,
            plan_cmd::plan_get,
            plan_cmd::plan_task_change,
            plan_cmd::plan_link,
            plan_cmd::plan_milestone_add,
            plan_cmd::plan_milestone_change,
            plan_cmd::plan_milestone_delete,
            plan_cmd::plan_kr_date,
            plan_cmd::flows_get,
            plan_cmd::flows_observe,
            plan_cmd::flow_rules,
            plan_cmd::flow_rule_add,
            plan_cmd::flow_rule_delete,
            undo_cmd::undo_action,
            undo_cmd::undo_list,
            undo_cmd::project_grants,
            undo_cmd::revoke_project_grant,
            undo_cmd::person_prepare,
            undo_cmd::inbox_delete,
            voice_cmd::stt_transcribe,
            voice_cmd::stt_model_status,
            voice_cmd::stt_model_download,
            people_cmd::person_create,
            people_cmd::person_get,
            people_cmd::person_update,
            people_cmd::person_aliases,
            people_cmd::person_merge,
            people_cmd::person_split,
            people_cmd::person_delete,
            people_cmd::people_meetings,
            people_cmd::person_restore,
            people_cmd::person_note,
            people_cmd::interaction_add,
            people_cmd::interaction_delete,
            people_cmd::people_capture,
            people_cmd::people_proposals,
            people_cmd::people_proposal_accept,
            people_cmd::people_proposal_reject,
        ])
        .build(tauri::generate_context!())
        .expect("error while building the app")
        .run(|app, event| {
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { .. } = event {
                show_main(app);
            }
            let _ = (app, event);
        });
}
