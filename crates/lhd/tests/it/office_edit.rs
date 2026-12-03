//! `office_edit` through the agent (specs: office-edit, office-preview; changes
//! add-office-edit-xlsx, add-office-edit-docx, add-office-edit-pptx, add-office-preview).

use crate::common;

use std::path::PathBuf;
use std::sync::Arc;

use common::{Harness, is_end};
use lh_platform::paths::Paths;
use lh_proto::EventKind;
use lhd::tools::ToolEnv;
use serde_json::json;

const M: &str = "fake/m";

/// A daemon whose only file root is `<home>/Projects` (holding the fixtures).
async fn start() -> (Harness, PathBuf) {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let home = std::fs::canonicalize(dir.path()).unwrap();
    let root = home.join("Projects");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::create_dir_all(home.join("config")).unwrap();
    std::fs::write(
        home.join("config/settings.yaml"),
        format!(
            "memory:\n  engine: sqlite\n  extract: false\ndefault_model: fake/m\ntools:\n  fs:\n    roots: [\"{}\"]\n",
            root.display()
        ),
    )
    .unwrap();
    lh_office::fixtures_rich::xlsx_budget(&root.join("Бюджет.xlsx")).unwrap();
    lh_office::fixtures_rich::docx_report(&root.join("Отчёт.docx")).unwrap();
    lh_office::fixtures_rich::pptx_deck(&root.join("Квартал.pptx")).unwrap();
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
    let h = common::start_opts(dir, common::test_tools, model, calls, move |o| {
        o.with_fs_env(env)
    })
    .await;
    (h, root)
}

fn details_of(evs: &[lh_proto::ThreadEvent], call: &str) -> Option<String> {
    evs.iter().find_map(|e| match &e.kind {
        EventKind::ApprovalRequested {
            call_id, details, ..
        } if call_id == call => details.clone(),
        _ => None,
    })
}

fn asked(evs: &[lh_proto::ThreadEvent]) -> bool {
    evs.iter()
        .any(|e| matches!(e.kind, EventKind::ApprovalRequested { .. }))
}

fn versions(root: &std::path::Path) -> usize {
    std::fs::read_dir(root.parent().unwrap().join("data/office/versions"))
        .map(|d| d.count())
        .unwrap_or(0)
}

#[tokio::test]
async fn approval_card_shows_the_cell_diff_and_apply_keeps_a_version() {
    let (h, root) = start().await;
    let file = root.join("Бюджет.xlsx");
    let original = std::fs::read(&file).unwrap();
    let t = h.create().await;
    h.say(&t.id, "поставь связь 1800", Some(M)).await;
    h.calls.next().await.call_tools(&[(
        "e1",
        "office_edit",
        json!({"path": "Бюджет.xlsx", "ops": [
            {"op": "set_cell", "cell": "Бюджет!C4", "value": 1800},
            {"op": "set_formula", "cell": "Итоги!B2", "formula": "=Бюджет!C7/2"}
        ]}),
    )]);
    let evs = h
        .wait_event(&t.id, |k| k.type_name() == "approval_requested")
        .await;
    let d = details_of(&evs, "e1").expect("details");
    let lines: Vec<&str> = d.lines().collect();
    assert_eq!(
        lines[0],
        format!("office diff: {} · 2 change(s)", file.display())
    );
    assert_eq!(lines[1], "Бюджет!C4\t1500\t1800");
    assert_eq!(lines[2], "Итоги!B2\t\t=Бюджет!C7/2");
    assert_eq!(
        std::fs::read(&file).unwrap(),
        original,
        "nothing written before approval"
    );
    assert_eq!(h.approve(&t.id, "e1", "allow").await, 200);
    let c = h.calls.next().await;
    let (out, err) = c.result("e1");
    assert!(!err, "{out}");
    assert!(out.contains("2 change(s): Бюджет!C4, Итоги!B2"), "{out}");
    assert!(out.contains("lh office undo "), "{out}");
    c.answer(&["Готово."]);
    h.wait_until(&t.id, is_end).await;
    assert_ne!(std::fs::read(&file).unwrap(), original);
    assert_eq!(versions(&root), 1);
    let store = lh_office::edit::Versions::new(root.parent().unwrap().join("data/office/versions"));
    let v = store.last_for(&file).unwrap();
    assert_eq!(std::fs::read(&v.saved).unwrap(), original);
    store.undo(&v.id, false).unwrap();
    assert_eq!(std::fs::read(&file).unwrap(), original);
}

#[tokio::test]
async fn invalid_edit_fails_without_asking() {
    let (h, root) = start().await;
    let t = h.create().await;
    h.say(&t.id, "правка", Some(M)).await;
    h.calls.next().await.call_tools(&[
        (
            "a",
            "office_edit",
            json!({"path": "Бюджет.xlsx", "ops": [{"op": "set_cell", "cell": "Нет!A1", "value": 1}]}),
        ),
        (
            "b",
            "office_edit",
            json!({"path": "Отчёт.docx", "ops": [{"op": "set_cell", "cell": "A1", "value": 1}]}),
        ),
        (
            "c",
            "office_edit",
            json!({"path": "/etc/hosts", "ops": [{"op": "set_cell", "cell": "A1", "value": 1}]}),
        ),
    ]);
    let c = h.calls.next().await;
    let (a, ea) = c.result("a");
    assert!(ea && a.contains("no sheet «Нет»"), "{a}");
    let (b, eb) = c.result("b");
    assert!(eb && b.contains("does not apply to docx"), "{b}");
    let (x, ex) = c.result("c");
    assert!(ex, "{x}");
    c.answer(&["Не получилось."]);
    let evs = h.wait_until(&t.id, is_end).await;
    assert!(!asked(&evs), "invalid edits never reach the user");
    assert_eq!(versions(&root), 0);
}

#[tokio::test]
async fn docx_and_pptx_edits_through_the_agent() {
    let (h, root) = start().await;
    let t = h.create().await;
    h.say(&t.id, "обнови отчёт и слайды", Some(M)).await;
    h.calls.next().await.call_tools(&[
        (
            "d",
            "office_edit",
            json!({"path": "Отчёт.docx", "ops": [
                {"op": "replace_text", "find": "ноябрь", "replace": "декабрь", "paragraph": 2},
                {"op": "table_cell", "table": 1, "row": 2, "col": 2, "text": "5 600 000"}
            ]}),
        ),
        (
            "p",
            "office_edit",
            json!({"path": "Квартал.pptx", "ops": [
                {"op": "replace_text", "find": "5,4", "replace": "5,6", "slide": 1}
            ]}),
        ),
    ]);
    let evs = h
        .wait_event(
            &t.id,
            |k| matches!(k, EventKind::ApprovalRequested { call_id, .. } if call_id == "d"),
        )
        .await;
    let d = details_of(&evs, "d").unwrap();
    assert!(
        d.contains("paragraph 2\tВыручка за ноябрь выросла на 12% к октябрю.\tВыручка за декабрь выросла на 12% к октябрю."),
        "{d}"
    );
    assert!(
        d.contains("table 1 row 2 col 2\t5 400 000\t5 600 000"),
        "{d}"
    );
    assert_eq!(h.approve(&t.id, "d", "allow").await, 200);
    let evs = h
        .wait_event(
            &t.id,
            |k| matches!(k, EventKind::ApprovalRequested { call_id, .. } if call_id == "p"),
        )
        .await;
    let p = details_of(&evs, "p").unwrap();
    assert!(
        p.contains("slide 1 › Содержимое\tВыручка: 5,4 млн ₽\tВыручка: 5,6 млн ₽"),
        "{p}"
    );
    assert_eq!(h.approve(&t.id, "p", "deny").await, 200);
    let c = h.calls.next().await;
    assert!(!c.result("d").1);
    assert!(c.result("p").1, "denied");
    c.answer(&["Отчёт обновлён, слайды не трогал."]);
    h.wait_until(&t.id, is_end).await;
    assert_eq!(versions(&root), 1);
    let doc = lh_office::read(&root.join("Отчёт.docx"), &Default::default()).unwrap();
    assert!(doc.blocks.iter().any(|b| b.text == "Выручка | 5 600 000"));
}

#[tokio::test]
async fn file_changed_after_the_diff_is_not_overwritten() {
    let (h, root) = start().await;
    let file = root.join("Отчёт.docx");
    let t = h.create().await;
    h.say(&t.id, "правка", Some(M)).await;
    h.calls.next().await.call_tools(&[(
        "e",
        "office_edit",
        json!({"path": "Отчёт.docx", "ops": [{"op": "replace_text", "find": "Итоги", "replace": "Сводка"}]}),
    )]);
    h.wait_event(&t.id, |k| k.type_name() == "approval_requested")
        .await;
    // the user saves the document in Word while the card waits
    lh_office::fixtures_rich::docx_report(&root.join("other.docx")).unwrap();
    let mut changed = std::fs::read(root.join("other.docx")).unwrap();
    changed.extend_from_slice(b"  ");
    std::fs::write(&file, &changed).unwrap();
    assert_eq!(h.approve(&t.id, "e", "allow").await, 200);
    let c = h.calls.next().await;
    let (out, err) = c.result("e");
    assert!(
        err && out.contains("changed after the diff was shown"),
        "{out}"
    );
    c.answer(&["Файл изменился, перечитаю."]);
    h.wait_until(&t.id, is_end).await;
    assert_eq!(std::fs::read(&file).unwrap(), changed);
    assert_eq!(versions(&root), 0);
}

/// office-edit "Office edit undone from the chat" (change undoable-actions).
#[tokio::test]
async fn office_edit_undone_from_the_chat() {
    let (h, root) = start().await;
    let file = root.join("Бюджет.xlsx");
    let original = std::fs::read(&file).unwrap();
    let t = h.create().await;
    h.say(&t.id, "поставь связь 1800", Some(M)).await;
    h.calls.next().await.call_tools(&[(
        "e1",
        "office_edit",
        json!({"path": "Бюджет.xlsx", "ops": [{"op": "set_cell", "cell": "Бюджет!C4", "value": 1800}]}),
    )]);
    h.wait_event(&t.id, |k| k.type_name() == "approval_requested")
        .await;
    assert_eq!(h.approve(&t.id, "e1", "allow").await, 200);
    h.calls.next().await.answer(&["Готово."]);
    let evs = h.wait_until(&t.id, is_end).await;
    let undo_id = evs
        .iter()
        .find_map(|e| match &e.kind {
            lh_proto::EventKind::ActionDone {
                summary, undo_id, ..
            } => {
                assert_eq!(summary, "Изменил документ Бюджет.xlsx");
                undo_id.clone()
            }
            _ => None,
        })
        .expect("action_done with undo");
    assert_ne!(std::fs::read(&file).unwrap(), original);
    let r = h.post(&format!("/v1/undo/{undo_id}")).send().await.unwrap();
    assert_eq!(r.status(), 200);
    assert_eq!(std::fs::read(&file).unwrap(), original);
    // the version is marked undone: a second undo of it is refused
    let r = h.post(&format!("/v1/undo/{undo_id}")).send().await.unwrap();
    assert_eq!(r.status(), 409);
}
