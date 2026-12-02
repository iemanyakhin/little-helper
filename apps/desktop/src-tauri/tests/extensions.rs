//! desktop-extensions scenarios on the Rust side: the «Расширения» commands against an
//! in-process `lhd` over temp dirs.

use std::path::Path;
use std::sync::Arc;

use lh_desktop::core::{Core, ServiceFactory};
use lh_platform::paths::Paths;
use lh_proto::mcp::{McpServerConfig, NewMcpServer};
use lh_proto::routing::RoutingPolicy;
use lh_proto::skills::ImportSkills;

fn lh_paths(home: &Path) -> Paths {
    let (data, config) = lhd::testing::dirs(home);
    Paths {
        data,
        config,
        cache: home.join("cache"),
        logs: home.join("logs"),
    }
}

/// desktop-extensions «Skills section», «MCP section», «Routing section» through the commands.
#[tokio::test(flavor = "multi_thread")]
async fn extensions_commands_against_the_daemon() {
    let home = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(home.path()).unwrap();
    let d = lhd::testing::spawn(&root, "127.0.0.1:0".parse().unwrap())
        .await
        .unwrap();
    let factory: ServiceFactory = Arc::new(|| panic!("no service install in this test"));
    let core = Core::new(&d.base(), &lh_paths(&root), None, factory, vec![]);

    // skills
    let src = root.join("src/coach");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(
        src.join("SKILL.md"),
        "---\nname: coach\ndescription: Coach.\n---\nBody.\n",
    )
    .unwrap();
    let r = core
        .skills_import(&ImportSkills {
            source: src.display().to_string(),
            ..ImportSkills::default()
        })
        .await
        .unwrap();
    assert_eq!(r.installed[0].name, "coach");
    assert_eq!(core.skills_list().await.unwrap().skills.len(), 1);
    core.skill_remove("coach").await.unwrap();
    assert!(core.skills_list().await.unwrap().skills.is_empty());
    assert_eq!(
        core.skill_remove("coach").await.unwrap_err().code,
        "not_found"
    );

    // MCP servers: a disabled entry is saved without connecting
    let mut cfg = McpServerConfig::new("http");
    cfg.url = Some("https://example.com/mcp".into());
    cfg.enabled = false;
    let s = core
        .mcp_server_add(&NewMcpServer {
            name: "web".into(),
            workspace: None,
            config: cfg,
            replace: false,
        })
        .await
        .unwrap();
    assert_eq!(s.state, "disabled");
    assert_eq!(core.mcp_servers().await.unwrap().servers.len(), 1);
    assert_eq!(
        core.mcp_server_tools("web").await.unwrap_err().code,
        "mcp_unavailable"
    );
    core.mcp_server_remove("web").await.unwrap();
    assert!(core.mcp_servers().await.unwrap().servers.is_empty());

    // routing
    let v = core.routing_view().await.unwrap();
    assert!(!v.configured);
    let mut p = RoutingPolicy::default();
    p.budget.daily_usd = Some(2.5);
    let v = core.routing_save(&p).await.unwrap();
    assert!(v.configured);
    assert_eq!(v.spend.daily_limit_usd, Some(2.5));
    p.budget.on_exceeded = Some("panic".into());
    assert_eq!(
        core.routing_save(&p).await.unwrap_err().code,
        "invalid_request"
    );
}
