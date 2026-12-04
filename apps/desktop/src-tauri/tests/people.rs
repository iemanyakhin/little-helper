//! desktop-people scenarios on the Rust side: the «Люди» commands against an in-process `lhd`
//! over temp dirs (change add-people-v0). Capture needs a model and is covered by lhd's tests.

use std::path::Path;
use std::sync::Arc;

use lh_desktop::core::{Core, ServiceFactory};
use lh_platform::paths::Paths;
use lh_proto::people::{AliasChange, NewInteraction, NewPerson, PersonNote, PersonPatch};

fn lh_paths(home: &Path) -> Paths {
    let (data, config) = lhd::testing::dirs(home);
    Paths {
        data,
        config,
        cache: home.join("cache"),
        logs: home.join("logs"),
    }
}

fn person(name: &str, aliases: &[&str]) -> NewPerson {
    NewPerson {
        name: name.into(),
        aliases: aliases.iter().map(|s| s.to_string()).collect(),
        ..NewPerson::default()
    }
}

/// desktop-people «People list», «Person page», «Merge and split», «Add note and interaction»
/// through the commands.
#[tokio::test(flavor = "multi_thread")]
async fn people_commands_against_the_daemon() {
    let home = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(home.path()).unwrap();
    let d = lhd::testing::spawn(&root, "127.0.0.1:0".parse().unwrap())
        .await
        .unwrap();
    let factory: ServiceFactory = Arc::new(|| panic!("no service install in this test"));
    let core = Core::new(&d.base(), &lh_paths(&root), None, factory, vec![]);

    // create and list
    let ivan = core
        .person_create(&person("Иван Петров", &["Ваня"]))
        .await
        .unwrap();
    assert!(ivan.person.private, "persons are private by default");
    assert_eq!(ivan.person.contact_count, 0);
    let ivan2 = core
        .person_create(&person("Иван Сидоров", &[]))
        .await
        .unwrap();
    let list = core.people_list(None, None).await.unwrap();
    assert_eq!(list.people.len(), 2);
    let found = core
        .people_list(Some("person".into()), Some("Ваня".into()))
        .await
        .unwrap();
    assert_eq!(found.people.len(), 1);
    assert_eq!(found.people[0].id, ivan.person.id);
    assert_eq!(
        core.person_create(&person("  ", &[]))
            .await
            .unwrap_err()
            .code,
        "invalid_request"
    );

    // person page by id and by name
    let id = ivan.person.id.clone();
    assert_eq!(core.person_get("Ваня").await.unwrap().person.id, id);
    assert_eq!(
        core.person_get("нет-такого").await.unwrap_err().code,
        "not_found"
    );

    // private toggle, names and emails
    let p = core
        .person_update(
            &id,
            &PersonPatch {
                private: Some(false),
                ..PersonPatch::default()
            },
        )
        .await
        .unwrap();
    assert!(!p.person.private);
    let p = core
        .person_aliases(
            &id,
            &AliasChange {
                add: vec!["Иван Сергеевич".into()],
                remove: vec!["Ваня".into()],
                add_emails: vec!["ivan@example.com".into()],
                ..AliasChange::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(p.person.aliases, vec!["Иван Сергеевич".to_string()]);
    assert_eq!(p.emails, vec!["ivan@example.com".to_string()]);

    // note and interaction
    let fact = core
        .person_note(
            &id,
            &PersonNote {
                text: "Любит горы".into(),
                private: None,
            },
        )
        .await
        .unwrap();
    assert!(fact.private, "a note is private unless asked");
    let i = core
        .interaction_add(&NewInteraction {
            kind: Some("meeting".into()),
            people: vec![id.clone()],
            when: Some("вчера".into()),
            note: "Кофе".into(),
            ..NewInteraction::default()
        })
        .await
        .unwrap();
    assert_eq!(i.kind, "meeting");
    let p = core.person_get(&id).await.unwrap();
    assert_eq!(p.person.contact_count, 1);
    assert_eq!(p.person.days_since_contact, Some(1));
    assert!(p.facts.iter().any(|f| f.text == "Любит горы"));
    assert_eq!(p.interactions.len(), 1);
    core.interaction_delete(&i.id).await.unwrap();
    assert!(core.person_get(&id).await.unwrap().interactions.is_empty());

    // merge and split
    let merged = core.person_merge(&id, &ivan2.person.id).await.unwrap();
    assert_eq!(merged.merged.len(), 1);
    assert!(merged.person.aliases.iter().any(|a| a == "Иван Сидоров"));
    assert_eq!(core.people_list(None, None).await.unwrap().people.len(), 1);
    let split = core.person_split(&ivan2.person.id).await.unwrap();
    assert_eq!(split.person.id, ivan2.person.id);
    assert!(core.person_get(&id).await.unwrap().merged.is_empty());

    // delete with undo (change people-delete)
    let d = core.person_delete(&ivan2.person.id, false).await.unwrap();
    assert!(d.restore_until.is_some());
    assert_eq!(
        core.person_get(&ivan2.person.id).await.unwrap_err().code,
        "not_found"
    );
    let back = core.person_restore(&ivan2.person.id).await.unwrap();
    assert_eq!(back.person.id, ivan2.person.id);

    // proposals: none pending; an unknown one is not found
    assert!(core.people_proposals().await.unwrap().proposals.is_empty());
    assert_eq!(
        core.people_proposal_reject("nope").await.unwrap_err().code,
        "not_found"
    );
    assert_eq!(
        core.people_capture(" ").await.unwrap_err().code,
        "invalid_request"
    );
}
