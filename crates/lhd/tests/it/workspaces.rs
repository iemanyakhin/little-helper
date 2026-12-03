//! Workspace projects over HTTP (specs: projects, project-memory, project-templates,
//! workspace-links): create, adopt, registry vs manifest, post-create approval, tools,
//! project memory scope and files, retrieval order, links, prompt block.

use crate::common;

use std::path::{Path, PathBuf};

use common::{Harness, is_end};
use lh_proto::workspaces::{
    AdoptPlan, CreatedWorkspace, PostCreateResult, TemplateInfo, TemplateList, Workspace,
    WorkspaceDetail, WorkspaceList,
};
use lh_proto::{EventKind, FactList, MemoryFact, ProjectDetail, TaskItem, Thread};
use serde_json::{Value, json};

const M: &str = "fake/m";

/// A daemon over a fresh home; `projects.root` is `<home>/Projects`.
async fn start(productivity: bool) -> Harness {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let home = std::fs::canonicalize(dir.path()).unwrap();
    std::fs::create_dir_all(home.join("config")).unwrap();
    let modules = if productivity {
        "modules:\n  productivity:\n    enabled: true\n    goals: true\n"
    } else {
        ""
    };
    std::fs::write(
        home.join("config/settings.yaml"),
        format!(
            "memory:\n  engine: sqlite\n  extract: false\ndefault_model: fake/m\nprojects:\n  root: \"{}\"\n{modules}",
            home.join("Projects").display()
        ),
    )
    .unwrap();
    let (model, calls) = common::fake_model();
    common::start_opts(dir, common::test_tools, model, calls, |o| o).await
}

fn home(h: &Harness) -> PathBuf {
    std::fs::canonicalize(h.home.path()).unwrap()
}

async fn ok<T: serde::de::DeserializeOwned>(r: reqwest::Response) -> T {
    let s = r.status();
    let t = r.text().await.unwrap();
    assert!(s.is_success(), "{s}: {t}");
    serde_json::from_str(&t).unwrap_or_else(|e| panic!("{e}: {t}"))
}

async fn code(r: reqwest::Response) -> (u16, String) {
    let s = r.status().as_u16();
    let t = r.text().await.unwrap();
    let e: lh_proto::ApiError = serde_json::from_str(&t).unwrap_or_else(|e| panic!("{e}: {s} {t}"));
    (s, e.error.code)
}

async fn post(h: &Harness, path: &str, body: Value) -> reqwest::Response {
    h.post(path).json(&body).send().await.unwrap()
}

async fn send(h: &Harness, method: reqwest::Method, path: &str, body: Value) -> reqwest::Response {
    h.http
        .request(method, h.url(path))
        .bearer_auth(&h.token)
        .json(&body)
        .send()
        .await
        .unwrap()
}

async fn create(h: &Harness, body: Value) -> CreatedWorkspace {
    let r = post(h, "/v1/workspaces", body).await;
    assert_eq!(r.status().as_u16(), 201);
    ok(r).await
}

async fn list(h: &Harness) -> Vec<Workspace> {
    ok::<WorkspaceList>(h.get("/v1/workspaces").send().await.unwrap())
        .await
        .workspaces
}

async fn detail(h: &Harness, id: &str) -> WorkspaceDetail {
    ok(h.get(&format!("/v1/workspaces/{id}")).send().await.unwrap()).await
}

async fn facts(h: &Harness, scope: &str) -> Vec<MemoryFact> {
    ok::<FactList>(
        h.get(&format!("/v1/memory/facts?scope={scope}"))
            .send()
            .await
            .unwrap(),
    )
    .await
    .facts
}

fn git_available() -> bool {
    lh_projects::git::available()
}

#[tokio::test]
async fn create_through_the_api() {
    let h = start(false).await;
    let loc = home(&h).join("docs");
    let c = create(
        &h,
        json!({"name": "Отчёт", "template": "documents", "location": loc}),
    )
    .await;
    let w = &c.workspace;
    assert_eq!(w.status, "ok");
    assert_eq!(w.memory_scope, format!("project:{}", w.id));
    assert_eq!(w.template.as_deref(), Some("documents"));
    let dir = PathBuf::from(&w.path);
    assert_eq!(dir, loc.join("Отчёт"));
    assert!(dir.join("inbox/.gitkeep").is_file() && dir.join("out/.gitkeep").is_file());
    assert!(dir.join(".lh/project.yaml").is_file());
    assert_eq!(c.committed, git_available());
    assert!(c.post_create.is_empty());
    if c.committed {
        // the seed fact is in the first commit: a new project starts clean
        assert!(
            lh_projects::git::status(&dir).clean,
            "{:?}",
            lh_projects::git::status(&dir)
        );
        let t = std::fs::read_to_string(dir.join(".lh/memory/facts.jsonl")).unwrap();
        assert!(t.contains("inbox/"), "{t}");
    }
    let seed = facts(&h, &w.memory_scope).await;
    assert_eq!(seed.len(), 1, "{seed:?}");
    assert!(seed[0].text.contains("inbox/"));
    assert_eq!(list(&h).await[0].id, w.id);
    // the folder is taken now
    let (s, c2) = code(
        post(
            &h,
            "/v1/workspaces",
            json!({"name": "Отчёт", "template": "documents", "location": loc}),
        )
        .await,
    )
    .await;
    assert_eq!((s, c2.as_str()), (409, "conflict"));
    // inside Little Helper's own folders: refused
    let (s, _) = code(
        post(
            &h,
            "/v1/workspaces",
            json!({"name": "x", "location": h.data()}),
        )
        .await,
    )
    .await;
    assert_eq!(s, 400);
    // unknown template, missing variable
    let (s, c3) = code(
        post(
            &h,
            "/v1/workspaces",
            json!({"name": "y", "template": "nope"}),
        )
        .await,
    )
    .await;
    assert_eq!((s, c3.as_str()), (404, "not_found"));
}

#[tokio::test]
async fn default_location_from_the_setting() {
    let h = start(false).await;
    let c = create(&h, json!({"name": "Сводка", "template": "documents"})).await;
    let dir = PathBuf::from(&c.workspace.path);
    assert!(dir.starts_with(home(&h).join("Projects")), "{dir:?}");
    let t: TemplateList = ok(h.get("/v1/templates").send().await.unwrap()).await;
    assert_eq!(PathBuf::from(&t.projects_root), home(&h).join("Projects"));
}

#[tokio::test]
async fn templates_api_lists_builtins() {
    let h = start(false).await;
    let t: TemplateList = ok(h.get("/v1/templates").send().await.unwrap()).await;
    let names: Vec<&str> = t.templates.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(&names[..4], &["general", "code", "documents", "research"]);
    let docs = &t.templates[2];
    assert_eq!(
        docs.suggested_location.as_deref(),
        Some("~/Documents/Little Helper")
    );
    assert!(docs.files.is_empty());
    let d: TemplateInfo = ok(h.get("/v1/templates/documents").send().await.unwrap()).await;
    assert!(
        d.files.iter().any(|f| f == "inbox/.gitkeep"),
        "{:?}",
        d.files
    );
    let (s, _) = code(h.get("/v1/templates/nope").send().await.unwrap()).await;
    assert_eq!(s, 404);
    // save a project as a template, then it is listed
    let c = create(&h, json!({"name": "Отчёт Q4", "template": "documents"})).await;
    let r = post(
        &h,
        "/v1/templates",
        json!({"workspace_id": c.workspace.id, "name": "my-docs"}),
    )
    .await;
    assert_eq!(r.status().as_u16(), 201);
    let saved: TemplateInfo = ok(r).await;
    assert_eq!(saved.source, "local");
    let t: TemplateList = ok(h.get("/v1/templates").send().await.unwrap()).await;
    assert!(t.templates.iter().any(|t| t.name == "my-docs"));
    let (s, _) = code(
        post(
            &h,
            "/v1/templates",
            json!({"workspace_id": c.workspace.id, "name": "general"}),
        )
        .await,
    )
    .await;
    assert_eq!(s, 409);
}

fn snapshot(dir: &Path) -> std::collections::BTreeMap<String, Vec<u8>> {
    fn walk(root: &Path, d: &Path, out: &mut std::collections::BTreeMap<String, Vec<u8>>) {
        for e in std::fs::read_dir(d).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(root, &p, out);
            } else {
                out.insert(
                    p.strip_prefix(root).unwrap().to_string_lossy().into_owned(),
                    std::fs::read(&p).unwrap(),
                );
            }
        }
    }
    let mut out = Default::default();
    walk(dir, dir, &mut out);
    out
}

#[tokio::test]
async fn adopt_plan_then_confirm_through_the_api() {
    let h = start(false).await;
    let dir = home(&h).join("mine");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("AGENTS.md"), "my rules").unwrap();
    std::fs::write(dir.join("src/main.rs"), "fn main() {}").unwrap();
    let before = snapshot(&dir);
    let r = post(&h, "/v1/workspaces/adopt", json!({"path": dir})).await;
    assert_eq!(r.status().as_u16(), 200);
    let plan: AdoptPlan = ok(r).await;
    assert!(!plan.existing);
    assert_eq!(plan.name, "mine");
    assert!(plan.writes.iter().any(|w| w == ".lh/project.yaml"));
    assert!(plan.workspace.is_none());
    assert_eq!(snapshot(&dir), before, "planning wrote files");
    assert!(list(&h).await.is_empty());
    let r = post(
        &h,
        "/v1/workspaces/adopt",
        json!({"path": dir, "confirm": true}),
    )
    .await;
    assert_eq!(r.status().as_u16(), 201);
    let done: AdoptPlan = ok(r).await;
    let w = done.workspace.unwrap();
    assert_eq!(w.status, "ok");
    let after = snapshot(&dir);
    for (k, v) in &before {
        assert_eq!(after.get(k), Some(v), "{k} changed");
    }
    assert!(
        after
            .keys()
            .filter(|k| !before.contains_key(*k))
            .all(|k| k.starts_with(".lh/"))
    );
    let (s, c) = code(
        post(
            &h,
            "/v1/workspaces/adopt",
            json!({"path": dir, "confirm": true}),
        )
        .await,
    )
    .await;
    assert_eq!((s, c.as_str()), (409, "conflict"));
    let (s, _) = code(
        post(
            &h,
            "/v1/workspaces/adopt",
            json!({"path": home(&h).join("none")}),
        )
        .await,
    )
    .await;
    assert_eq!(s, 404);
}

#[tokio::test]
async fn cloned_project_restores_its_memory() {
    let h = start(false).await;
    let c = create(&h, json!({"name": "Клон", "template": "general"})).await;
    let w = c.workspace;
    let f: MemoryFact = ok(post(
        &h,
        "/v1/memory/facts",
        json!({"text": "Сборка через make", "scope": w.memory_scope}),
    )
    .await)
    .await;
    ok::<Value>(
        post(
            &h,
            &format!("/v1/workspaces/{}/memory/export", w.id),
            json!({}),
        )
        .await,
    )
    .await;
    let text = std::fs::read_to_string(Path::new(&w.path).join(".lh/memory/facts.jsonl")).unwrap();
    assert!(text.contains("Сборка через make"));
    ok::<Value>(
        send(
            &h,
            reqwest::Method::DELETE,
            &format!("/v1/workspaces/{}", w.id),
            json!({}),
        )
        .await,
    )
    .await;
    ok::<Value>(
        post(
            &h,
            &format!("/v1/memory/facts/{}/erase", f.id),
            json!({"confirm": true}),
        )
        .await,
    )
    .await;
    assert!(facts(&h, &w.memory_scope).await.is_empty());
    let plan: AdoptPlan = ok(post(&h, "/v1/workspaces/adopt", json!({"path": w.path})).await).await;
    assert!(plan.existing);
    assert_eq!(plan.facts_to_import, 1);
    let done: AdoptPlan = ok(post(
        &h,
        "/v1/workspaces/adopt",
        json!({"path": w.path, "confirm": true}),
    )
    .await)
    .await;
    assert_eq!(done.workspace.unwrap().id, w.id);
    let back = facts(&h, &w.memory_scope).await;
    assert_eq!(back.len(), 1);
    assert_eq!(back[0].id, f.id);
}

#[tokio::test]
async fn registry_vs_project_yaml_consistency() {
    let h = start(false).await;
    let w = create(&h, json!({"name": "Старое", "template": "general"}))
        .await
        .workspace;
    let yaml = Path::new(&w.path).join(".lh/project.yaml");
    let text = std::fs::read_to_string(&yaml).unwrap();
    std::fs::write(&yaml, text.replace("name: Старое", "name: Новое")).unwrap();
    let l = list(&h).await;
    assert_eq!((l[0].name.as_str(), l[0].status.as_str()), ("Новое", "ok"));
    // by name too
    assert_eq!(detail(&h, "новое").await.workspace.id, w.id);
    let other = lh_projects::manifest::Manifest::new("other-id", "X", None, "t");
    other.write(Path::new(&w.path)).unwrap();
    assert_eq!(list(&h).await[0].status, "mismatch");
    std::fs::remove_dir_all(&w.path).unwrap();
    assert_eq!(list(&h).await[0].status, "missing");
}

#[tokio::test]
async fn rename_and_remove_keep_files() {
    let h = start(false).await;
    let w = create(&h, json!({"name": "Имя", "template": "research"}))
        .await
        .workspace;
    let dir = PathBuf::from(&w.path);
    let before = snapshot(&dir);
    let mut sse = h
        .get("/v1/workspaces/events")
        .send()
        .await
        .unwrap()
        .bytes_stream();
    let r: Workspace = ok(send(
        &h,
        reqwest::Method::PATCH,
        &format!("/v1/workspaces/{}", w.id),
        json!({"name": "Другое имя"}),
    )
    .await)
    .await;
    assert_eq!(r.name, "Другое имя");
    let after = snapshot(&dir);
    for (k, v) in &before {
        if k != ".lh/project.yaml" {
            assert_eq!(after.get(k), Some(v), "{k}");
        }
    }
    assert!(String::from_utf8_lossy(&after[".lh/project.yaml"]).contains("Другое имя"));
    let opened: Workspace =
        ok(post(&h, &format!("/v1/workspaces/{}/open", w.id), json!({})).await).await;
    assert!(opened.last_opened_at.is_some());
    let gone: Value = ok(send(
        &h,
        reqwest::Method::DELETE,
        &format!("/v1/workspaces/{}", w.id),
        json!({}),
    )
    .await)
    .await;
    assert_eq!(gone["id"], w.id);
    assert!(list(&h).await.is_empty());
    assert!(dir.join("report.md").is_file());
    // the SSE stream saw updated … removed
    use futures::StreamExt;
    let mut seen = String::new();
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
    while !seen.contains("\"removed\"") {
        let chunk = tokio::time::timeout_at(deadline, sse.next())
            .await
            .expect("sse in time")
            .unwrap()
            .unwrap();
        seen.push_str(&String::from_utf8_lossy(&chunk));
    }
    assert!(seen.contains("event: workspace"), "{seen}");
}

#[tokio::test]
async fn post_create_requires_approval() {
    if !git_available() {
        return;
    }
    let h = start(false).await;
    let tpl = home(&h).join("tpl");
    std::fs::create_dir_all(tpl.join("files")).unwrap();
    std::fs::write(
        tpl.join("template.yaml"),
        "name: withcmd\npost_create: [\"git status --short\"]\n",
    )
    .unwrap();
    std::fs::write(tpl.join("files/README.md"), "# {{ project_name }}\n").unwrap();
    let c = create(
        &h,
        json!({"name": "П", "template": tpl.display().to_string()}),
    )
    .await;
    assert_eq!(c.post_create, vec!["git status --short"]);
    assert!(c.ran.is_empty());
    assert_eq!(detail(&h, &c.workspace.id).await.post_create.len(), 1);
    let r: PostCreateResult = ok(post(
        &h,
        &format!("/v1/workspaces/{}/post-create", c.workspace.id),
        json!({"approve": true}),
    )
    .await)
    .await;
    assert_eq!(r.ran.len(), 1);
    assert!(r.ran[0].ok, "{:?}", r.ran);
    assert!(detail(&h, &c.workspace.id).await.post_create.is_empty());
    // approved in the create request: runs right away
    let c2 = create(
        &h,
        json!({"name": "П2", "template": tpl.display().to_string(), "approve_post_create": true}),
    )
    .await;
    assert!(c2.post_create.is_empty());
    assert_eq!(c2.ran.len(), 1);
}

fn approval_details(evs: &[lh_proto::ThreadEvent], call: &str) -> String {
    evs.iter()
        .find_map(|e| match &e.kind {
            EventKind::ApprovalRequested {
                call_id, details, ..
            } if call_id == call => details.clone(),
            _ => None,
        })
        .unwrap_or_default()
}

#[tokio::test]
async fn tools_gating() {
    let h = start(false).await;
    let t = h.create().await;
    h.say(&t.id, "сделай проект Отчёт по шаблону документы", Some(M))
        .await;
    h.calls.next().await.call_tools(&[(
        "c1",
        "project_create",
        json!({"name": "Отчёт", "template": "documents"}),
    )]);
    let evs = h
        .wait_event(&t.id, |k| matches!(k, EventKind::ApprovalRequested { .. }))
        .await;
    let d = approval_details(&evs, "c1");
    assert!(d.contains("«Отчёт»") && d.contains("documents"), "{d}");
    assert!(
        d.contains(&home(&h).join("Projects/Отчёт").display().to_string()),
        "{d}"
    );
    assert_eq!(h.approve(&t.id, "c1", "deny").await, 200);
    let c = h.calls.next().await;
    assert!(c.result("c1").1, "denied call is an error result");
    assert!(list(&h).await.is_empty());
    c.call_tools(&[(
        "c2",
        "project_create",
        json!({"name": "Отчёт", "template": "documents"}),
    )]);
    h.wait_event(
        &t.id,
        |k| matches!(k, EventKind::ApprovalRequested { call_id, .. } if call_id == "c2"),
    )
    .await;
    assert_eq!(h.approve(&t.id, "c2", "allow").await, 200);
    let c = h.calls.next().await;
    let (out, err) = c.result("c2");
    assert!(!err, "{out}");
    c.call_tools(&[("c3", "project_list", json!({}))]);
    let c = h.calls.next().await;
    let (out, err) = c.result("c3");
    assert!(!err && out.contains("Отчёт"), "{out}");
    c.answer(&["готово"]);
    h.wait_until(&t.id, is_end).await;
    assert_eq!(list(&h).await.len(), 1);
    // an invalid request fails before the user is asked
    let t2 = h.create().await;
    h.say(&t2.id, "ещё", Some(M)).await;
    h.calls.next().await.call_tools(&[(
        "d1",
        "project_create",
        json!({"name": "Отчёт", "template": "documents"}),
    )]);
    let c = h.calls.next().await;
    let (out, err) = c.result("d1");
    assert!(err && out.contains("not empty"), "{out}");
    c.answer(&["ok"]);
    h.wait_until(&t2.id, is_end).await;
}

async fn link_thread(h: &Harness, thread: &str, ws: &str) -> Thread {
    ok(send(
        h,
        reqwest::Method::PATCH,
        &format!("/v1/threads/{thread}"),
        json!({"workspace_id": ws}),
    )
    .await)
    .await
}

#[tokio::test]
async fn remember_in_the_project_scope() {
    let h = start(false).await;
    let w = create(&h, json!({"name": "Сайт", "template": "general"}))
        .await
        .workspace;
    let t = h.create().await;
    link_thread(&h, &t.id, &w.id).await;
    h.say(&t.id, "запомни: деплой по пятницам", Some(M)).await;
    h.calls.next().await.call_tools(&[(
        "c1",
        "memory_remember",
        json!({"text": "Деплой по пятницам", "scope": "project"}),
    )]);
    // an explicit «запомни»: stored at once with «Отменить» (change undoable-actions)
    let c = h.calls.next().await;
    assert!(!c.result("c1").1);
    c.answer(&["ок"]);
    let evs = h.wait_until(&t.id, is_end).await;
    assert!(
        !evs.iter()
            .any(|e| matches!(e.kind, EventKind::ApprovalRequested { .. }))
    );
    assert!(evs.iter().any(|e| matches!(&e.kind,
        EventKind::ActionDone { summary, .. } if summary == "Запомнил: Деплой по пятницам")));
    let f = facts(&h, &w.memory_scope).await;
    assert_eq!(f.len(), 1);
    // an edit keeps the scope
    let e: MemoryFact = ok(send(
        &h,
        reqwest::Method::PATCH,
        &format!("/v1/memory/facts/{}", f[0].id),
        json!({"text": "Деплой по четвергам"}),
    )
    .await)
    .await;
    assert_eq!(e.scope, w.memory_scope);
    // an unlinked thread cannot remember into a project
    let t2 = h.create().await;
    h.say(&t2.id, "запомни", Some(M)).await;
    h.calls.next().await.call_tools(&[(
        "d1",
        "memory_remember",
        json!({"text": "x", "scope": "project"}),
    )]);
    let c = h.calls.next().await;
    assert!(c.result("d1").1);
    c.answer(&["ok"]);
    h.wait_until(&t2.id, is_end).await;
    assert_eq!(facts(&h, &w.memory_scope).await.len(), 1);
}

#[tokio::test]
async fn retrieval_scope_order() {
    let h = start(false).await;
    let a = create(&h, json!({"name": "А", "template": "general"}))
        .await
        .workspace;
    let b = create(&h, json!({"name": "Б", "template": "general"}))
        .await
        .workspace;
    for (text, scope) in [
        ("Отчёт пользователь любит короткий", "user"),
        ("Отчёт проекта А сдаётся в пятницу", a.memory_scope.as_str()),
        ("Отчёт проекта Б сдаётся в среду", b.memory_scope.as_str()),
    ] {
        ok::<MemoryFact>(
            post(
                &h,
                "/v1/memory/facts",
                json!({"text": text, "scope": scope}),
            )
            .await,
        )
        .await;
    }
    let t = h.create().await;
    link_thread(&h, &t.id, &a.id).await;
    h.say(&t.id, "когда сдаём отчёт?", Some(M)).await;
    let c = h.calls.next().await;
    let sys = c.req.system.clone().unwrap_or_default();
    let ia = sys.find("проекта А").expect(&sys);
    let iu = sys.find("пользователь любит").expect(&sys);
    assert!(ia < iu, "{sys}");
    assert!(!sys.contains("проекта Б"), "{sys}");
    c.answer(&["в пятницу"]);
    h.wait_until(&t.id, is_end).await;
    let t2 = h.create().await;
    h.say(&t2.id, "когда сдаём отчёт?", Some(M)).await;
    let c = h.calls.next().await;
    let sys = c.req.system.clone().unwrap_or_default();
    assert!(sys.contains("пользователь любит"), "{sys}");
    assert!(
        !sys.contains("проекта А") && !sys.contains("проекта Б"),
        "{sys}"
    );
    c.answer(&["?"]);
    h.wait_until(&t2.id, is_end).await;
}

#[tokio::test]
async fn project_memory_scope_round_trip_and_private_excluded_from_git() {
    let h = start(false).await;
    let w = create(&h, json!({"name": "Тайна", "template": "general"}))
        .await
        .workspace;
    for (text, scope, private) in [
        ("Обычный факт проекта", w.memory_scope.as_str(), false),
        ("Секретный факт проекта", w.memory_scope.as_str(), true),
        ("Факт пользователя", "user", false),
    ] {
        ok::<MemoryFact>(
            post(
                &h,
                "/v1/memory/facts",
                json!({"text": text, "scope": scope, "private": private}),
            )
            .await,
        )
        .await;
    }
    let e: Value = ok(post(
        &h,
        &format!("/v1/workspaces/{}/memory/export", w.id),
        json!({}),
    )
    .await)
    .await;
    assert_eq!(
        (e["facts"].as_u64(), e["private_excluded"].as_u64()),
        (Some(1), Some(1))
    );
    let again: Value = ok(post(
        &h,
        &format!("/v1/workspaces/{}/memory/export", w.id),
        json!({}),
    )
    .await)
    .await;
    assert_eq!(again["changed"], false);
    let dir = PathBuf::from(&w.path);
    let text = std::fs::read_to_string(dir.join(".lh/memory/facts.jsonl")).unwrap();
    assert!(text.contains("Обычный факт проекта"));
    for (k, v) in snapshot(&dir) {
        if k.starts_with(".git/") {
            continue;
        }
        let s = String::from_utf8_lossy(&v);
        assert!(
            !s.contains("Секретный") && !s.contains("Факт пользователя"),
            "{k}"
        );
    }
    if git_available() {
        let out = std::process::Command::new("git")
            .args(["status", "--porcelain"])
            .current_dir(&dir)
            .output()
            .unwrap();
        let st = String::from_utf8_lossy(&out.stdout);
        assert!(st.lines().all(|l| l.contains(".lh/memory/")), "{st}");
        assert!(!st.is_empty());
    }
    assert!(
        std::fs::read_to_string(dir.join(".lh/.gitignore"))
            .unwrap()
            .contains("memory/private/")
    );
}

#[tokio::test]
async fn project_memory_files_follow_memory_writes() {
    let h = start(false).await;
    let w = create(&h, json!({"name": "Авто", "template": "general"}))
        .await
        .workspace;
    ok::<MemoryFact>(
        post(
            &h,
            "/v1/memory/facts",
            json!({"text": "Пишется сам", "scope": w.memory_scope}),
        )
        .await,
    )
    .await;
    let p = Path::new(&w.path).join(".lh/memory/facts.jsonl");
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
        if std::fs::read_to_string(&p)
            .unwrap_or_default()
            .contains("Пишется сам")
        {
            break;
        }
        assert!(std::time::Instant::now() < deadline, "not exported in time");
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    }
}

#[tokio::test]
async fn project_show_lists_linked_outcomes_actions_and_goals() {
    let h = start(true).await;
    let w = create(&h, json!({"name": "Отчёт", "template": "documents"}))
        .await
        .workspace;
    let p: ProjectDetail =
        ok(post(&h, "/v1/projects", json!({"outcome": "Сводка Q4"})).await).await;
    let pid = p.project.id.clone();
    ok::<TaskItem>(
        post(
            &h,
            "/v1/tasks",
            json!({"title": "Собрать PDF", "project_id": pid}),
        )
        .await,
    )
    .await;
    let g: Value = ok(post(
        &h,
        "/v1/goals",
        json!({"title": "Отчётность вовремя", "project_ids": [pid]}),
    )
    .await)
    .await;
    let t = h.create().await;
    ok::<Thread>(
        send(
            &h,
            reqwest::Method::PATCH,
            &format!("/v1/threads/{}", t.id),
            json!({"project_id": pid}),
        )
        .await,
    )
    .await;
    let l: Value = ok(send(
        &h,
        reqwest::Method::PUT,
        &format!("/v1/workspaces/{}/outcomes/{pid}", w.id),
        json!({}),
    )
    .await)
    .await;
    assert_eq!(l["linked"], true);
    let d = detail(&h, &w.id).await;
    assert_eq!(d.outcomes.len(), 1);
    assert_eq!(d.outcomes[0].project.outcome, "Сводка Q4");
    assert_eq!(d.outcomes[0].open_actions[0].title, "Собрать PDF");
    let gid = g["goal"]["id"]
        .as_str()
        .or(g["id"].as_str())
        .unwrap()
        .to_string();
    assert_eq!(d.goals.len(), 1, "{:?}", d.goals);
    assert_eq!(d.goals[0].id, gid);
    assert_eq!(d.threads.len(), 1);
    assert_eq!(d.threads[0].id, t.id);
    // unknown outcome
    let (s, _) = code(
        send(
            &h,
            reqwest::Method::PUT,
            &format!("/v1/workspaces/{}/outcomes/nope", w.id),
            json!({}),
        )
        .await,
    )
    .await;
    assert_eq!(s, 404);
    ok::<Value>(
        send(
            &h,
            reqwest::Method::DELETE,
            &format!("/v1/workspaces/{}/outcomes/{pid}", w.id),
            json!({}),
        )
        .await,
    )
    .await;
    let d = detail(&h, &w.id).await;
    assert!(d.outcomes.is_empty() && d.goals.is_empty() && d.threads.is_empty());
}

#[tokio::test]
async fn thread_picks_a_workspace_project() {
    let h = start(false).await;
    let w = create(&h, json!({"name": "Код", "template": "code"}))
        .await
        .workspace;
    let t = h.create().await;
    let th = link_thread(&h, &t.id, &w.id).await;
    assert_eq!(th.workspace_id.as_deref(), Some(w.id.as_str()));
    let l: lh_proto::ThreadList = ok(h.get("/v1/threads").send().await.unwrap()).await;
    let row = l.threads.iter().find(|x| x.id == t.id).unwrap();
    assert_eq!(row.workspace.as_deref(), Some("Код"));
    let th: Thread = ok(send(
        &h,
        reqwest::Method::PATCH,
        &format!("/v1/threads/{}", t.id),
        json!({"workspace_id": null}),
    )
    .await)
    .await;
    assert!(th.workspace_id.is_none() && th.workspace.is_none());
    let (s, c) = code(
        send(
            &h,
            reqwest::Method::PATCH,
            &format!("/v1/threads/{}", t.id),
            json!({"workspace_id": "nope"}),
        )
        .await,
    )
    .await;
    assert_eq!((s, c.as_str()), (400, "invalid_request"));
    // the picker lists projects first
    let s: lh_proto::ContextSearch =
        ok(h.get("/v1/composer/context?q=").send().await.unwrap()).await;
    assert_eq!(s.groups[0].id, "workspaces");
    assert_eq!(s.groups[0].title, "Проекты");
    assert_eq!(s.groups[0].items[0].title, "Код");
}

#[tokio::test]
async fn prompt_line_includes_the_workspace_project() {
    let h = start(true).await;
    let w = create(&h, json!({"name": "Отчёт", "template": "general"}))
        .await
        .workspace;
    std::fs::write(
        Path::new(&w.path).join("AGENTS.md"),
        "# Отчёт\n\nЦифры со ссылками на страницы.\n",
    )
    .unwrap();
    let p: ProjectDetail =
        ok(post(&h, "/v1/projects", json!({"outcome": "Сводка Q4"})).await).await;
    ok::<Value>(
        send(
            &h,
            reqwest::Method::PUT,
            &format!("/v1/workspaces/{}/outcomes/{}", w.id, p.project.id),
            json!({}),
        )
        .await,
    )
    .await;
    let t = h.create().await;
    ok::<Thread>(
        send(
            &h,
            reqwest::Method::PATCH,
            &format!("/v1/threads/{}", t.id),
            json!({"project_id": p.project.id}),
        )
        .await,
    )
    .await;
    h.say(&t.id, "что дальше?", Some(M)).await;
    let c = h.calls.next().await;
    let sys = c.req.system.clone().unwrap_or_default();
    assert!(sys.contains("Проект: Отчёт (папка: "), "{sys}");
    assert!(sys.contains(&w.path), "{sys}");
    assert!(sys.contains(&w.memory_scope), "{sys}");
    assert!(sys.contains("Цифры со ссылками на страницы"), "{sys}");
    assert!(sys.contains("Результат: Сводка Q4"), "{sys}");
    c.answer(&["ok"]);
    h.wait_until(&t.id, is_end).await;
}
