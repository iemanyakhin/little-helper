//! daemon-health and daemon-auth scenarios over HTTP.

mod common;

#[tokio::test]
async fn health_ok() {
    let h = common::start().await;
    let r = reqwest::get(h.url("/v1/health")).await.unwrap();
    assert_eq!(r.status(), 200);
    let v: lh_proto::Health = r.json().await.unwrap();
    assert_eq!(v.status, "ok");
    assert_eq!(v.api, 1);
    assert_eq!(v.version, lh_core::VERSION);
    assert!(v.os == "macos" || v.os == "linux");
}

#[tokio::test]
async fn unknown_route_is_json_404() {
    let h = common::start().await;
    let r = h.get("/v1/nope").send().await.unwrap();
    assert_eq!(r.status(), 404);
    let e: lh_proto::ApiError = r.json().await.unwrap();
    assert_eq!(e.error.code, "not_found");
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
