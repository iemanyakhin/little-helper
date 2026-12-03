//! desktop-search scenarios on the Rust side: the Search screen commands against an
//! in-process `lhd` over temp dirs.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use lh_desktop::core::{Core, ServiceFactory};
use lh_platform::paths::Paths;

fn lh_paths(home: &Path) -> Paths {
    let (data, config) = lhd::testing::dirs(home);
    Paths {
        data,
        config,
        cache: home.join("cache"),
        logs: home.join("logs"),
    }
}

/// desktop-search "Open and reveal only indexed files".
#[tokio::test(flavor = "multi_thread")]
async fn search_commands_and_allowlisted_opener() {
    let home = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(home.path()).unwrap();
    let d = lhd::testing::spawn(&root, "127.0.0.1:0".parse().unwrap())
        .await
        .unwrap();
    let factory: ServiceFactory = Arc::new(|| panic!("no service install in this test"));
    let core = Core::new(&d.base(), &lh_paths(&root), None, factory, vec![]);

    let docs = root.join("docs");
    lh_office::fixtures::sample_project(&docs).unwrap();
    core.index_add_root(&docs.display().to_string())
        .await
        .unwrap();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(30);
    loop {
        let s = core.index_status().await.unwrap();
        if s.state == "idle" && s.files == 6 {
            break;
        }
        assert!(tokio::time::Instant::now() < deadline, "{s:#?}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let r = core
        .search_query("итоговый бюджет", None, vec![])
        .await
        .unwrap();
    assert_eq!(r.groups[0].name, "Бюджет.xlsx");
    assert_eq!(r.groups[0].hits[0].cite, "Бюджет.xlsx, Лист1!A4");
    let r = core
        .search_query("budget", None, vec!["pdf".into()])
        .await
        .unwrap();
    assert!(r.groups.iter().all(|g| g.kind == "pdf") && !r.groups.is_empty());
    assert_eq!(
        core.search_query("  ", None, vec![])
            .await
            .unwrap_err()
            .code,
        "invalid_request"
    );
    // unified search (change unified-command-search): documents are one of its groups
    let all = core.search_all("бюджет", Some(3)).await.unwrap();
    let docs_group = all
        .groups
        .iter()
        .find(|g| g.id == "documents")
        .expect("documents");
    assert!(
        docs_group.items.iter().any(|i| i.title == "Бюджет.xlsx"),
        "{all:#?}"
    );
    assert_eq!(
        core.search_all(" ", None).await.unwrap_err().code,
        "invalid_request"
    );

    let seen: Arc<Mutex<Vec<(PathBuf, bool)>>> = Default::default();
    let rec = seen.clone();
    let file = docs.join("Бюджет.xlsx");
    core.search_open(&file.display().to_string(), true, move |p, reveal| {
        rec.lock().unwrap().push((p.to_path_buf(), reveal));
        Ok(())
    })
    .await
    .unwrap();
    assert_eq!(*seen.lock().unwrap(), vec![(file.clone(), true)]);
    // not indexed, relative or with .. never reach the opener
    for bad in ["/etc/hosts", "docs/Бюджет.xlsx", "/tmp/../etc/hosts"] {
        let e = core
            .search_open(bad, false, |_, _| panic!("must not open {bad}"))
            .await
            .unwrap_err();
        assert!(
            e.code == "not_found" || e.code == "invalid_request",
            "{bad}: {}",
            e.code
        );
    }

    let s = core
        .index_remove_root(&docs.display().to_string())
        .await
        .unwrap();
    assert!(!s.roots.iter().any(|r| Path::new(&r.path) == docs));
    let s = core.index_rebuild().await.unwrap();
    assert!(s.enabled);
}
