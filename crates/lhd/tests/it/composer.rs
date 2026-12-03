//! composer-context scenarios over HTTP: thread project and model, command list, tool hints,
//! context references (resolution, bounds, privacy), picker search, proposals from a thread.

use crate::common;

use std::path::PathBuf;
use std::sync::Arc;

use common::{Harness, is_end};
use lh_platform::paths::Paths;
use lh_proto::{
    ComposerCommands, ContextSearch, EventKind, MemoryCandidate, MemoryFact, ProjectDetail,
    TaskItem, Thread, ThreadList,
};
use lhd::tools::ToolEnv;
use serde_json::{Value, json};

const M: &str = "fake/m";
const LOCAL: &str = "local/m";

fn yaml(productivity: bool, root: &std::path::Path) -> String {
    format!(
        "memory:\n  engine: sqlite\ntime:\n  tz: Europe/Moscow\ndefault_model: fake/m\ntools:\n  fs:\n    roots: [\"{}\"]\n{}",
        root.display(),
        if productivity {
            "modules:\n  productivity:\n    enabled: true\n"
        } else {
            ""
        }
    )
}

/// A daemon over a fresh home with `Projects/` as the only file root (and `@file` context).
async fn start(productivity: bool) -> Harness {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let home = std::fs::canonicalize(dir.path()).unwrap();
    let root = home.join("Projects");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::create_dir_all(home.join("config")).unwrap();
    std::fs::write(home.join("config/settings.yaml"), yaml(productivity, &root)).unwrap();
    let paths = Paths {
        data: home.join("data"),
        config: home.join("config"),
        cache: home.join("cache"),
        logs: home.join("logs"),
    };
    let env = Arc::new(ToolEnv {
        home: home.clone(),
        settings: lhd::settings::Settings::load(&paths.config),
        paths,
        sandbox: lh_platform::sandbox::probe(),
        env: vec![],
    });
    let (model, calls) = common::fake_model();
    common::start_opts(dir, common::test_tools, model, calls, move |o| {
        o.with_fs_env(env)
    })
    .await
}

fn root(h: &Harness) -> PathBuf {
    std::fs::canonicalize(h.home.path())
        .unwrap()
        .join("Projects")
}

async fn ok<T: serde::de::DeserializeOwned>(r: reqwest::Response) -> T {
    let s = r.status();
    let t = r.text().await.unwrap();
    assert!(s.is_success(), "{s}: {t}");
    serde_json::from_str(&t).unwrap_or_else(|e| panic!("{e}: {t}"))
}

async fn error_code(r: reqwest::Response) -> (u16, String, String) {
    let s = r.status().as_u16();
    let e: lh_proto::ApiError = r.json().await.unwrap();
    (s, e.error.code, e.error.message)
}

async fn patch(h: &Harness, path: &str, body: Value) -> reqwest::Response {
    h.http
        .patch(h.url(path))
        .bearer_auth(&h.token)
        .json(&body)
        .send()
        .await
        .unwrap()
}

async fn post(h: &Harness, path: &str, body: Value) -> reqwest::Response {
    h.post(path).json(&body).send().await.unwrap()
}

async fn project(h: &Harness, outcome: &str) -> ProjectDetail {
    ok(post(h, "/v1/projects", json!({"outcome": outcome})).await).await
}

async fn task(h: &Harness, body: Value) -> TaskItem {
    ok(post(h, "/v1/tasks", body).await).await
}

async fn fact(h: &Harness, text: &str, private: bool) -> MemoryFact {
    let f: MemoryFact = ok(post(h, "/v1/memory/facts", json!({"text": text})).await).await;
    if private {
        let r = post(
            h,
            &format!("/v1/memory/facts/{}/private", f.id),
            json!({"private": true}),
        )
        .await;
        assert!(r.status().is_success(), "{}", r.text().await.unwrap());
    }
    f
}

async fn send(h: &Harness, thread: &str, body: Value) -> reqwest::Response {
    post(h, &format!("/v1/threads/{thread}/messages"), body).await
}

/// The text of the last user message of a model call.
fn last_user(c: &common::Call) -> String {
    c.messages()
        .into_iter()
        .rev()
        .find(|(r, _)| r == "user")
        .map(|(_, t)| t)
        .unwrap_or_default()
}

// --- Thread project ----------------------------------------------------------------------

#[tokio::test]
async fn patch_thread_project() {
    let h = start(true).await;
    let p = project(&h, "Запустить сайт").await.project;
    let t = h.create().await;
    let th: Thread = ok(patch(
        &h,
        &format!("/v1/threads/{}", t.id),
        json!({"project_id": p.id}),
    )
    .await)
    .await;
    assert_eq!(th.project_id.as_deref(), Some(p.id.as_str()));
    assert_eq!(th.project.as_deref(), Some("Запустить сайт"));
    let list: ThreadList = ok(h.get("/v1/threads").send().await.unwrap()).await;
    assert_eq!(list.threads[0].project.as_deref(), Some("Запустить сайт"));
    // an absent field leaves it, null clears it
    let th: Thread = ok(patch(&h, &format!("/v1/threads/{}", t.id), json!({})).await).await;
    assert_eq!(th.project_id.as_deref(), Some(p.id.as_str()));
    let th: Thread = ok(patch(
        &h,
        &format!("/v1/threads/{}", t.id),
        json!({"project_id": null}),
    )
    .await)
    .await;
    assert_eq!((th.project_id, th.project), (None, None));
    // deleting the project unlinks it
    ok::<Thread>(
        patch(
            &h,
            &format!("/v1/threads/{}", t.id),
            json!({"project_id": p.id}),
        )
        .await,
    )
    .await;
    let r = h
        .http
        .delete(h.url(&format!("/v1/projects/{}", p.id)))
        .bearer_auth(&h.token)
        .send()
        .await
        .unwrap();
    assert!(r.status().is_success(), "{}", r.text().await.unwrap());
    assert_eq!(h.thread(&t.id).await.project_id, None);
}

#[tokio::test]
async fn unknown_project_refused() {
    let h = start(true).await;
    let t = h.create().await;
    let (s, code, _) = error_code(
        patch(
            &h,
            &format!("/v1/threads/{}", t.id),
            json!({"project_id": "nope"}),
        )
        .await,
    )
    .await;
    assert_eq!((s, code.as_str()), (400, "invalid_request"));
    assert_eq!(h.thread(&t.id).await.project_id, None);
}

#[tokio::test]
async fn project_line_in_the_prompt() {
    let h = start(true).await;
    let p = project(&h, "Запустить сайт").await.project;
    task(&h, json!({"title": "Купить домен", "project_id": p.id})).await;
    let t = h.create().await;
    ok::<Thread>(
        patch(
            &h,
            &format!("/v1/threads/{}", t.id),
            json!({"project_id": p.id}),
        )
        .await,
    )
    .await;
    h.say(&t.id, "что дальше?", Some(M)).await;
    let c = h.calls.next().await;
    let sys = c.req.system.clone().unwrap_or_default();
    assert!(sys.contains("Проект: Запустить сайт"), "{sys}");
    assert!(sys.contains("Купить домен"), "{sys}");
    c.answer(&["ok"]);
    h.wait_until(&t.id, is_end).await;
}

#[tokio::test]
async fn task_defaults_to_the_thread_project() {
    let h = start(true).await;
    let p = project(&h, "Запустить сайт").await.project;
    let t = h.create().await;
    ok::<Thread>(
        patch(
            &h,
            &format!("/v1/threads/{}", t.id),
            json!({"project_id": p.id}),
        )
        .await,
    )
    .await;
    h.say(&t.id, "добавь задачу выбрать хостинг", Some(M)).await;
    h.calls
        .next()
        .await
        .call_tools(&[("c1", "task_add", json!({"title": "Выбрать хостинг"}))]);
    let evs = h
        .wait_event(&t.id, |k| matches!(k, EventKind::ApprovalRequested { .. }))
        .await;
    let details = evs
        .iter()
        .find_map(|e| match &e.kind {
            EventKind::ApprovalRequested { details, .. } => details.clone(),
            _ => None,
        })
        .unwrap();
    assert!(
        details.contains("проект: Запустить сайт (проект этого чата)"),
        "{details}"
    );
    assert_eq!(h.approve(&t.id, "c1", "allow").await, 200);
    let c2 = h.calls.next().await;
    let (content, is_error) = c2.result("c1");
    assert!(!is_error, "{content}");
    c2.answer(&["готово"]);
    h.wait_until(&t.id, is_end).await;
    let d: ProjectDetail = ok(h
        .get(&format!("/v1/projects/{}", p.id))
        .send()
        .await
        .unwrap())
    .await;
    assert!(
        d.items.iter().any(|i| i.title == "Выбрать хостинг"),
        "{d:?}"
    );
}

#[tokio::test]
async fn thread_model_used() {
    let h = start(false).await;
    let t = h.create().await;
    let th: Thread = ok(patch(
        &h,
        &format!("/v1/threads/{}", t.id),
        json!({"model": "fake/other"}),
    )
    .await)
    .await;
    assert_eq!(th.model.as_deref(), Some("fake/other"));
    h.say(&t.id, "hi", None).await;
    let c = h.calls.next().await;
    assert_eq!(c.req.model, "fake/other");
    c.answer(&["ok"]);
    h.wait_until(&t.id, is_end).await;
    let (s, _, _) = error_code(
        patch(
            &h,
            &format!("/v1/threads/{}", t.id),
            json!({"model": "nowhere/x"}),
        )
        .await,
    )
    .await;
    assert_eq!(s, 400);
}

// --- Commands and tool hints -------------------------------------------------------------

#[tokio::test]
async fn module_gated_commands_hidden() {
    let h = start(false).await;
    let c: ComposerCommands = ok(h.get("/v1/composer/commands").send().await.unwrap()).await;
    let names: Vec<&str> = c.commands.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["capture", "remember", "model"]);
    assert!(c.tools.iter().any(|t| t.name == "note_write"));
    assert!(
        !c.tools.iter().any(|t| t.name.starts_with("task")),
        "{:?}",
        c.tools
    );

    let h = start(true).await;
    let c: ComposerCommands = ok(h.get("/v1/composer/commands").send().await.unwrap()).await;
    assert_eq!(c.commands.len(), 6);
    assert!(c.tools.iter().any(|t| t.name == "task_add"));
}

#[tokio::test]
async fn tool_hint_reaches_the_prompt_and_approvals_still_apply() {
    let h = start(false).await;
    let t = h.create().await;
    let r = send(
        &h,
        &t.id,
        json!({"text": "запиши: молоко", "model": M, "tool_hint": "note_write"}),
    )
    .await;
    assert_eq!(r.status(), 202, "{}", r.text().await.unwrap());
    let c = h.calls.next().await;
    assert!(
        last_user(&c).contains("use the tool `note_write`"),
        "{}",
        last_user(&c)
    );
    c.call_tools(&[("c1", "note_write", json!({"text": "молоко"}))]);
    h.wait_event(&t.id, |k| matches!(k, EventKind::ApprovalRequested { .. }))
        .await;
    assert!(
        h.tools.notes.lock().unwrap().is_empty(),
        "nothing runs before approval"
    );
    assert_eq!(h.approve(&t.id, "c1", "deny").await, 200);
    h.calls.next().await.answer(&["ok"]);
    h.wait_until(&t.id, is_end).await;
    // unknown or module-off tools are refused
    let (s, _, m) =
        error_code(send(&h, &t.id, json!({"text": "x", "tool_hint": "teleport"})).await).await;
    assert_eq!(s, 400, "{m}");
    let (s, _, _) =
        error_code(send(&h, &t.id, json!({"text": "x", "tool_hint": "task_add"})).await).await;
    assert_eq!(s, 400);
}

// --- Context references ------------------------------------------------------------------

#[tokio::test]
async fn missing_ref_refused() {
    let h = start(true).await;
    let t = h.create().await;
    let (s, code, m) = error_code(
        send(
            &h,
            &t.id,
            json!({"text": "x", "context_refs": [{"kind": "task", "id": "nope"}]}),
        )
        .await,
    )
    .await;
    assert_eq!((s, code.as_str()), (400, "invalid_request"), "{m}");
    assert!(h.events(&t.id).await.is_empty());
}

#[tokio::test]
async fn refs_resolved_and_bounded() {
    let h = start(true).await;
    let it = task(
        &h,
        json!({"title": "Позвонить Олегу", "contexts": ["@телефон"]}),
    )
    .await;
    let f = fact(&h, "Олег — юрист компании", false).await;
    let big = root(&h).join("notes.md");
    std::fs::write(&big, "строка\n".repeat(5000)).unwrap();
    let t = h.create().await;
    let refs = json!([
        {"kind": "task", "id": it.id},
        {"kind": "fact", "id": f.id},
        {"kind": "file", "id": big.display().to_string()},
        {"kind": "task", "id": it.id},
    ]);
    let r = send(
        &h,
        &t.id,
        json!({"text": "что сказать Олегу?", "model": M, "context_refs": refs}),
    )
    .await;
    assert_eq!(r.status(), 202, "{}", r.text().await.unwrap());
    let c = h.calls.next().await;
    let u = last_user(&c);
    assert!(u.starts_with("что сказать Олегу?"), "{u}");
    assert!(u.contains("Контекст от пользователя"), "{u}");
    assert_eq!(
        u.matches("<<<DATA source=context:").count(),
        3,
        "duplicates dropped: {u}"
    );
    assert!(u.contains(&format!("source=context:task:{}", it.id)));
    assert!(u.contains("Позвонить Олегу (@телефон)"), "{u}");
    assert!(u.contains("Олег — юрист компании"));
    assert!(u.contains("[обрезано"), "file cut: {u}");
    assert!(
        u.len() < lhd::composer::MAX_BLOCK_BYTES + 200,
        "{}",
        u.len()
    );
    c.answer(&["ok"]);
    let evs = h.wait_until(&t.id, is_end).await;
    let EventKind::UserMessage {
        context,
        context_refs,
        ..
    } = &evs[0].kind
    else {
        panic!("{:?}", evs[0]);
    };
    assert_eq!(context_refs.len(), 4);
    assert!(
        u.ends_with(context.as_deref().unwrap()),
        "journal holds what was sent"
    );
}

#[tokio::test]
async fn secret_file_refused() {
    let h = start(true).await;
    let env = root(&h).join(".env");
    std::fs::write(&env, "TOKEN=1").unwrap();
    let t = h.create().await;
    let (s, _, m) = error_code(
        send(&h, &t.id, json!({"text": "x", "context_refs": [{"kind": "file", "id": env.display().to_string()}]}))
            .await,
    )
    .await;
    assert_eq!(s, 400, "{m}");
}

#[tokio::test]
async fn private_fact_refused_for_a_cloud_model() {
    let h = start(false).await;
    let f = fact(&h, "Диагноз: мигрень", true).await;
    let t = h.create().await;
    let refs = json!([{"kind": "fact", "id": f.id}]);
    let (s, code, m) = error_code(
        send(
            &h,
            &t.id,
            json!({"text": "x", "model": M, "context_refs": refs}),
        )
        .await,
    )
    .await;
    assert_eq!((s, code.as_str()), (403, "forbidden"), "{m}");
    assert!(h.events(&t.id).await.is_empty());
    let found: ContextSearch = ok(h
        .get("/v1/composer/context?q=мигрень&model=fake/m")
        .send()
        .await
        .unwrap())
    .await;
    let item = &found.groups.iter().find(|g| g.id == "facts").unwrap().items[0];
    assert!(
        item.private && item.disabled && item.reason.is_some(),
        "{item:?}"
    );
    let found: ContextSearch = ok(h
        .get("/v1/composer/context?q=мигрень&model=local/m")
        .send()
        .await
        .unwrap())
    .await;
    let item = &found.groups.iter().find(|g| g.id == "facts").unwrap().items[0];
    assert!(item.private && !item.disabled, "{item:?}");
}

#[tokio::test]
async fn private_fact_attached_for_a_local_model() {
    let h = start(false).await;
    let f = fact(&h, "Диагноз: мигрень", true).await;
    let t = h.create().await;
    let refs = json!([{"kind": "fact", "id": f.id}]);
    let r = send(
        &h,
        &t.id,
        json!({"text": "что мне можно?", "model": LOCAL, "context_refs": refs}),
    )
    .await;
    assert_eq!(r.status(), 202);
    let c = h.calls.next().await;
    assert!(last_user(&c).contains("Диагноз: мигрень"));
    c.answer(&["ok"]);
    h.wait_until(&t.id, is_end).await;
    // a later cloud turn does not see it
    h.say(&t.id, "ещё", Some(M)).await;
    let c = h.calls.next().await;
    let all: String = c.messages().into_iter().map(|(_, t)| t).collect();
    assert!(!all.contains("мигрень"), "{all}");
    assert!(all.contains("скрыт"), "{all}");
    c.answer(&["ok"]);
    h.wait_until(&t.id, is_end).await;
}

#[tokio::test]
async fn picker_groups() {
    let h = start(true).await;
    task(
        &h,
        json!({"title": "Позвонить в телефонную компанию", "contexts": ["@телефон"]}),
    )
    .await;
    project(&h, "Телефон для мамы").await;
    std::fs::write(root(&h).join("телефоны.txt"), "x").unwrap();
    let found: ContextSearch = ok(h.get("/v1/composer/context?q=теле").send().await.unwrap()).await;
    let group = |id: &str| found.groups.iter().find(|g| g.id == id);
    assert_eq!(
        group("tasks").unwrap().items[0].title,
        "Позвонить в телефонную компанию"
    );
    assert_eq!(
        group("projects").unwrap().items[0].title,
        "Телефон для мамы"
    );
    let ctx = &group("contexts").unwrap().items[0];
    assert_eq!(
        (ctx.kind.as_str(), ctx.id.as_str()),
        ("gtd_context", "@телефон")
    );
    assert_eq!(group("files").unwrap().items[0].title, "телефоны.txt");

    let h = start(false).await;
    let found: ContextSearch = ok(h.get("/v1/composer/context?q=").send().await.unwrap()).await;
    assert!(
        found
            .groups
            .iter()
            .all(|g| !["tasks", "projects", "contexts", "events"].contains(&g.id.as_str()))
    );
}

#[tokio::test]
async fn remember_from_the_composer() {
    let h = start(false).await;
    let t = h.create().await;
    let c: MemoryCandidate = ok(post(
        &h,
        "/v1/memory/candidates",
        json!({"text": "Я пью кофе без сахара", "source": {"type": "thread", "thread_id": t.id, "seq": 0}}),
    )
    .await)
    .await;
    assert_eq!(c.text, "Я пью кофе без сахара");
    let facts: Value = ok(h.get("/v1/memory/facts").send().await.unwrap()).await;
    assert!(
        !facts.to_string().contains("кофе"),
        "no fact stored: {facts}"
    );
    let r = post(
        &h,
        "/v1/memory/candidates",
        json!({"text": "x", "source": {"type": "thread", "thread_id": "nope", "seq": 0}}),
    )
    .await;
    assert_eq!(r.status(), 404);
}
