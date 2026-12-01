use std::net::SocketAddr;

async fn spawn() -> SocketAddr {
    let listener = hearthd::bind("127.0.0.1:0".parse().unwrap()).await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(hearthd::serve(listener, std::future::pending()));
    addr
}

#[tokio::test]
async fn health_ok() {
    let addr = spawn().await;
    let r = reqwest::get(format!("http://{addr}/v1/health"))
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
    let h: hearth_proto::Health = r.json().await.unwrap();
    assert_eq!(h.status, "ok");
    assert_eq!(h.api, 1);
    assert_eq!(h.version, hearth_core::VERSION);
    assert!(h.os == "macos" || h.os == "linux");
}

#[tokio::test]
async fn unknown_route_is_json_404() {
    let addr = spawn().await;
    let r = reqwest::get(format!("http://{addr}/v1/nope"))
        .await
        .unwrap();
    assert_eq!(r.status(), 404);
    let e: hearth_proto::ApiError = r.json().await.unwrap();
    assert_eq!(e.error.code, "not_found");
}

#[tokio::test]
async fn port_in_use_names_address() {
    let first = hearthd::bind("127.0.0.1:0".parse().unwrap()).await.unwrap();
    let addr = first.local_addr().unwrap();
    let err = hearthd::bind(addr).await.unwrap_err().to_string();
    assert!(err.contains(&addr.to_string()), "{err}");
}
