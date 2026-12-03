//! cli-clarify scenarios: `lh inbox clarify|accept|reject` against an in-process daemon over a
//! temp `LH_HOME`, with a scripted model (no real model calls).

use std::sync::Arc;

use assert_cmd::Command;
use futures::StreamExt;
use futures::stream::BoxStream;
use lh_models::{ChatRequest, Event, Part, Role, StopReason};
use lh_proto::{ClarifyBatch, InboxItem, TaskItem};
use predicates::str::contains;

/// Answers clarify requests: an action with the item text as the next action, context
/// `@телефон`, 10 minutes; the due phrase «в 7» when the text has it.
struct ScriptModel;

fn item_text(req: &ChatRequest) -> String {
    let user: String = req
        .messages
        .iter()
        .filter(|m| m.role == Role::User)
        .flat_map(|m| &m.parts)
        .filter_map(|p| match p {
            Part::Text(t) => Some(t.as_str()),
            _ => None,
        })
        .collect();
    user.split_once("<<<ITEM\n")
        .and_then(|(_, rest)| rest.split_once("\nITEM>>>"))
        .map(|(t, _)| t.to_string())
        .unwrap_or_default()
}

impl lhd::ModelClient for ScriptModel {
    fn stream(&self, req: ChatRequest) -> BoxStream<'static, Event> {
        let text = item_text(&req);
        let due = text.contains("в 7").then_some("в 7");
        // «a, b»: one part per comma-separated fragment (add-clarify-split)
        if text.contains(", ") {
            let parts: Vec<serde_json::Value> = text
                .split(", ")
                .map(|t| {
                    serde_json::json!({
                        "text": t, "kind": "action", "next_action": format!("Сделать: {t}"),
                        "project": null, "context": "@телефон", "due_phrase": null,
                        "waiting_on": null, "energy": "low", "estimate_min": 10, "reason": null,
                    })
                })
                .collect();
            let answer = serde_json::json!({ "parts": parts }).to_string();
            return futures::stream::iter([
                Event::TextDelta(answer),
                Event::Done(StopReason::EndTurn),
            ])
            .boxed();
        }
        let answer = serde_json::json!({
            "kind": "action", "next_action": format!("Сделать: {text}"), "project": null,
            "context": "@телефон", "due_phrase": due, "waiting_on": null, "energy": "low",
            "estimate_min": 10, "reason": "одно действие",
        })
        .to_string();
        futures::stream::iter([Event::TextDelta(answer), Event::Done(StopReason::EndTurn)]).boxed()
    }
}

struct Env {
    _rt: tokio::runtime::Runtime,
    _daemon: lhd::Daemon,
    url: String,
    home: tempfile::TempDir,
}

impl Env {
    fn start(module_on: bool) -> Env {
        let home = tempfile::tempdir().unwrap();
        let rt = tokio::runtime::Runtime::new().unwrap();
        let config = home.path().join("config");
        std::fs::create_dir_all(&config).unwrap();
        let mut yaml =
            "memory:\n  engine: sqlite\ntime:\n  tz: Europe/Moscow\ndefault_model: fake/m\n"
                .to_string();
        if module_on {
            yaml.push_str("modules:\n  productivity:\n    enabled: true\n");
        }
        std::fs::write(config.join("settings.yaml"), yaml).unwrap();
        let (daemon, addr) = rt.block_on(async {
            let d = lhd::Daemon::open(lhd::Options::new(
                home.path().join("data"),
                config.clone(),
                Arc::new(ScriptModel),
            ))
            .unwrap();
            let l = lhd::bind("127.0.0.1:0".parse().unwrap()).await.unwrap();
            let a = l.local_addr().unwrap();
            tokio::spawn(lhd::serve(l, d.router(), std::future::pending()));
            (d, a)
        });
        Env {
            _rt: rt,
            _daemon: daemon,
            url: format!("http://{addr}"),
            home,
        }
    }

    fn lh(&self) -> Command {
        let mut c = Command::cargo_bin("lh").unwrap();
        c.env("LH_HOME", self.home.path())
            .env("LH_SECRET_STORE", "memory")
            .env("LH_DAEMON", &self.url)
            .env_remove(lh_proto::API_TOKEN_ENV)
            .env_remove("XDG_CONFIG_HOME");
        c
    }

    fn capture(&self, text: &str) -> InboxItem {
        let out = self
            .lh()
            .args(["capture", text, "--json"])
            .assert()
            .success();
        serde_json::from_slice(&out.get_output().stdout).unwrap()
    }

    fn inbox(&self) -> Vec<InboxItem> {
        let out = self
            .lh()
            .args(["inbox", "list", "--json"])
            .assert()
            .success();
        serde_json::from_slice(&out.get_output().stdout).unwrap()
    }

    fn tasks(&self) -> Vec<TaskItem> {
        let (d, rt) = (&self._daemon, &self._rt);
        rt.block_on(d.clarify().tasks("all")).unwrap()
    }
}

/// cli-clarify "Accept interactively".
#[test]
fn accept_interactively() {
    let e = Env::start(true);
    e.capture("позвонить Олегу");
    e.lh()
        .args(["inbox", "clarify"])
        .write_stdin("a\n")
        .assert()
        .success()
        .stdout(contains("kind: action"))
        .stdout(contains("next action: Сделать: позвонить Олегу"))
        .stdout(contains("context: @телефон"))
        .stdout(contains("→ next «Сделать: позвонить Олегу»"))
        .stdout(contains("Accepted 1"));
    assert!(e.inbox().is_empty());
    let t = e.tasks();
    assert_eq!(t.len(), 1);
    assert_eq!(t[0].status, "next");
}

/// cli-clarify "Edit interactively".
#[test]
fn edit_interactively() {
    let e = Env::start(true);
    e.capture("разобрать гардероб");
    // kind, next action, project, context, due, waiting on, energy, estimate
    e.lh()
        .args(["inbox", "clarify"])
        .write_stdin("e\n\n\n\n@дом\n\n\n\n\n")
        .assert()
        .success()
        .stdout(contains("Accepted 1"));
    let t = e.tasks();
    assert_eq!(t.len(), 1);
    assert_eq!(t[0].contexts, ["@дом"]);
    assert_eq!(t[0].estimate_min, Some(10));
}

/// cli-clarify "Reject and skip".
#[test]
fn reject_and_skip() {
    let e = Env::start(true);
    e.capture("первое");
    e.capture("второе");
    e.lh()
        .args(["inbox", "clarify"])
        .write_stdin("r\ns\n")
        .assert()
        .success()
        .stdout(contains("rejected"))
        .stdout(contains("rejected 1, skipped 1"));
    assert_eq!(e.inbox().len(), 2);
    assert!(e.tasks().is_empty());
}

/// cli-clarify "JSON cards".
#[test]
fn json_cards() {
    let e = Env::start(true);
    e.capture("первое");
    e.capture("второе");
    let out = e
        .lh()
        .args(["inbox", "clarify", "--json"])
        .assert()
        .success();
    let b: ClarifyBatch = serde_json::from_slice(&out.get_output().stdout).unwrap();
    assert_eq!(b.cards.len(), 2);
    assert!(b.errors.is_empty());
    assert_eq!(e.inbox().len(), 2);
    assert!(e.tasks().is_empty());
}

/// cli-clarify "Accept with an edit from the command line".
#[test]
fn accept_with_an_edit_from_the_command_line() {
    let e = Env::start(true);
    let it = e.capture("починить кран");
    e.lh()
        .args(["inbox", "clarify", "--json", &it.id])
        .assert()
        .success();
    e.lh()
        .args([
            "inbox",
            "accept",
            &it.id,
            "--context",
            "@дом",
            "--due",
            "2026-12-10",
        ])
        .assert()
        .success()
        .stdout(contains("→ next"));
    let t = e.tasks();
    assert_eq!(t[0].contexts, ["@дом"]);
    assert_eq!(
        t[0].due.as_ref().unwrap().value.as_deref(),
        Some("2026-12-10")
    );
    // reject on a processed item fails
    e.lh().args(["inbox", "reject", &it.id]).assert().code(1);
}

/// cli-clarify "Remember on an ambiguity without a rule": the item is accepted with the
/// chosen date and the CLI warns that no rule was saved.
#[test]
fn remember_on_an_ambiguity_without_a_rule() {
    let e = Env::start(true);
    let it = e.capture("позвонить Олегу в 7");
    let out = e
        .lh()
        .args(["inbox", "clarify", "--json", &it.id])
        .assert()
        .success();
    let b: ClarifyBatch = serde_json::from_slice(&out.get_output().stdout).unwrap();
    let due = b.cards[0].suggestion.fields.due.clone().expect("due");
    assert!(due.candidates.len() >= 2, "{due:?}");
    let chosen = due.candidates[0].clone();
    e.lh()
        .args([
            "inbox",
            "accept",
            &it.id,
            "--due",
            &chosen,
            "--remember-rule",
        ])
        .assert()
        .success()
        .stdout(contains("→ next"))
        .stderr(contains("warning: no rule was saved"));
    let t = e.tasks();
    assert_eq!(
        t[0].due.as_ref().unwrap().value.as_deref(),
        Some(chosen.as_str())
    );
}

/// cli-clarify "Module off".
#[test]
fn module_off() {
    let e = Env::start(false);
    let it = e.capture("купить хлеб");
    e.lh()
        .args(["inbox", "clarify"])
        .write_stdin("a\n")
        .assert()
        .code(1)
        .stderr(contains("lh module enable productivity"));
    e.lh()
        .args(["inbox", "accept", &it.id, "--kind", "action"])
        .assert()
        .code(1)
        .stderr(contains("module_disabled"));
    assert_eq!(e.inbox().len(), 1);
}

/// cli-clarify "Multi-part card from the command line".
#[test]
fn multi_part_card_from_the_command_line() {
    let e = Env::start(true);
    let it = e.capture("купить подарок маме, позвонить Олегу");
    let out = e
        .lh()
        .args(["inbox", "clarify", "--json", &it.id])
        .assert()
        .success();
    let b: ClarifyBatch = serde_json::from_slice(&out.get_output().stdout).unwrap();
    assert_eq!(b.cards[0].suggestion.parts.len(), 2);
    e.lh()
        .args(["inbox", "reject", &it.id, "--part", "1"])
        .assert()
        .success()
        .stdout(contains("Rejected part 1"));
    assert_eq!(e.inbox().len(), 1, "the item stays until accepted");
    e.lh()
        .args([
            "inbox",
            "accept",
            &it.id,
            "--part",
            "1",
            "--context",
            "@дом",
        ])
        .assert()
        .success()
        .stdout(contains("«Сделать: позвонить Олегу»"));
    let t = e.tasks();
    assert_eq!(t.len(), 1);
    assert_eq!(t[0].contexts, ["@дом"]);
    assert!(e.inbox().is_empty());
}

/// Interactive: every part is shown and `a` creates all of them.
#[test]
fn interactive_split_card_accepts_all_parts() {
    let e = Env::start(true);
    e.capture("купить подарок маме, позвонить Олегу");
    e.lh()
        .args(["inbox", "clarify"])
        .write_stdin("a\n")
        .assert()
        .success()
        .stdout(contains("part 1 «купить подарок маме»"))
        .stdout(contains("part 2 «позвонить Олегу»"))
        .stdout(contains("«Сделать: позвонить Олегу»"));
    assert_eq!(e.tasks().len(), 2);
    assert!(e.inbox().is_empty());
}
