//! Tauri 2 desktop spike: show `lhd` health, external daemon or embedded in-process.
//!
//! LH_DESKTOP_MODE:
//!   auto (default) — use an external lhd on 127.0.0.1:38470; if none answers, embed one.
//!   external       — never embed; show "daemon not running" when it is absent.
//!   embedded       — always try to embed (fails visibly if the port is taken).
//! LH_CAPTURE_SHORTCUT: global shortcut for the quick-capture window (default Alt+Shift+Space).

use std::str::FromStr;
use std::sync::Mutex;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use lh_proto::{DEFAULT_LISTEN, Health};
use serde::Serialize;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

static T0: OnceLock<Instant> = OnceLock::new();

fn since_start_ms() -> u128 {
    T0.get().map(|t| t.elapsed().as_millis()).unwrap_or(0)
}

struct AppState {
    client: reqwest::Client,
    /// "external" | "embedded" | "none"
    mode: Mutex<String>,
    note: Mutex<Option<String>>,
}

#[derive(Serialize)]
struct Status {
    mode: String,
    ok: bool,
    health: Option<Health>,
    error: Option<String>,
    note: Option<String>,
    latency_ms: u128,
}

async fn fetch_health(client: &reqwest::Client) -> Result<Health, reqwest::Error> {
    client
        .get(format!("http://{DEFAULT_LISTEN}/v1/health"))
        .send()
        .await?
        .error_for_status()?
        .json::<Health>()
        .await
}

/// Proxy command: the webview never talks to the loopback API itself.
#[tauri::command]
async fn health(state: tauri::State<'_, AppState>) -> Result<Status, String> {
    let t = Instant::now();
    let res = fetch_health(&state.client).await;
    let mode = state.mode.lock().unwrap().clone();
    let note = state.note.lock().unwrap().clone();
    Ok(match res {
        Ok(h) => Status {
            mode,
            ok: true,
            health: Some(h),
            error: None,
            note,
            latency_ms: t.elapsed().as_millis(),
        },
        Err(e) => Status {
            mode,
            ok: false,
            health: None,
            error: Some(if e.is_connect() {
                format!("daemon not running on {DEFAULT_LISTEN}")
            } else {
                e.to_string()
            }),
            note,
            latency_ms: t.elapsed().as_millis(),
        },
    })
}

/// Try to embed the daemon now (used by the "start" button in external-less state).
#[tauri::command]
async fn embed_daemon(state: tauri::State<'_, AppState>) -> Result<String, String> {
    let m = try_embed().await;
    *state.mode.lock().unwrap() = m.0.to_string();
    *state.note.lock().unwrap() = m.1.clone();
    Ok(m.0.to_string())
}

#[tauri::command]
fn painted(label: String) {
    eprintln!("[spike] first paint ({label}): {} ms since main()", since_start_ms());
}

/// UI reports what it shows (lets the spike be checked from logs without screen access).
#[tauri::command]
fn ui_log(msg: String) {
    eprintln!("[ui] {msg}");
}

#[tauri::command]
fn capture(app: AppHandle, text: String) {
    eprintln!("[spike] captured: {text:?}");
    if let Some(w) = app.get_webview_window("capture") {
        let _ = w.hide();
    }
}

#[tauri::command]
fn hide_capture(app: AppHandle) {
    if let Some(w) = app.get_webview_window("capture") {
        let _ = w.hide();
    }
}

async fn try_embed() -> (&'static str, Option<String>) {
    let addr = lhd::parse_listen(DEFAULT_LISTEN).expect("default listen is loopback");
    match lhd::bind(addr).await {
        Ok(listener) => {
            tauri::async_runtime::spawn(async move {
                if let Err(e) = lhd::serve(listener, std::future::pending()).await {
                    eprintln!("[spike] embedded lhd stopped: {e:#}");
                }
            });
            ("embedded", None)
        }
        Err(e) => ("none", Some(format!("{e:#}"))),
    }
}

fn toggle_capture(app: &AppHandle) {
    let t = Instant::now();
    if let Some(w) = app.get_webview_window("capture") {
        if w.is_visible().unwrap_or(false) {
            let _ = w.hide();
        } else {
            let _ = w.show();
            let _ = w.set_focus();
        }
        eprintln!("[spike] capture toggled in {} µs", t.elapsed().as_micros());
        return;
    }
    let r = WebviewWindowBuilder::new(app, "capture", WebviewUrl::App("capture.html".into()))
        .title("Quick capture")
        .inner_size(520.0, 64.0)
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
            eprintln!("[spike] capture window created in {} ms", t.elapsed().as_millis());
        }
        Err(e) => eprintln!("[spike] capture window failed: {e}"),
    }
}

fn main() {
    T0.set(Instant::now()).ok();
    let mode_req = std::env::var("LH_DESKTOP_MODE").unwrap_or_else(|_| "auto".into());
    let shortcut_str =
        std::env::var("LH_CAPTURE_SHORTCUT").unwrap_or_else(|_| "Alt+Shift+Space".into());
    let shortcut = Shortcut::from_str(&shortcut_str).expect("valid LH_CAPTURE_SHORTCUT");

    tauri::Builder::default()
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(move |app, sc, ev| {
                    if sc == &shortcut && ev.state() == ShortcutState::Pressed {
                        eprintln!("[spike] shortcut pressed");
                        toggle_capture(app);
                    }
                })
                .build(),
        )
        .setup(move |app| {
            let client = reqwest::Client::builder()
                .timeout(Duration::from_millis(800))
                .build()?;
            let (mode, note) = tauri::async_runtime::block_on(async {
                if mode_req != "embedded" && fetch_health(&client).await.is_ok() {
                    return ("external", None);
                }
                if mode_req == "external" {
                    return ("none", None);
                }
                try_embed().await
            });
            eprintln!(
                "[spike] requested={mode_req} resolved={mode} note={note:?} setup at {} ms",
                since_start_ms()
            );
            app.manage(AppState {
                client,
                mode: Mutex::new(mode.into()),
                note: Mutex::new(note),
            });
            match app.global_shortcut().register(shortcut) {
                Ok(()) => eprintln!("[spike] global shortcut {shortcut_str} registered"),
                Err(e) => eprintln!("[spike] global shortcut {shortcut_str} FAILED: {e}"),
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            health,
            embed_daemon,
            painted,
            ui_log,
            capture,
            hide_capture
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
