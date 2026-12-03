//! The storage contract suite (spec: memory-graph-store, "Same behavior on both engines").
//! Every engine runs [`run_all`] with a function that opens it in a given directory.

use std::path::Path;

use crate::people::{
    Directory, Entity, EntityKind, Interaction, InteractionKind, InteractionSource, Resolution,
};
use crate::{Error, Filter, Kind, MemoryGraph, NewFact, Source};

/// Opens an engine whose files live in `dir` (the same `dir` reopens the same store).
pub type Open<'a> = &'a dyn Fn(&Path) -> crate::Result<Box<dyn MemoryGraph>>;

const T1: &str = "2026-01-10T09:00:00.000000Z";
const T2: &str = "2026-02-10T09:00:00.000000Z";
const T3: &str = "2026-03-10T09:00:00.000000Z";
const BEFORE: &str = "2026-01-01T00:00:00.000000Z";
const BETWEEN: &str = "2026-01-20T00:00:00.000000Z";

/// Run every contract test, each on a fresh store.
pub fn run_all(open: Open<'_>) {
    type Test = fn(Open<'_>, &Path);
    let tests: &[(&str, Test)] = &[
        ("add_and_get", add_and_get),
        ("list_filters", list_filters),
        ("supersede_and_history", supersede_and_history),
        ("project_scopes", project_scopes),
        ("as_of", as_of),
        ("end_keeps_history", end_keeps_history),
        ("erase_removes_chain", erase_removes_chain),
        ("only_current_can_change", only_current_can_change),
        ("flags_in_place", flags_in_place),
        ("about_entity", about_entity),
        ("survives_reopen", survives_reopen),
        ("second_open_is_locked", second_open_is_locked),
        ("import_keeps_everything", import_keeps_everything),
        ("people_entities_round_trip", people_entities_round_trip),
        ("people_aliases_resolve", people_aliases_resolve),
        (
            "people_merge_split_survive_reopen",
            people_merge_split_survive_reopen,
        ),
        ("people_interactions", people_interactions),
    ];
    for (name, t) in tests {
        let dir = tempfile::tempdir().expect("tempdir");
        eprintln!("contract: {name}");
        t(open, dir.path());
    }
}

fn add_and_get(open: Open<'_>, dir: &Path) {
    let g = open(dir).expect("open");
    let f = g
        .add(
            NewFact::manual("Пишу отчёты по ГОСТ", Kind::Rule).with_entities(&["ГОСТ", "отчёты"]),
            T1,
        )
        .unwrap();
    assert_eq!(f.source, Source::Manual);
    assert_eq!(f.confidence, 1.0);
    assert_eq!(f.valid_from, T1);
    assert_eq!(f.recorded_at, T1);
    assert!(f.is_current());
    assert_eq!(f.entities, ["гост", "отчёты"]);
    let got = g.get(&f.id).unwrap().expect("stored");
    assert_eq!(got, f);
    assert!(g.get("nope").unwrap().is_none());
    let t = NewFact {
        source: Source::Thread {
            thread_id: "th".into(),
            seq: 7,
        },
        confidence: 0.5,
        private: true,
        ..NewFact::manual("Не пьёт кофе", Kind::Preference)
    };
    let f2 = g.add(t, T2).unwrap();
    let got = g.get(&f2.id).unwrap().unwrap();
    assert_eq!(
        got.source,
        Source::Thread {
            thread_id: "th".into(),
            seq: 7
        }
    );
    assert!(got.private && !got.pinned);
    assert_eq!(got.confidence, 0.5);
    assert!(matches!(
        g.add(NewFact::manual("  ", Kind::Fact), T3),
        Err(Error::Invalid(_))
    ));
}

fn list_filters(open: Open<'_>, dir: &Path) {
    let g = open(dir).expect("open");
    let a = g
        .add(NewFact::manual("Любит зелёный чай", Kind::Preference), T1)
        .unwrap();
    let b = g
        .add(
            NewFact::manual("Живёт в Москве", Kind::Fact).with_entities(&["Москва"]),
            T2,
        )
        .unwrap();
    let all = g.list(&Filter::default()).unwrap();
    assert_eq!(
        all.iter().map(|f| &f.id).collect::<Vec<_>>(),
        [&b.id, &a.id],
        "newest first"
    );
    let prefs = g
        .list(&Filter {
            kind: Some(Kind::Preference),
            ..Filter::default()
        })
        .unwrap();
    assert_eq!(prefs.len(), 1);
    assert_eq!(prefs[0].id, a.id);
    let text = g
        .list(&Filter {
            text: Some("ЖИВЕТ".into()),
            ..Filter::default()
        })
        .unwrap();
    assert_eq!(text.len(), 1);
    assert_eq!(text[0].id, b.id);
    let ent = g
        .list(&Filter {
            entity: Some("москва".into()),
            ..Filter::default()
        })
        .unwrap();
    assert_eq!(ent.len(), 1);
}

fn supersede_and_history(open: Open<'_>, dir: &Path) {
    let g = open(dir).expect("open");
    let old = g
        .add(
            NewFact::manual("Живу в Москве", Kind::Fact).with_entities(&["город"]),
            T1,
        )
        .unwrap();
    let new = g
        .supersede(
            &old.id,
            NewFact::manual("Живу в Санкт-Петербурге", Kind::Fact).with_entities(&["город"]),
            T2,
        )
        .unwrap();
    assert_eq!(new.supersedes.as_deref(), Some(old.id.as_str()));
    assert_eq!(new.valid_from, T2);
    let cur = g.list(&Filter::default()).unwrap();
    assert_eq!(cur.len(), 1);
    assert_eq!(cur[0].id, new.id);
    let o = g.get(&old.id).unwrap().unwrap();
    assert_eq!(o.valid_to.as_deref(), Some(T2));
    assert_eq!(o.superseded_by.as_deref(), Some(new.id.as_str()));
    for start in [&old.id, &new.id] {
        let h = g.history(start).unwrap();
        assert_eq!(
            h.iter().map(|f| &f.id).collect::<Vec<_>>(),
            [&old.id, &new.id]
        );
        assert_eq!(h[0].valid_from, T1);
        assert_eq!(h[0].valid_to.as_deref(), Some(T2));
    }
    let with_history = g
        .list(&Filter {
            include_history: true,
            ..Filter::default()
        })
        .unwrap();
    assert_eq!(with_history.len(), 2);
    // a third version keeps the whole chain
    let third = g
        .supersede(&new.id, NewFact::manual("Живу в Казани", Kind::Fact), T3)
        .unwrap();
    assert_eq!(g.history(&old.id).unwrap().len(), 3);
    assert_eq!(g.history(&third.id).unwrap()[0].id, old.id);
}

/// Spec: project-memory, "Project memory scope": the scope is stored, filtered on and kept
/// by an edit; an invalid scope is refused.
fn project_scopes(open: Open<'_>, dir: &Path) {
    let g = open(dir).unwrap();
    let u = g
        .add(NewFact::manual("Пью чай", Kind::Preference), T1)
        .unwrap();
    let p = g
        .add(
            NewFact::manual("Отчёт сдаём в пятницу", Kind::Fact).in_scope("project:p1"),
            T1,
        )
        .unwrap();
    assert_eq!(u.scope, "user");
    assert_eq!(g.get(&p.id).unwrap().unwrap().scope, "project:p1");
    let only = |scopes: &[&str]| -> Vec<String> {
        g.list(&Filter {
            scopes: Some(scopes.iter().map(|s| s.to_string()).collect()),
            ..Filter::default()
        })
        .unwrap()
        .into_iter()
        .map(|f| f.text)
        .collect()
    };
    assert_eq!(only(&["project:p1"]), vec!["Отчёт сдаём в пятницу"]);
    assert_eq!(only(&["user"]), vec!["Пью чай"]);
    assert!(only(&["project:p2"]).is_empty());
    // an edit given the user scope stays in the project scope
    let p2 = g
        .supersede(
            &p.id,
            NewFact::manual("Отчёт сдаём в четверг", Kind::Fact),
            T2,
        )
        .unwrap();
    assert_eq!(p2.scope, "project:p1");
    assert_eq!(g.get(&p2.id).unwrap().unwrap().scope, "project:p1");
    assert!(matches!(
        g.add(
            NewFact::manual("x", Kind::Fact).in_scope("project:../x"),
            T3
        ),
        Err(Error::Invalid(_))
    ));
}

fn as_of(open: Open<'_>, dir: &Path) {
    let g = open(dir).expect("open");
    let old = g
        .add(NewFact::manual("Живу в Москве", Kind::Fact), T1)
        .unwrap();
    let new = g
        .supersede(
            &old.id,
            NewFact::manual("Живу в Санкт-Петербурге", Kind::Fact),
            T2,
        )
        .unwrap();
    let at = |t: &str| -> Vec<String> {
        g.list(&Filter {
            as_of: Some(t.into()),
            ..Filter::default()
        })
        .unwrap()
        .into_iter()
        .map(|f| f.id)
        .collect()
    };
    assert!(at(BEFORE).is_empty());
    assert_eq!(at(BETWEEN), std::slice::from_ref(&old.id));
    assert_eq!(
        at(T2),
        std::slice::from_ref(&new.id),
        "valid_to is exclusive"
    );
    assert_eq!(at(T3), std::slice::from_ref(&new.id));
}

fn end_keeps_history(open: Open<'_>, dir: &Path) {
    let g = open(dir).expect("open");
    let f = g
        .add(NewFact::manual("Работает в банке", Kind::Fact), T1)
        .unwrap();
    let e = g.end(&f.id, T2).unwrap();
    assert_eq!(e.valid_to.as_deref(), Some(T2));
    assert!(g.list(&Filter::default()).unwrap().is_empty());
    assert_eq!(g.get(&f.id).unwrap().unwrap().valid_to.as_deref(), Some(T2));
    assert_eq!(g.history(&f.id).unwrap().len(), 1);
}

fn erase_removes_chain(open: Open<'_>, dir: &Path) {
    let g = open(dir).expect("open");
    let keep = g
        .add(
            NewFact::manual("Любит чай", Kind::Preference).with_entities(&["чай"]),
            T1,
        )
        .unwrap();
    let old = g
        .add(
            NewFact::manual("Живу в Москве", Kind::Fact).with_entities(&["город"]),
            T1,
        )
        .unwrap();
    let new = g
        .supersede(
            &old.id,
            NewFact::manual("Живу в Казани", Kind::Fact).with_entities(&["город"]),
            T2,
        )
        .unwrap();
    g.erase(&new.id).unwrap();
    assert!(g.get(&new.id).unwrap().is_none());
    assert!(g.get(&old.id).unwrap().is_none());
    assert!(matches!(g.history(&old.id), Err(Error::NotFound(_))));
    let all = g
        .list(&Filter {
            include_history: true,
            ..Filter::default()
        })
        .unwrap();
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].id, keep.id);
    assert!(g.about("город").unwrap().is_empty());
    assert!(matches!(g.erase(&old.id), Err(Error::NotFound(_))));
}

fn only_current_can_change(open: Open<'_>, dir: &Path) {
    let g = open(dir).expect("open");
    let f = g.add(NewFact::manual("A", Kind::Fact), T1).unwrap();
    g.supersede(&f.id, NewFact::manual("B", Kind::Fact), T2)
        .unwrap();
    assert!(matches!(
        g.supersede(&f.id, NewFact::manual("C", Kind::Fact), T3),
        Err(Error::NotCurrent(_))
    ));
    assert!(matches!(g.end(&f.id, T3), Err(Error::NotCurrent(_))));
    assert!(matches!(
        g.supersede("missing", NewFact::manual("C", Kind::Fact), T3),
        Err(Error::NotFound(_))
    ));
    assert!(matches!(g.end("missing", T3), Err(Error::NotFound(_))));
}

fn flags_in_place(open: Open<'_>, dir: &Path) {
    let g = open(dir).expect("open");
    let f = g.add(NewFact::manual("A", Kind::Fact), T1).unwrap();
    let p = g.set_flags(&f.id, Some(true), None).unwrap();
    assert!(p.pinned && !p.private);
    let p = g.set_flags(&f.id, None, Some(true)).unwrap();
    assert!(p.pinned && p.private);
    let p = g.set_flags(&f.id, Some(false), Some(false)).unwrap();
    assert!(!p.pinned && !p.private);
    assert_eq!(p.id, f.id);
    assert_eq!(g.list(&Filter::default()).unwrap().len(), 1);
    assert!(matches!(
        g.set_flags("missing", Some(true), None),
        Err(Error::NotFound(_))
    ));
}

fn about_entity(open: Open<'_>, dir: &Path) {
    let g = open(dir).expect("open");
    let a = g
        .add(
            NewFact::manual("Аня — сестра", Kind::Person).with_entities(&["Аня"]),
            T1,
        )
        .unwrap();
    g.add(
        NewFact::manual("Аня живёт в Казани", Kind::Person).with_entities(&["аня", "казань"]),
        T2,
    )
    .unwrap();
    g.add(NewFact::manual("Другое", Kind::Fact), T2).unwrap();
    assert_eq!(g.about("Аня").unwrap().len(), 2);
    g.end(&a.id, T3).unwrap();
    assert_eq!(g.about("аня").unwrap().len(), 1, "only current facts");
    assert_eq!(g.about("казань").unwrap().len(), 1);
}

fn survives_reopen(open: Open<'_>, dir: &Path) {
    let (id, old) = {
        let g = open(dir).expect("open");
        let old = g
            .add(
                NewFact::manual("Живу в Москве", Kind::Fact).with_entities(&["город"]),
                T1,
            )
            .unwrap();
        let new = g
            .supersede(&old.id, NewFact::manual("Живу в Казани", Kind::Fact), T2)
            .unwrap();
        (new.id, old.id)
    };
    let g = open(dir).expect("open");
    let f = g.get(&id).unwrap().expect("fact survives reopen");
    assert!(f.is_current());
    assert_eq!(f.supersedes.as_deref(), Some(old.as_str()));
    assert_eq!(g.history(&id).unwrap().len(), 2);
    assert_eq!(g.get(&old).unwrap().unwrap().entities, ["город"]);
}

fn second_open_is_locked(open: Open<'_>, dir: &Path) {
    let _g = open(dir).expect("open");
    match open(dir) {
        Err(Error::Locked { path, .. }) => assert!(!path.is_empty()),
        Err(e) => panic!("expected Locked, got {e}"),
        Ok(_) => panic!("a second open of the same store must fail while the first is open"),
    }
}

fn import_keeps_everything(open: Open<'_>, dir: &Path) {
    let all = |g: &dyn crate::MemoryGraph| {
        let mut v = g
            .list(&Filter {
                include_history: true,
                ..Filter::default()
            })
            .unwrap();
        v.sort_by(|a, b| a.id.cmp(&b.id));
        v
    };
    let src = open(&dir.join("src")).expect("open");
    let old = src
        .add(
            NewFact::manual("Живу в Москве", Kind::Fact).with_entities(&["город"]),
            T1,
        )
        .unwrap();
    src.supersede(
        &old.id,
        NewFact {
            source: Source::Thread {
                thread_id: "th".into(),
                seq: 4,
            },
            confidence: 0.75,
            ..NewFact::manual("Живу в Казани", Kind::Fact).with_entities(&["город", "казань"])
        },
        T2,
    )
    .unwrap();
    let p = src.add(NewFact::manual("Пин", Kind::Rule), T2).unwrap();
    src.set_flags(&p.id, Some(true), Some(true)).unwrap();
    let gone = src.add(NewFact::manual("Ушёл", Kind::Other), T1).unwrap();
    src.end(&gone.id, T3).unwrap();
    let facts = all(src.as_ref());
    let dst = open(&dir.join("dst")).expect("open");
    dst.import(&facts).unwrap();
    assert_eq!(all(dst.as_ref()), facts);
    assert_eq!(dst.history(&old.id).unwrap().len(), 2);
    assert_eq!(dst.about("казань").unwrap().len(), 1);
    // a second import of the same ids fails and changes nothing
    assert!(matches!(dst.import(&facts), Err(Error::Invalid(_))));
    assert_eq!(all(dst.as_ref()), facts);
    // a link to a fact that is nowhere is refused
    let mut orphan = facts[0].clone();
    orphan.id = "orphan".into();
    orphan.supersedes = Some("missing".into());
    assert!(matches!(dst.import(&[orphan]), Err(Error::Invalid(_))));
    assert!(dst.get("orphan").unwrap().is_none());
}

fn person(name: &str, aliases: &[&str]) -> Entity {
    let mut e = Entity::new(EntityKind::Person, name, T1);
    e.aliases = aliases.iter().map(|s| s.to_string()).collect();
    e.validated().expect("valid entity")
}

fn people_entities_round_trip(open: Open<'_>, dir: &Path) {
    let g = open(dir).expect("open");
    let mut ivan = person("Иван Петров", &["Ваня", "Ivan"]);
    ivan.emails = vec!["ivan@example.com".into()];
    let org = Entity::new(EntityKind::Org, "Сбер", T1);
    g.put_entities(&[ivan.clone(), org.clone()]).unwrap();
    let mut all = g.entities().unwrap();
    all.sort_by(|a, b| a.id.cmp(&b.id));
    let mut want = vec![ivan.clone(), org.clone()];
    want.sort_by(|a, b| a.id.cmp(&b.id));
    assert_eq!(all, want);
    assert!(
        ivan.private && !org.private,
        "persons are private by default"
    );
    // replace by id
    ivan.aliases.push("Ванечка".into());
    ivan.updated_at = T2.into();
    g.put_entities(std::slice::from_ref(&ivan)).unwrap();
    let got = g.entities().unwrap();
    assert_eq!(got.len(), 2);
    assert!(got.contains(&ivan));
    g.delete_entities(&[org.id.clone(), "nope".into()]).unwrap();
    assert_eq!(g.entities().unwrap(), vec![ivan]);
}

fn people_aliases_resolve(open: Open<'_>, dir: &Path) {
    let g = open(dir).expect("open");
    let a = person("Иван Петров", &["Ваня", "Иван"]);
    let b = person("Иван Сидоров", &["Иван"]);
    let c = person("José Müller", &[]);
    g.put_entities(&[a.clone(), b.clone(), c.clone()]).unwrap();
    let d = Directory::new(g.entities().unwrap());
    assert_eq!(d.resolve("ВАНЯ", None).one(), Some(a.id.as_str()));
    assert_eq!(d.resolve("Ивана Петрова", None).one(), Some(a.id.as_str()));
    assert!(matches!(d.resolve("иван", None), Resolution::Many(v) if v.len() == 2));
    assert_eq!(d.resolve("jose muller", None).one(), Some(c.id.as_str()));
    assert_eq!(d.resolve("Ванечка", None), Resolution::None);
}

fn people_merge_split_survive_reopen(open: Open<'_>, dir: &Path) {
    let (a, b) = (person("Иван Петров", &[]), person("Ваня", &["Ванечка"]));
    {
        let g = open(dir).expect("open");
        g.put_entities(&[a.clone(), b.clone()]).unwrap();
        let d = Directory::new(g.entities().unwrap());
        let m = crate::people::merge(&d, &a.id, &b.id, T2).unwrap();
        g.put_entities(&[m]).unwrap();
    }
    let g = open(dir).expect("open");
    let d = Directory::new(g.entities().unwrap());
    assert_eq!(d.resolve("Ванечка", None).one(), Some(a.id.as_str()));
    assert_eq!(d.roots(Some(EntityKind::Person)).len(), 1);
    let back = crate::people::split(&d, &b.id, T3).unwrap();
    g.put_entities(&[back]).unwrap();
    let d = Directory::new(g.entities().unwrap());
    assert_eq!(d.resolve("Ванечка", None).one(), Some(b.id.as_str()));
    assert_eq!(d.get(&b.id).unwrap().aliases, ["Ванечка"]);
}

fn people_interactions(open: Open<'_>, dir: &Path) {
    let g = open(dir).expect("open");
    let a = person("Иван", &[]);
    g.put_entities(std::slice::from_ref(&a)).unwrap();
    let i = Interaction {
        id: crate::new_id(),
        kind: InteractionKind::Meeting,
        date: "2026-11-20".into(),
        people: vec![a.id.clone(), "not-an-entity".into()],
        note: "ищет дизайнера".into(),
        source: InteractionSource::Chat {
            thread_id: "th".into(),
            seq: 3,
        },
        private: true,
        recorded_at: T1.into(),
    };
    let j = Interaction {
        id: crate::new_id(),
        kind: InteractionKind::Message,
        date: "2026-11-25".into(),
        people: vec![a.id.clone()],
        note: String::new(),
        source: InteractionSource::Calendar {
            event_id: "acc:uid:2026".into(),
        },
        private: false,
        recorded_at: T2.into(),
    };
    g.put_interactions(&[i.clone(), j.clone()]).unwrap();
    assert_eq!(g.interactions().unwrap(), vec![i.clone(), j.clone()]);
    let mut i2 = i.clone();
    i2.note = "нашёл дизайнера".into();
    i2.people = vec![a.id.clone()];
    g.put_interactions(std::slice::from_ref(&i2)).unwrap();
    assert_eq!(g.interactions().unwrap(), vec![i2.clone(), j.clone()]);
    g.delete_interactions(std::slice::from_ref(&j.id)).unwrap();
    assert_eq!(g.interactions().unwrap(), vec![i2]);
}
