//! Skills over HTTP and in the agent loop (spec: skills-registry; change add-skills-registry).

use crate::common;

use std::path::{Path, PathBuf};

use common::{Harness, is_end};
use lh_proto::skills::{ImportReport, SkillDetail, SkillList, SkillRemoved};
use lh_proto::workspaces::CreatedWorkspace;
use serde_json::{Value, json};

const M: &str = "fake/m";

async fn start() -> Harness {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let home = std::fs::canonicalize(dir.path()).unwrap();
    std::fs::create_dir_all(home.join("config")).unwrap();
    std::fs::write(
        home.join("config/settings.yaml"),
        format!(
            "memory:\n  engine: sqlite\n  extract: false\ndefault_model: fake/m\nprojects:\n  root: \"{}\"\n",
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

fn skill(dir: &Path, name: &str, desc: &str, body: &str) {
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(
        dir.join("SKILL.md"),
        format!("---\nname: {name}\ndescription: {desc}\n---\n{body}\n"),
    )
    .unwrap();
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
    let e: lh_proto::ApiError = serde_json::from_str(&t).unwrap_or_else(|e| panic!("{e}: {t}"));
    (s, e.error.code)
}

async fn import(h: &Harness, body: Value) -> reqwest::Response {
    h.post("/v1/skills").json(&body).send().await.unwrap()
}

/// Scenario: Import skills from a folder of another agent; list, show, conflict, force, remove.
#[tokio::test]
async fn import_list_show_and_remove_through_the_api() {
    let h = start().await;
    let src = home(&h).join("claude-skills");
    skill(
        &src.join("pdf"),
        "pdf",
        "Work with PDF files.",
        "# PDF\nUse pdftotext.",
    );
    std::fs::create_dir_all(src.join("pdf/scripts")).unwrap();
    std::fs::write(src.join("pdf/scripts/x.sh"), "echo").unwrap();
    skill(
        &src.join("notes/weekly"),
        "weekly",
        "Weekly review.",
        "Steps.",
    );
    std::fs::create_dir_all(src.join("broken")).unwrap();
    std::fs::write(src.join("broken/SKILL.md"), "no frontmatter").unwrap();

    let r = import(&h, json!({"source": src.display().to_string()})).await;
    assert_eq!(r.status().as_u16(), 201);
    let rep: ImportReport = ok(r).await;
    let names: Vec<_> = rep.installed.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, vec!["weekly", "pdf"]);
    assert_eq!(rep.skipped.len(), 1);
    assert_eq!(rep.skipped[0].path, "broken");

    let l: SkillList = ok(h.get("/v1/skills").send().await.unwrap()).await;
    let names: Vec<_> = l.skills.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, vec!["pdf", "weekly"]);
    assert!(l.skills[0].has_scripts && !l.skills[1].has_scripts);
    assert_eq!(l.skills[0].scope, "user");
    assert_eq!(l.skills[0].origin.as_ref().unwrap().kind, "folder");
    assert!(l.sources.iter().any(|s| s.id == "claude"));
    assert!(
        l.sources
            .iter()
            .any(|s| s.id.contains("little-helper-skills"))
    );
    // installed into the data dir
    assert!(h.data().join("skills/pdf/SKILL.md").is_file());

    let d: SkillDetail = ok(h.get("/v1/skills/pdf").send().await.unwrap()).await;
    assert!(d.body.contains("pdftotext"));
    assert_eq!(d.file_list, vec!["SKILL.md", "scripts/x.sh"]);

    // conflict without force, replaced with force
    let rep: ImportReport = ok(import(
        &h,
        json!({"source": src.display().to_string(), "only": ["pdf"]}),
    )
    .await)
    .await;
    assert!(rep.installed.is_empty());
    assert!(
        rep.skipped
            .iter()
            .any(|p| p.name.as_deref() == Some("pdf") && p.reason.contains("already installed")),
        "{rep:?}"
    );
    skill(
        &src.join("pdf"),
        "pdf",
        "Work with PDF files v2.",
        "# PDF 2",
    );
    let rep: ImportReport = ok(import(
        &h,
        json!({"source": src.display().to_string(), "only": ["pdf"], "force": true}),
    )
    .await)
    .await;
    assert_eq!(rep.installed[0].description, "Work with PDF files v2.");

    let rm: SkillRemoved = ok(h
        .http
        .delete(h.url("/v1/skills/pdf"))
        .bearer_auth(&h.token)
        .send()
        .await
        .unwrap())
    .await;
    assert_eq!(rm.name, "pdf");
    assert!(!h.data().join("skills/pdf").exists());
    assert_eq!(
        code(h.get("/v1/skills/pdf").send().await.unwrap()).await,
        (404, "not_found".into())
    );
    assert_eq!(
        code(import(&h, json!({"source": "relative/dir"})).await).await,
        (400, "invalid_request".into())
    );
    assert_eq!(
        code(import(&h, json!({"source": "/no/such/folder"})).await).await,
        (404, "not_found".into())
    );
}

/// Scenario: The model sees skill names and loads a skill with skill_read.
#[tokio::test]
async fn skills_in_the_system_prompt_and_skill_read() {
    let h = start().await;
    skill(
        &h.data().join("skills/coach"),
        "coach",
        "Weekly review coaching.",
        "Ask three questions. See references/q.md.",
    );
    std::fs::create_dir_all(h.data().join("skills/coach/references")).unwrap();
    std::fs::write(h.data().join("skills/coach/references/q.md"), "Q1? Q2? Q3?").unwrap();
    let t = h.create().await;
    h.say(&t.id, "проведи обзор недели", Some(M)).await;
    let c = h.calls.next().await;
    let sys = c.req.system.clone().unwrap_or_default();
    assert!(sys.contains("- coach: Weekly review coaching."), "{sys}");
    assert!(c.req.tools.iter().any(|t| t.name == "skill_read"));
    c.call_tools(&[
        ("c1", "skill_read", json!({"name": "coach"})),
        (
            "c2",
            "skill_read",
            json!({"name": "coach", "file": "references/q.md"}),
        ),
        (
            "c3",
            "skill_read",
            json!({"name": "coach", "file": "../../lh.db"}),
        ),
        ("c4", "skill_read", json!({"name": "nope"})),
    ]);
    let c = h.calls.next().await;
    let (r1, e1) = c.result("c1");
    assert!(
        !e1 && r1.contains("Ask three questions") && r1.contains("references/q.md"),
        "{r1}"
    );
    let (r2, e2) = c.result("c2");
    assert!(!e2 && r2.contains("Q1?"), "{r2}");
    assert!(c.result("c3").1);
    let (r4, e4) = c.result("c4");
    assert!(e4 && r4.contains("no skill `nope`"), "{r4}");
    c.answer(&["готово"]);
    h.wait_until(&t.id, is_end).await;
}

/// Scenario: A project skill wins inside its project.
#[tokio::test]
async fn project_skill_overrides_the_installed_one_in_its_project() {
    let h = start().await;
    skill(
        &h.data().join("skills/style"),
        "style",
        "User style.",
        "user body",
    );
    let r = h
        .post("/v1/workspaces")
        .json(&json!({"name": "Сайт", "template": "general"}))
        .send()
        .await
        .unwrap();
    let w: CreatedWorkspace = ok(r).await;
    let p = PathBuf::from(&w.workspace.path);
    skill(
        &p.join(".lh/skills/style"),
        "style",
        "Project style.",
        "project body",
    );

    let l: SkillList = ok(h
        .get(&format!("/v1/skills?workspace={}", w.workspace.id))
        .send()
        .await
        .unwrap())
    .await;
    assert_eq!(l.skills.len(), 1);
    assert_eq!(
        (l.skills[0].scope.as_str(), l.skills[0].description.as_str()),
        ("project", "Project style.")
    );
    let l: SkillList = ok(h.get("/v1/skills").send().await.unwrap()).await;
    assert_eq!(l.skills[0].scope, "user");

    let t = h.create().await;
    let _: lh_proto::Thread = ok(h
        .http
        .patch(h.url(&format!("/v1/threads/{}", t.id)))
        .bearer_auth(&h.token)
        .json(&json!({"workspace_id": w.workspace.id}))
        .send()
        .await
        .unwrap())
    .await;
    h.say(&t.id, "как оформить?", Some(M)).await;
    let c = h.calls.next().await;
    let sys = c.req.system.clone().unwrap_or_default();
    assert!(
        sys.contains("- style: Project style.") && !sys.contains("User style"),
        "{sys}"
    );
    c.call_tools(&[("c1", "skill_read", json!({"name": "style"}))]);
    let c = h.calls.next().await;
    assert!(c.result("c1").0.contains("project body"));
    c.answer(&["ok"]);
    h.wait_until(&t.id, is_end).await;
}
