//! daemon-health and daemon-auth scenarios over HTTP.

use crate::common;

#[tokio::test]
async fn health_ok() {
    let h = common::start().await;
    let r = reqwest::get(h.url("/v1/health")).await.unwrap();
    assert_eq!(r.status(), 200);
    let v: lh_proto::Health = r.json().await.unwrap();
    assert_eq!(v.status, "ok");
    assert_eq!(v.api, lh_proto::API_VERSION);
    assert_eq!(v.version, lh_core::VERSION);
    assert!(v.os == "macos" || v.os == "linux");
}

/// daemon-health "Feature list": the daemon lists exactly the feature groups of this build,
/// and every group with routes answers them (a probe never hits the unknown-route fallback).
#[tokio::test]
async fn health_lists_features() {
    use lh_proto::compat as f;
    let h = common::start().await;
    let v: lh_proto::Health = reqwest::get(h.url("/v1/health"))
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(v.api, 2);
    assert_eq!(v.features, f::FEATURES);
    assert!(!f::Compat::check(&v).outdated());
    let probes = [
        (f::BACKUP, "/v1/backup"),
        (f::CALENDAR, "/v1/calendar/accounts"),
        (f::INBOX, "/v1/inbox"),
        (f::CLARIFY, "/v1/inbox/suggestions"),
        (f::TASKS, "/v1/tasks"),
        (f::GOALS, "/v1/goals"),
        (f::BRIEFS, "/v1/briefs"),
        (f::TELEGRAM, "/v1/telegram"),
        (f::REVIEWS, "/v1/reviews"),
        (f::REMINDERS, "/v1/reminders"),
        (f::WORKSPACES, "/v1/workspaces"),
        (f::FILES, "/v1/index"),
        (f::SKILLS, "/v1/skills"),
        (f::MCP_CLIENT, "/v1/mcp/servers"),
        (f::ROUTING, "/v1/route/explain"),
        (f::CODE, "/v1/code/jobs"),
        (f::PEOPLE, "/v1/people/proposals"),
        (f::COMPOSER, "/v1/composer/commands"),
        (f::SECRETS, "/v1/secrets"),
        (f::SECRET_VAULT, "/v1/secret-store"),
        (f::SEARCH_ALL, "/v1/search/all"),
        (f::CHATGPT_LOGIN, "/v1/auth/chatgpt"),
        (f::THREAD_ORGANIZATION, "/v1/threads/changes"),
        (f::UNDO, "/v1/undo"),
        (f::SPEECH, "/v1/speech"),
        (f::VOICE_INPUT, "/v1/stt/model"),
        (f::NEURAL_VOICES, "/v1/speech/voices/download"),
        (f::PLAN, "/v1/plan"),
        (f::FLOWS, "/v1/flows"),
    ];
    for f in f::FEATURES.iter().filter(|x| **x != f::TELEGRAM_CHAT) {
        assert!(probes.iter().any(|(p, _)| p == f), "no probe for {f}");
    }
    for (feature, path) in probes {
        // DELETE: none of these paths has it, so no handler runs (405), but the route exists
        let r = h
            .http
            .delete(h.url(path))
            .bearer_auth(&h.token)
            .send()
            .await
            .unwrap();
        assert_ne!(r.status(), 404, "{feature}: {path} is not routed");
    }
}

#[tokio::test]
async fn unknown_route_is_json_404() {
    let h = common::start().await;
    let r = h.get("/v1/nope").send().await.unwrap();
    assert_eq!(r.status(), 404);
    let e: lh_proto::ApiError = r.json().await.unwrap();
    assert_eq!(e.error.code, "not_found");
    assert!(lh_proto::compat::is_unknown_route(&e));
}

#[tokio::test]
async fn port_in_use_error_names_address() {
    let first = lhd::bind("127.0.0.1:0".parse().unwrap()).await.unwrap();
    let addr = first.local_addr().unwrap();
    let err = lhd::bind(addr).await.unwrap_err().to_string();
    assert!(err.contains(&addr.to_string()), "{err}");
}

// --- daemon-auth ---

#[tokio::test]
async fn missing_token() {
    let h = common::start().await;
    let r = reqwest::get(h.url("/v1/threads")).await.unwrap();
    assert_eq!(r.status(), 401);
    let e: lh_proto::ApiError = r.json().await.unwrap();
    assert_eq!(e.error.code, "unauthorized");
    // a wrong token is rejected the same way
    let r = h
        .http
        .get(h.url("/v1/threads"))
        .bearer_auth("0".repeat(64))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 401);
    // and the right one works
    assert_eq!(h.get("/v1/threads").send().await.unwrap().status(), 200);
}

#[tokio::test]
async fn health_stays_open() {
    let h = common::start().await;
    let r = reqwest::get(h.url("/v1/health")).await.unwrap();
    assert_eq!(r.status(), 200);
}

#[cfg(unix)]
#[tokio::test]
async fn token_file_permissions() {
    use std::os::unix::fs::PermissionsExt;
    let h = common::start().await;
    let p = h.data().join(lh_proto::API_TOKEN_FILE);
    let mode = std::fs::metadata(&p).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);
    let content = std::fs::read_to_string(&p).unwrap();
    assert_eq!(content.trim(), h.token);
    assert!(h.token.len() >= 64, "at least 32 random bytes as hex");
}

#[tokio::test]
async fn web_page_attack() {
    let h = common::start().await;
    let r = h
        .get("/v1/threads")
        .header("Origin", "https://evil.example")
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 403);
    assert!(r.headers().get("access-control-allow-origin").is_none());
    let e: lh_proto::ApiError = r.json().await.unwrap();
    assert_eq!(e.error.code, "forbidden_origin");
    // the desktop app's origin is allowed
    let r = h
        .get("/v1/threads")
        .header("Origin", "tauri://localhost")
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
}
