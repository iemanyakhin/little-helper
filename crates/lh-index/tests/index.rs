//! Scenarios of the `file-index` spec (change add-file-index).

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use lh_index::{Config, FileIndex, Query, Root};
use lh_office::fixtures;

fn cfg(roots: &[(&Path, Option<&str>)]) -> Config {
    Config {
        roots: roots
            .iter()
            .map(|(p, proj)| Root {
                path: p.to_path_buf(),
                project: proj.map(str::to_string),
            })
            .collect(),
        ..Default::default()
    }
}

fn sync(idx: &FileIndex, c: &Config) -> lh_index::Report {
    idx.sync(c, &|_| {}, &AtomicBool::new(false)).unwrap()
}

fn q(text: &str) -> Query {
    Query {
        text: text.into(),
        limit: 10,
        ..Default::default()
    }
}

/// Canonical temp dirs (macOS /var → /private/var), so watcher paths compare equal.
fn tmp() -> (tempfile::TempDir, PathBuf) {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().canonicalize().unwrap();
    (d, p)
}

#[test]
fn scenario_8_budget_cited_by_cell() {
    let (_d, root) = tmp();
    let (_c, cache) = tmp();
    let proj = root.join("Аналитика продаж Q4");
    fixtures::sample_project(&proj).unwrap();
    let idx = FileIndex::open(&cache.join("files")).unwrap();
    let r = sync(&idx, &cfg(&[(&proj, Some("p1"))]));
    assert_eq!((r.seen, r.indexed, r.errors), (6, 6, 0), "{r:?}");
    let hits = idx.search(&q("итоговый бюджет")).unwrap();
    let top = &hits[0];
    assert_eq!(top.name, "Бюджет.xlsx", "{hits:#?}");
    assert_eq!(top.cite, "Бюджет.xlsx, Лист1!A4");
    assert!(top.snippet.contains("1234500"), "{}", top.snippet);
    assert!(!top.highlights.is_empty());
    assert_eq!(top.projects, vec!["p1".to_string()]);
    // the same figure in the PDF is cited by page, the total by its cell
    let hits = idx.search(&q("1234500")).unwrap();
    assert!(
        hits.iter().any(|h| h.cite == "Бюджет.xlsx, Лист1!C4"),
        "{hits:#?}"
    );
    let pdf = hits
        .iter()
        .find(|h| h.name == "Contract.pdf")
        .expect("pdf hit");
    assert_eq!(pdf.label, "стр. 2");
    let st = idx.status().unwrap();
    assert_eq!(st.files, 6);
    assert!(st.chunks >= 6);
}

#[test]
fn search_ranking_ru_en() {
    let (_d, root) = tmp();
    let (_c, cache) = tmp();
    fixtures::sample_project(&root).unwrap();
    std::fs::write(root.join("other.md"), "Про бюджеты говорили мельком.\n").unwrap();
    let idx = FileIndex::open(&cache).unwrap();
    sync(&idx, &cfg(&[(&root, None)]));
    // Russian inflection: «тарифа» finds «Тариф для Альфы»
    let hits = idx.search(&q("тарифа Альфы")).unwrap();
    assert_eq!(hits[0].name, "Встреча.pptx", "{hits:#?}");
    assert!(hits[0].label.starts_with("слайд 2"), "{}", hits[0].label);
    // English stemming: "agreements" finds "agreement"
    let hits = idx.search(&q("agreements")).unwrap();
    assert_eq!(hits[0].cite, "Contract.pdf, стр. 1");
    // a file with both words ranks above one with only one
    let hits = idx.search(&q("итоговый бюджет")).unwrap();
    let pos = |n: &str| hits.iter().position(|h| h.name == n).unwrap();
    assert!(pos("Бюджет.xlsx") < pos("other.md"), "{hits:#?}");
    // file names count
    let hits = idx.search(&q("заметки")).unwrap();
    assert_eq!(hits[0].name, "Заметки.md");
}

#[test]
fn filters_by_project_and_kind() {
    let (_d, root) = tmp();
    let (_c, cache) = tmp();
    let a = root.join("a");
    let b = root.join("b");
    fixtures::sample_project(&a).unwrap();
    fixtures::sample_project(&b).unwrap();
    let idx = FileIndex::open(&cache).unwrap();
    sync(&idx, &cfg(&[(&a, Some("pa")), (&b, Some("pb"))]));
    let mut query = q("бюджет");
    query.project = Some("pb".into());
    let hits = idx.search(&query).unwrap();
    assert!(!hits.is_empty());
    assert!(hits.iter().all(|h| h.path.starts_with(&b)), "{hits:#?}");
    query.project = None;
    query.kinds = vec!["pdf".into()];
    query.text = "budget".into();
    let hits = idx.search(&query).unwrap();
    assert!(!hits.is_empty() && hits.iter().all(|h| h.kind == "pdf"));
    query.kinds = vec![];
    query.under = Some(a.clone());
    assert!(
        idx.search(&query)
            .unwrap()
            .iter()
            .all(|h| h.path.starts_with(&a))
    );
}

#[test]
fn incremental_update_on_file_change() {
    let (_d, root) = tmp();
    let (_c, cache) = tmp();
    fixtures::sample_project(&root).unwrap();
    let idx = FileIndex::open(&cache).unwrap();
    let c = cfg(&[(&root, None)]);
    assert_eq!(sync(&idx, &c).indexed, 6);
    // nothing changed: nothing read
    let r = sync(&idx, &c);
    assert_eq!((r.indexed, r.unchanged, r.removed), (0, 0, 0), "{r:?}");
    // content changed
    let notes = root.join("Заметки.md");
    std::fs::write(&notes, "# Совещание\n\nНовая тема: логистика.\n").unwrap();
    let r = sync(&idx, &c);
    assert_eq!(r.indexed, 1, "{r:?}");
    assert!(idx.search(&q("логистика")).unwrap()[0].name == "Заметки.md");
    assert!(
        idx.search(&q("смету"))
            .unwrap()
            .iter()
            .all(|h| h.name != "Заметки.md")
    );
    // same content, new mtime: hashed, not re-read
    let text = std::fs::read(&notes).unwrap();
    std::thread::sleep(Duration::from_millis(20));
    std::fs::write(&notes, text).unwrap();
    let r = sync(&idx, &c);
    assert_eq!((r.indexed, r.unchanged), (0, 1), "{r:?}");
    // deleted
    std::fs::remove_file(&notes).unwrap();
    let r = sync(&idx, &c);
    assert_eq!(r.removed, 1);
    assert!(idx.search(&q("логистика")).unwrap().is_empty());
    // reopening keeps the index
    drop(idx);
    let idx = FileIndex::open(&cache).unwrap();
    assert_eq!(idx.status().unwrap().files, 5);
    assert_eq!(sync(&idx, &c).indexed, 0);
    // a root removed from the config drops its files
    let r = sync(&idx, &cfg(&[]));
    assert_eq!(r.removed, 5);
    assert_eq!(idx.num_chunks(), 0);
}

#[test]
fn ignore_rules() {
    let (_d, root) = tmp();
    let (_c, cache) = tmp();
    std::fs::write(root.join("keep.md"), "бюджет keep").unwrap();
    std::fs::write(root.join(".gitignore"), "drafts/\n*.tmp.md\n").unwrap();
    std::fs::create_dir_all(root.join("drafts")).unwrap();
    std::fs::write(root.join("drafts/d.md"), "бюджет draft").unwrap();
    std::fs::write(root.join("x.tmp.md"), "бюджет tmp").unwrap();
    std::fs::create_dir_all(root.join(".hidden")).unwrap();
    std::fs::write(root.join(".hidden/h.md"), "бюджет hidden").unwrap();
    std::fs::write(root.join("~$Бюджет.xlsx"), "lock").unwrap();
    std::fs::write(root.join("big.txt"), "бюджет ".repeat(2000)).unwrap();
    std::fs::write(root.join("code.rs"), "fn budget() {}").unwrap();
    std::fs::write(root.join(".lhignore"), "secret.md\n").unwrap();
    std::fs::write(root.join("secret.md"), "бюджет secret").unwrap();
    std::fs::create_dir_all(root.join("lhdata")).unwrap();
    std::fs::write(root.join("lhdata/x.md"), "бюджет data").unwrap();
    let idx = FileIndex::open(&cache).unwrap();
    let mut c = cfg(&[(&root, None)]);
    c.max_file_bytes = 4096;
    c.exclude = vec![root.join("lhdata")];
    let r = sync(&idx, &c);
    let st = idx.status().unwrap();
    assert_eq!(
        r.seen,
        1,
        "{r:?} {:?}",
        idx.search(&q("бюджет"))
            .unwrap()
            .iter()
            .map(|h| h.path.clone())
            .collect::<Vec<_>>()
    );
    let _ = st;
    let names: Vec<String> = idx
        .search(&q("бюджет"))
        .unwrap()
        .into_iter()
        .map(|h| h.name)
        .collect();
    assert_eq!(names, vec!["keep.md"]);
    // update() of an ignored path does not index it either
    idx.update(&c, &[root.join("drafts/d.md"), root.join(".hidden/h.md")])
        .unwrap();
    assert_eq!(idx.status().unwrap().files, 1);
}

#[test]
fn broken_files_are_errors_not_failures() {
    let (_d, root) = tmp();
    let (_c, cache) = tmp();
    std::fs::write(root.join("broken.docx"), "not a zip").unwrap();
    std::fs::write(root.join("ok.md"), "fine").unwrap();
    let idx = FileIndex::open(&cache).unwrap();
    let r = sync(&idx, &cfg(&[(&root, None)]));
    assert_eq!((r.indexed, r.errors), (2, 1));
    let e = idx.errors(10).unwrap();
    assert_eq!(e.len(), 1);
    assert!(e[0].path.ends_with("broken.docx"));
    assert_eq!(idx.status().unwrap().errors, 1);
}

#[test]
fn watcher_picks_up_changes() {
    let (_d, root) = tmp();
    let (_c, cache) = tmp();
    std::fs::write(root.join("a.md"), "старое").unwrap();
    let idx = std::sync::Arc::new(FileIndex::open(&cache).unwrap());
    let c = cfg(&[(&root, None)]);
    sync(&idx, &c);
    let (tx, rx) = mpsc::channel();
    let (i2, c2) = (idx.clone(), c.clone());
    let _w = lh_index::watch::watch(
        std::slice::from_ref(&root),
        lh_index::watch::Debounce {
            quiet: Duration::from_millis(300),
            max: Duration::from_secs(3),
        },
        move |paths| {
            let r = i2.update(&c2, &paths).unwrap();
            let _ = tx.send(r);
        },
    )
    .unwrap();
    std::thread::sleep(Duration::from_millis(300));
    std::fs::write(root.join("new.md"), "квартальная логистика").unwrap();
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        if !idx.search(&q("логистика")).unwrap().is_empty() {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "watcher did not index the new file"
        );
        let _ = rx.recv_timeout(Duration::from_millis(500));
    }
    std::fs::remove_file(root.join("new.md")).unwrap();
    let deadline = Instant::now() + Duration::from_secs(20);
    while !idx.search(&q("логистика")).unwrap().is_empty() {
        assert!(
            Instant::now() < deadline,
            "watcher did not drop the removed file"
        );
        let _ = rx.recv_timeout(Duration::from_millis(500));
    }
}

/// Performance check (spec: "Index performance"): 1,000 small files under 60 s, query
/// p95 under 100 ms. Run with `cargo test -p lh-index --release -- --ignored --nocapture`.
#[test]
#[ignore]
fn performance_1000_files() {
    let (_d, root) = tmp();
    let (_c, cache) = tmp();
    let words = [
        "бюджет",
        "продажи",
        "логистика",
        "договор",
        "тариф",
        "отчёт",
        "квартал",
        "budget",
        "revenue",
        "contract",
        "meeting",
        "plan",
    ];
    for i in 0..1000 {
        let w1 = words[i % words.len()];
        let w2 = words[(i * 7 + 3) % words.len()];
        let path = root.join(format!("d{}/f{i}", i % 20));
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        match i % 5 {
            0 => fixtures::xlsx(
                &path.with_extension("xlsx"),
                &[(
                    "Лист1",
                    (0..20)
                        .map(|r| vec![fixtures::t(&format!("{w1} {r}")), fixtures::n(r as f64)])
                        .collect(),
                )],
            )
            .unwrap(),
            1 => fixtures::docx(
                &path.with_extension("docx"),
                &[
                    fixtures::h(1, w1),
                    fixtures::p(&format!("{w2} {i} ").repeat(30)),
                ],
            )
            .unwrap(),
            2 => fixtures::pptx(
                &path.with_extension("pptx"),
                &[fixtures::Slide {
                    title: w1.into(),
                    body: vec![format!("{w2} {i}")],
                    ..Default::default()
                }],
            )
            .unwrap(),
            3 => fixtures::pdf(
                &path.with_extension("pdf"),
                &[&format!("{w2} {i}\nbudget page")],
            )
            .unwrap(),
            _ => std::fs::write(
                path.with_extension("md"),
                format!("# {w1}\n\n{}\n", format!("{w2} {i} ").repeat(40)),
            )
            .unwrap(),
        }
    }
    let idx = FileIndex::open(&cache).unwrap();
    let t = Instant::now();
    let r = sync(&idx, &cfg(&[(&root, None)]));
    let index_s = t.elapsed().as_secs_f64();
    assert_eq!((r.indexed, r.errors), (1000, 0), "{r:?}");
    let t = Instant::now();
    let again = sync(&idx, &cfg(&[(&root, None)]));
    let noop_s = t.elapsed().as_secs_f64();
    assert_eq!(again.indexed, 0);
    let mut times = Vec::new();
    for i in 0..200 {
        let query = format!(
            "{} {}",
            words[i % words.len()],
            words[(i + 5) % words.len()]
        );
        let t = Instant::now();
        let hits = idx.search(&q(&query)).unwrap();
        times.push(t.elapsed().as_secs_f64() * 1000.0);
        assert!(!hits.is_empty());
    }
    times.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let p50 = times[times.len() / 2];
    let p95 = times[times.len() * 95 / 100];
    let st = idx.status().unwrap();
    println!(
        "PERF index 1000 files: {index_s:.2} s; re-sync without changes: {noop_s:.2} s; chunks {}; index {} KiB; query p50 {p50:.2} ms, p95 {p95:.2} ms",
        st.chunks,
        st.bytes / 1024
    );
    assert!(index_s < 60.0, "indexing took {index_s} s");
    assert!(p95 < 100.0, "query p95 {p95} ms");
}

/// file-index "Counted files are searchable": while a sync runs, every file `status` counts
/// can already be found (the manifest row is written after the batch is committed and the
/// reader reloaded; CI on 2026-12-04 saw «Файлов: 8» and an empty search).
#[test]
fn counted_files_are_searchable_during_a_sync() {
    let (_d, root) = tmp();
    let (_c, cache) = tmp();
    for n in 0..200 {
        std::fs::write(
            root.join(format!("note-{n:03}.md")),
            format!("Заметка {n}: общийтермин встречается везде.\n"),
        )
        .unwrap();
    }
    let idx = FileIndex::open(&cache.join("files")).unwrap();
    let c = cfg(&[(&root, None)]);
    let done = AtomicBool::new(false);
    let mut checks = 0;
    std::thread::scope(|s| {
        s.spawn(|| {
            sync(&idx, &c);
            done.store(true, std::sync::atomic::Ordering::SeqCst);
        });
        loop {
            let finished = done.load(std::sync::atomic::Ordering::SeqCst);
            let counted = idx.status().unwrap().files;
            let found: std::collections::HashSet<PathBuf> = idx
                .search(&Query {
                    limit: 1000,
                    ..q("общийтермин")
                })
                .unwrap()
                .into_iter()
                .map(|h| h.path)
                .collect();
            assert!(
                found.len() as u64 >= counted,
                "status counts {counted} files, search finds {}",
                found.len()
            );
            checks += 1;
            if finished {
                assert_eq!(counted, 200);
                break;
            }
        }
    });
    assert!(checks > 1);
}
