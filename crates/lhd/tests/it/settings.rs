//! settings and module-registry scenarios over HTTP: typed document, merge-patch PATCH,
//! change events, `GET /v1/modules`, module tool gating, and settings changed by a phrase.

use crate::common;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use futures::StreamExt;
use futures::future::BoxFuture;
use lh_proto::{EventKind, ModuleList, Risk, SettingsChanged, SettingsSource, SettingsView};
use lhd::tools::{Tool, ToolCtx};
use serde_json::{Value, json};

use common::{Harness, is_end};

const M: &str = "fake/m";

/// A module tool that counts its runs.
struct Counted {
    name: &'static str,
    runs: Arc<AtomicUsize>,
}

impl Tool for Counted {
    fn name(&self) -> &str {
        self.name
    }
    fn description(&self) -> &str {
        "module test tool"
    }
    fn parameters(&self) -> Value {
        json!({"type": "object", "properties": {}, "additionalProperties": false})
    }
    fn risk(&self) -> Risk {
        Risk::Read
    }
    fn call<'a>(&'a self, _: Value, _: &'a ToolCtx) -> BoxFuture<'a, Result<String, String>> {
        self.runs.fetch_add(1, Ordering::SeqCst);
        Box::pin(async { Ok("ran".into()) })
    }
}

/// Runs of `task_probe` (module `productivity`) and `goal_add` (its part `goals`).
#[derive(Clone, Default)]
struct Runs {
    task: Arc<AtomicUsize>,
    goal: Arc<AtomicUsize>,
}

async fn start_with_module_tools() -> (Harness, Runs) {
    let runs = Runs::default();
    let r = runs.clone();
    let h = common::start_with(tempfile::tempdir().unwrap(), move |t| {
        common::test_tools(t)
            .with_in(
                "productivity",
                None,
                Arc::new(Counted {
                    name: "task_probe",
                    runs: r.task.clone(),
                }),
            )
            .with_in(
                "productivity",
                Some("goals"),
                Arc::new(Counted {
                    name: "goal_add",
                    runs: r.goal.clone(),
                }),
            )
    })
    .await;
    (h, runs)
}

async fn patch(h: &Harness, body: Value) -> reqwest::Response {
    h.http
        .patch(h.url("/v1/settings"))
        .bearer_auth(&h.token)
        .json(&body)
        .send()
        .await
        .unwrap()
}

async fn view(h: &Harness) -> SettingsView {
    h.get("/v1/settings")
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap()
}

async fn modules(h: &Harness) -> ModuleList {
    h.get("/v1/modules")
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap()
}

fn settings_file(h: &Harness) -> Option<String> {
    std::fs::read_to_string(h.config().join("settings.yaml")).ok()
}

async fn expect_invalid(h: &Harness, body: Value, key: &str) {
    let before = settings_file(h);
    let r = patch(h, body.clone()).await;
    assert_eq!(r.status(), 400, "{body}");
    let e: lh_proto::ApiError = r.json().await.unwrap();
    assert_eq!(e.error.code, "invalid_request");
    assert!(e.error.message.contains(key), "{body}: {}", e.error.message);
    assert_eq!(settings_file(h), before, "file changed by {body}");
}

fn names(c: &common::Call) -> Vec<String> {
    c.req.tools.iter().map(|t| t.name.clone()).collect()
}

/// One SSE connection to `/v1/settings/events`.
struct Events(
    futures::stream::BoxStream<'static, reqwest::Result<Vec<u8>>>,
    String,
);

impl Events {
    async fn open(h: &Harness) -> Events {
        let r = h.get("/v1/settings/events").send().await.unwrap();
        assert_eq!(r.status(), 200);
        let s = r.bytes_stream().map(|b| b.map(|b| b.to_vec())).boxed();
        Events(s, String::new())
    }

    /// The next `settings_changed` event (fails after 10 s).
    async fn next(&mut self) -> SettingsChanged {
        tokio::time::timeout(Duration::from_secs(10), async {
            loop {
                if let Some(end) = self.1.find("\n\n") {
                    let block: String = self.1.drain(..end + 2).collect();
                    if block.contains("event: settings_changed") {
                        let data = block
                            .lines()
                            .find_map(|l| l.strip_prefix("data: "))
                            .expect("data line");
                        return serde_json::from_str(data).unwrap();
                    }
                    continue;
                }
                let chunk = self.0.next().await.expect("stream ended").unwrap();
                self.1.push_str(&String::from_utf8_lossy(&chunk));
            }
        })
        .await
        .expect("no settings_changed event within 10 s")
    }
}

/// settings "Defaults filled in".
#[tokio::test]
async fn defaults_filled_in() {
    let h = common::start().await;
    let v = view(&h).await;
    assert_eq!(v.default_model, None);
    assert_eq!(v.values["modules"]["productivity"]["enabled"], json!(false));
    assert_eq!(v.values["nudges"]["tone"], json!("neutral"));
    assert_eq!(v.values["agent"]["max_steps"], json!(25));
}

/// settings "Enable a module over the API".
#[tokio::test]
async fn enable_a_module_over_the_api() {
    let h = common::start().await;
    let r = patch(&h, json!({"modules": {"productivity": {"enabled": true}}})).await;
    assert_eq!(r.status(), 200);
    let v: SettingsView = r.json().await.unwrap();
    assert_eq!(v.values["modules"]["productivity"]["enabled"], json!(true));
    assert!(v.restart_required.is_empty());
    let text = settings_file(&h).unwrap();
    assert!(
        text.contains("modules:\n  productivity:\n    enabled: true\n"),
        "{text}"
    );
}

/// Optional keys without a default (`brief_time`, `brief_model`, `clarify_model`) are part of the
/// schema: they can be set and reset over the API (live check 2026-12-02 found them rejected).
#[tokio::test]
async fn optional_module_keys_settable() {
    let h = common::start().await;
    let r = patch(
        &h,
        json!({"modules": {"productivity": {"brief_time": "08:30", "brief_model": "ollama/x", "clarify_model": "ollama/x"}}}),
    )
    .await;
    assert_eq!(r.status(), 200, "{}", r.text().await.unwrap());
    let v = view(&h).await;
    assert_eq!(
        v.values["modules"]["productivity"]["brief_time"],
        json!("08:30")
    );
    let r = patch(
        &h,
        json!({"modules": {"productivity": {"brief_time": null}}}),
    )
    .await;
    assert_eq!(r.status(), 200);
    let v = view(&h).await;
    assert_eq!(
        v.values["modules"]["productivity"]["brief_time"],
        Value::Null
    );
}

/// settings "Unknown key rejected".
#[tokio::test]
async fn unknown_key_rejected() {
    let h = common::start().await;
    std::fs::create_dir_all(h.config()).unwrap();
    std::fs::write(h.config().join("settings.yaml"), "# mine\n").unwrap();
    expect_invalid(
        &h,
        json!({"modules": {"productivity": {"enabeld": true}}}),
        "modules.productivity.enabeld",
    )
    .await;
}

/// settings "Invalid value rejected".
#[tokio::test]
async fn invalid_value_rejected() {
    let h = common::start().await;
    expect_invalid(&h, json!({"nudges": {"tone": "angry"}}), "nudges.tone").await;
    expect_invalid(&h, json!({"agent": {"max_steps": 0}}), "agent.max_steps").await;
    expect_invalid(&h, json!({"default_model": "nope/x"}), "default_model").await;
}

/// settings "Invalid quiet hours rejected".
#[tokio::test]
async fn invalid_quiet_hours_rejected() {
    let h = common::start().await;
    expect_invalid(
        &h,
        json!({"nudges": {"quiet_hours": {"from": "25:00"}}}),
        "nudges.quiet_hours.from",
    )
    .await;
}

/// settings "Reset to default".
#[tokio::test]
async fn reset_to_default() {
    let h = common::start().await;
    assert_eq!(
        patch(&h, json!({"nudges": {"daily_limit": 5}}))
            .await
            .status(),
        200
    );
    assert!(settings_file(&h).unwrap().contains("daily_limit: 5"));
    let r = patch(&h, json!({"nudges": {"daily_limit": null}})).await;
    assert_eq!(r.status(), 200);
    let v: SettingsView = r.json().await.unwrap();
    assert_eq!(v.values["nudges"]["daily_limit"], json!(3));
    assert!(!settings_file(&h).unwrap().contains("daily_limit"));
}

/// settings "Comments kept" (over the API).
#[tokio::test]
async fn comments_kept() {
    let h = common::start().await;
    std::fs::create_dir_all(h.config()).unwrap();
    let before = "# my settings\nagent:\n  max_steps: 3\n";
    std::fs::write(h.config().join("settings.yaml"), before).unwrap();
    assert_eq!(
        patch(&h, json!({"modules": {"productivity": {"enabled": true}}}))
            .await
            .status(),
        200
    );
    let text = settings_file(&h).unwrap();
    assert!(text.starts_with(before), "{text}");
}

/// settings "Event after a change over the API".
#[tokio::test]
async fn event_after_a_change_over_the_api() {
    let h = common::start().await;
    let mut ev = Events::open(&h).await;
    assert_eq!(
        patch(&h, json!({"nudges": {"tone": "coach"}}))
            .await
            .status(),
        200
    );
    let e = ev.next().await;
    assert_eq!(e.keys, ["nudges.tone"]);
    assert_eq!(e.source, SettingsSource::Api);
}

/// settings "Event after a file edit".
#[tokio::test]
async fn event_after_a_file_edit() {
    let h = common::start().await;
    let mut ev = Events::open(&h).await;
    std::fs::create_dir_all(h.config()).unwrap();
    std::fs::write(
        h.config().join("settings.yaml"),
        "modules:\n  productivity:\n    enabled: true\n",
    )
    .unwrap();
    let e = ev.next().await;
    assert_eq!(e.keys, ["modules.productivity.enabled"]);
    assert_eq!(e.source, SettingsSource::File);
}

/// settings "Restart-required key reported".
#[tokio::test]
async fn restart_required_key_reported() {
    let h = common::start().await;
    let r = patch(&h, json!({"memory": {"engine": "sqlite"}})).await;
    assert_eq!(r.status(), 200);
    let v: SettingsView = r.json().await.unwrap();
    assert_eq!(v.restart_required, ["memory.engine"]);
}

/// module-registry "Modules listed".
#[tokio::test]
async fn modules_listed() {
    let (h, _) = start_with_module_tools().await;
    let list = modules(&h).await;
    let p = list
        .modules
        .iter()
        .find(|m| m.id == "productivity")
        .unwrap();
    let ids = |v: &[lh_proto::ModuleItem]| v.iter().map(|i| i.id.clone()).collect::<Vec<_>>();
    assert_eq!(
        p.parts.iter().map(|x| x.id.as_str()).collect::<Vec<_>>(),
        ["goals", "weekly_review"]
    );
    assert_eq!(ids(&p.screens), ["today", "inbox", "actions", "goals"]);
    assert_eq!(
        ids(&p.jobs),
        ["morning_brief", "weekly_review", "goal_nudges"]
    );
    assert_eq!(
        ids(&p.tools),
        [
            "calendar_events",
            "diagram_data",
            "goal_add",
            "goal_analyze",
            "goal_checkin",
            "goal_reflect",
            "goals_list",
            "inbox_add",
            "inbox_clarify",
            "inbox_list",
            "inbox_process",
            "plan_link_propose",
            "task_add",
            "task_probe",
            "task_update",
            "tasks_list",
            "tasks_now"
        ]
    );
}

/// module-registry "Fresh install".
#[tokio::test]
async fn fresh_install() {
    let h = common::start().await;
    let list = modules(&h).await;
    let p = &list.modules[0];
    assert_eq!(p.id, "productivity");
    assert!(!p.enabled);
    assert!(p.screens.iter().all(|s| !s.active));
    assert!(p.jobs.iter().all(|j| !j.active));
}

/// module-registry "Tools hidden when off" and "Enabled on the fly".
#[tokio::test]
async fn tools_hidden_when_off_then_enabled_on_the_fly() {
    let (h, _) = start_with_module_tools().await;
    let t = h.create().await;
    h.say(&t.id, "hi", Some(M)).await;
    let c = h.calls.next().await;
    let n = names(&c);
    assert!(!n.contains(&"task_probe".to_string()), "{n:?}");
    assert!(!n.contains(&"goal_add".to_string()), "{n:?}");
    assert!(n.contains(&"settings_change".to_string()), "{n:?}");
    c.answer(&["ok"]);
    h.wait_until(&t.id, is_end).await;
    // turn it on while the daemon runs: the next model call has the tools
    assert_eq!(
        patch(&h, json!({"modules": {"productivity": {"enabled": true}}}))
            .await
            .status(),
        200
    );
    h.say(&t.id, "again", Some(M)).await;
    let c = h.calls.next().await;
    let n = names(&c);
    assert!(n.contains(&"task_probe".to_string()), "{n:?}");
    assert!(n.contains(&"goal_add".to_string()), "{n:?}");
    c.answer(&["ok"]);
    h.wait_until(&t.id, is_end).await;
}

/// module-registry "Off module named in the prompt": while the module is off the system prompt
/// says so and how to enable it, without adding tools; once it is on the line is gone.
#[tokio::test]
async fn off_module_named_in_the_prompt() {
    let (h, _) = start_with_module_tools().await;
    let t = h.create().await;
    h.say(&t.id, "разбери входящие", Some(M)).await;
    let c = h.calls.next().await;
    let system = c.req.system.clone().unwrap_or_default();
    assert!(
        system.contains("Module «Продуктивность и цели» is off"),
        "{system}"
    );
    assert!(
        system.contains("«включи модуль продуктивности»"),
        "{system}"
    );
    assert!(system.contains("Settings → Modules"), "{system}");
    assert!(!names(&c).contains(&"task_probe".to_string()));
    c.answer(&["ok"]);
    h.wait_until(&t.id, is_end).await;
    assert_eq!(
        patch(&h, json!({"modules": {"productivity": {"enabled": true}}}))
            .await
            .status(),
        200
    );
    h.say(&t.id, "разбери входящие", Some(M)).await;
    let c = h.calls.next().await;
    let system = c.req.system.clone().unwrap_or_default();
    assert!(!system.contains("is off"), "{system}");
    assert!(!system.contains("включи модуль"), "{system}");
    c.answer(&["ok"]);
    h.wait_until(&t.id, is_end).await;
}

/// module-registry "Call to an inactive tool fails".
#[tokio::test]
async fn call_to_an_inactive_tool_fails() {
    let (h, runs) = start_with_module_tools().await;
    let t = h.create().await;
    h.say(&t.id, "add a task", Some(M)).await;
    h.calls
        .next()
        .await
        .call_tools(&[("c1", "task_probe", json!({}))]);
    let c = h.calls.next().await;
    let (text, is_error) = c.result("c1");
    assert!(is_error);
    assert!(
        text.contains("module `productivity`") && text.contains("turned off"),
        "{text}"
    );
    assert_eq!(runs.task.load(Ordering::SeqCst), 0, "must not run");
    c.answer(&["the module is off"]);
    h.wait_until(&t.id, is_end).await;
}

/// module-registry "Goals off".
#[tokio::test]
async fn goals_off() {
    let (h, runs) = start_with_module_tools().await;
    assert_eq!(
        patch(
            &h,
            json!({"modules": {"productivity": {"enabled": true, "goals": false}}})
        )
        .await
        .status(),
        200
    );
    let list = modules(&h).await;
    let p = &list.modules[0];
    assert!(p.enabled);
    let active =
        |v: &[lh_proto::ModuleItem], id: &str| v.iter().find(|i| i.id == id).unwrap().active;
    assert!(!active(&p.screens, "goals"));
    assert!(active(&p.screens, "today") && active(&p.screens, "inbox"));
    assert!(!active(&p.jobs, "goal_nudges"));
    assert!(active(&p.jobs, "weekly_review") && active(&p.jobs, "morning_brief"));
    assert!(!active(&p.tools, "goal_add") && active(&p.tools, "task_probe"));
    // and the model sees only the part that is on
    let t = h.create().await;
    h.say(&t.id, "goal", Some(M)).await;
    let c = h.calls.next().await;
    let n = names(&c);
    assert!(
        n.contains(&"task_probe".to_string()) && !n.contains(&"goal_add".to_string()),
        "{n:?}"
    );
    c.call_tools(&[
        ("g1", "goal_add", json!({})),
        ("t1", "task_probe", json!({})),
    ]);
    let c = h.calls.next().await;
    assert!(c.result("g1").1);
    assert!(
        c.result("g1").0.contains("part `goals`"),
        "{:?}",
        c.result("g1")
    );
    assert!(!c.result("t1").1);
    assert_eq!(runs.goal.load(Ordering::SeqCst), 0);
    assert_eq!(runs.task.load(Ordering::SeqCst), 1);
    c.answer(&["ok"]);
    h.wait_until(&t.id, is_end).await;
}

/// module-registry "Disable keeps data".
#[tokio::test]
async fn disable_keeps_data() {
    let h = common::start().await;
    let dir = h.data().join("modules").join("productivity");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("items.json"), "[1,2,3]").unwrap();
    for on in [true, false, true] {
        assert_eq!(
            patch(&h, json!({"modules": {"productivity": {"enabled": on}}}))
                .await
                .status(),
            200
        );
    }
    assert_eq!(
        std::fs::read_to_string(dir.join("items.json")).unwrap(),
        "[1,2,3]"
    );
    assert!(modules(&h).await.modules[0].enabled);
}

fn approval_details(evs: &[lh_proto::ThreadEvent], call: &str) -> String {
    evs.iter()
        .find_map(|e| match &e.kind {
            EventKind::ApprovalRequested {
                call_id, details, ..
            } if call_id == call => Some(details.clone().unwrap_or_default()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no approval request for {call}"))
}

fn is_approval(call: &'static str) -> impl Fn(&EventKind) -> bool {
    move |k| matches!(k, EventKind::ApprovalRequested { call_id, .. } if call_id == call)
}

fn enable_args() -> Value {
    json!({"changes": [{"key": "modules.productivity.enabled", "value": true}]})
}

/// settings "Phrase enables the module after confirmation".
#[tokio::test]
async fn phrase_enables_the_module_after_confirmation() {
    let h = common::start().await;
    let t = h.create().await;
    h.say(&t.id, "включи модуль продуктивности", Some(M)).await;
    h.calls
        .next()
        .await
        .call_tools(&[("s1", "settings_change", enable_args())]);
    let evs = h.wait_event(&t.id, is_approval("s1")).await;
    let d = approval_details(&evs, "s1");
    assert!(
        d.contains("modules.productivity.enabled: false → true"),
        "{d}"
    );
    assert!(d.starts_with("Изменить настройки:"), "{d}");
    assert!(d.contains("Включается: Продуктивность и цели"), "{d}");
    assert!(d.contains("Сегодня, Входящие, Дела, Цели"), "{d}");
    assert!(d.contains("При выключении все данные сохраняются"), "{d}");
    // module tools are registered after the settings tools; they must still be listed
    assert!(d.contains("inbox_add") && d.contains("tasks_now"), "{d}");
    assert!(!d.contains("пока нет"), "{d}");
    // nothing changed before the answer
    assert!(settings_file(&h).is_none());
    assert_eq!(h.approve(&t.id, "s1", "allow").await, 200);
    let c = h.calls.next().await;
    let (text, is_error) = c.result("s1");
    assert!(!is_error, "{text}");
    assert!(text.contains("modules.productivity.enabled"), "{text}");
    c.answer(&["Модуль включён"]);
    h.wait_until(&t.id, is_end).await;
    assert!(
        settings_file(&h)
            .unwrap()
            .contains("productivity:\n    enabled: true")
    );
    assert!(modules(&h).await.modules[0].enabled);
}

/// settings "Denied change not applied".
#[tokio::test]
async fn denied_change_not_applied() {
    let h = common::start().await;
    let t = h.create().await;
    h.say(&t.id, "включи модуль", Some(M)).await;
    h.calls
        .next()
        .await
        .call_tools(&[("s1", "settings_change", enable_args())]);
    h.wait_event(&t.id, is_approval("s1")).await;
    assert_eq!(h.approve(&t.id, "s1", "deny").await, 200);
    let c = h.calls.next().await;
    assert!(c.result("s1").1);
    c.answer(&["ok"]);
    h.wait_until(&t.id, is_end).await;
    assert!(settings_file(&h).is_none());
    assert!(!modules(&h).await.modules[0].enabled);
}

/// settings "Protected key refused".
#[tokio::test]
async fn protected_key_refused() {
    let h = common::start().await;
    let t = h.create().await;
    h.say(&t.id, "разреши сеть", Some(M)).await;
    h.calls.next().await.call_tools(&[(
        "s1",
        "settings_change",
        json!({"changes": [{"key": "tools.shell.network", "value": true}]}),
    )]);
    let c = h.calls.next().await;
    let (text, is_error) = c.result("s1");
    assert!(is_error);
    assert!(text.contains("only be changed by the user"), "{text}");
    c.answer(&["нельзя"]);
    let evs = h.wait_until(&t.id, is_end).await;
    assert!(
        !evs.iter()
            .any(|e| matches!(e.kind, EventKind::ApprovalRequested { .. }))
    );
    assert!(settings_file(&h).is_none());
}

/// settings "Protected key refused": also when the key hides behind its parent (`memory` with
/// `{"engine": …}` or `null`).
#[tokio::test]
async fn protected_key_behind_a_parent_refused() {
    let h = common::start().await;
    let t = h.create().await;
    h.say(&t.id, "смени движок памяти", Some(M)).await;
    h.calls.next().await.call_tools(&[
        (
            "s1",
            "settings_change",
            json!({"changes": [{"key": "memory", "value": {"engine": "sqlite"}}]}),
        ),
        (
            "s2",
            "settings_change",
            json!({"changes": [{"key": "tools", "value": null}]}),
        ),
    ]);
    let c = h.calls.next().await;
    for id in ["s1", "s2"] {
        let (text, is_error) = c.result(id);
        assert!(is_error, "{id}: {text}");
        assert!(text.contains("only be changed by the user"), "{id}: {text}");
    }
    assert!(c.result("s1").0.contains("memory.engine"));
    c.answer(&["нельзя"]);
    let evs = h.wait_until(&t.id, is_end).await;
    assert!(
        !evs.iter()
            .any(|e| matches!(e.kind, EventKind::ApprovalRequested { .. }))
    );
    assert!(settings_file(&h).is_none());
}

/// module-registry "Call to an inactive tool fails": module state is read again for each
/// call, so a module turned off earlier in the same batch (or while an approval waited) stops
/// its tools.
#[tokio::test]
async fn module_turned_off_in_the_same_batch_stops_its_tools() {
    let (h, runs) = start_with_module_tools().await;
    assert_eq!(
        patch(&h, json!({"modules": {"productivity": {"enabled": true}}}))
            .await
            .status(),
        200
    );
    let t = h.create().await;
    h.say(&t.id, "выключи модуль и добавь задачу", Some(M))
        .await;
    h.calls.next().await.call_tools(&[
        (
            "s1",
            "settings_change",
            json!({"changes": [{"key": "modules.productivity.enabled", "value": false}]}),
        ),
        ("t1", "task_probe", json!({})),
    ]);
    h.wait_event(&t.id, is_approval("s1")).await;
    assert_eq!(h.approve(&t.id, "s1", "allow").await, 200);
    let c = h.calls.next().await;
    assert!(!c.result("s1").1, "{:?}", c.result("s1"));
    let (text, is_error) = c.result("t1");
    assert!(is_error && text.contains("turned off"), "{text}");
    assert_eq!(runs.task.load(Ordering::SeqCst), 0, "must not run");
    c.answer(&["ok"]);
    h.wait_until(&t.id, is_end).await;
}

/// daemon-auth: the settings and module routes need the token like every other route.
#[tokio::test]
async fn settings_routes_require_the_token() {
    let h = common::start().await;
    for (method, path) in [
        (reqwest::Method::GET, "/v1/settings"),
        (reqwest::Method::PATCH, "/v1/settings"),
        (reqwest::Method::GET, "/v1/settings/events"),
        (reqwest::Method::GET, "/v1/modules"),
    ] {
        let r = h
            .http
            .request(method.clone(), h.url(path))
            .json(&json!({"nudges": {"tone": "coach"}}))
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 401, "{method} {path}");
    }
    assert!(settings_file(&h).is_none());
}

/// settings "Thread-wide allow does not skip confirmation".
#[tokio::test]
async fn thread_wide_allow_does_not_skip_confirmation() {
    let h = common::start().await;
    let t = h.create().await;
    h.say(&t.id, "тон коуч", Some(M)).await;
    h.calls.next().await.call_tools(&[(
        "s1",
        "settings_change",
        json!({"changes": [{"key": "nudges.tone", "value": "coach"}]}),
    )]);
    h.wait_event(&t.id, is_approval("s1")).await;
    assert_eq!(h.approve(&t.id, "s1", "allow_thread").await, 200);
    h.calls.next().await.call_tools(&[(
        "s2",
        "settings_change",
        json!({"changes": [{"key": "nudges.daily_limit", "value": 1}]}),
    )]);
    let evs = h.wait_event(&t.id, is_approval("s2")).await;
    assert!(approval_details(&evs, "s2").contains("nudges.daily_limit: 3 → 1"));
    assert_eq!(h.approve(&t.id, "s2", "allow").await, 200);
    h.calls.next().await.answer(&["ok"]);
    h.wait_until(&t.id, is_end).await;
    let v = view(&h).await;
    assert_eq!(v.values["nudges"]["tone"], json!("coach"));
    assert_eq!(v.values["nudges"]["daily_limit"], json!(1));
}

/// `settings_get` reads effective values.
#[tokio::test]
async fn settings_get_reads_values() {
    let h = common::start().await;
    let t = h.create().await;
    h.say(&t.id, "какой тон?", Some(M)).await;
    h.calls.next().await.call_tools(&[
        ("g1", "settings_get", json!({"key": "nudges.tone"})),
        ("g2", "settings_get", json!({"key": "nope.x"})),
    ]);
    let c = h.calls.next().await;
    assert_eq!(
        serde_json::from_str::<Value>(&c.result("g1").0).unwrap(),
        json!({"key": "nudges.tone", "value": "neutral"})
    );
    assert!(c.result("g2").1);
    c.answer(&["нейтральный"]);
    h.wait_until(&t.id, is_end).await;
}
